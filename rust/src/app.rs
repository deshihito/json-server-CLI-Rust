use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread::sleep;
use std::time::Duration;

use regex::Regex;
use serde_json::{json, Map, Value};

use crate::inflection::singularize;
use crate::parse_where::{parse_where, JsonObject};
use crate::query::{
    encode_query, first, has, js_parse_int, js_value_to_string, parse_query, percent_decode,
    values, QueryParams,
};
use crate::service::{
    create_v0_id, embed, ids_equal, sort_values, Data, FindOptions, FindResult, Item, Service,
};
use crate::store::Store;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CompatMode {
    /// v1 by default, with plain-array v0 responses for unambiguous v0 query styles.
    Auto,
    /// Force json-server 0.17.4 behavior and id handling.
    V0,
    /// Force json-server v1 beta behavior and id handling.
    V1,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Generation {
    V0,
    V1,
}

#[derive(Clone, Debug)]
pub struct HttpRequest {
    pub method: String,
    pub path: String,
    pub query: QueryParams,
    pub raw_query: String,
    pub body: Vec<u8>,
    pub headers: Vec<(String, String)>,
}

impl HttpRequest {
    pub fn new(method: &str, url: &str, body: impl Into<Vec<u8>>) -> Self {
        let (path, raw_query) = url.split_once('?').unwrap_or((url, ""));
        Self {
            method: method.to_ascii_uppercase(),
            path: percent_decode(path, false),
            query: parse_query(raw_query),
            raw_query: raw_query.to_string(),
            body: body.into(),
            headers: Vec::new(),
        }
    }

    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers
            .push((name.to_ascii_lowercase(), value.to_string()));
        self
    }

    pub fn get_header(&self, name: &str) -> Option<&str> {
        let lowercase = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| key == &lowercase)
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl HttpResponse {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        let lowercase = name.to_ascii_lowercase();
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(&lowercase))
            .map(|(_, value)| value.as_str())
    }
}

#[derive(Clone, Debug)]
pub struct AppOptions {
    pub static_dirs: Vec<PathBuf>,
    pub compat: CompatMode,
    pub read_only: bool,
    pub delay_ms: u64,
    pub routes: Vec<(String, String)>,
}

impl Default for AppOptions {
    fn default() -> Self {
        Self {
            static_dirs: Vec::new(),
            compat: CompatMode::Auto,
            read_only: false,
            delay_ms: 0,
            routes: Vec::new(),
        }
    }
}

pub struct App {
    store: Arc<RwLock<Store>>,
    options: AppOptions,
}

impl App {
    pub fn new(store: Arc<RwLock<Store>>, options: AppOptions) -> Self {
        Self { store, options }
    }

    pub fn store(&self) -> Arc<RwLock<Store>> {
        Arc::clone(&self.store)
    }

    pub fn handle(&self, mut request: HttpRequest) -> HttpResponse {
        let method = request.method.to_ascii_uppercase();
        request.method = method.clone();

        if method == "OPTIONS" {
            return self.preflight(&request);
        }

        apply_rewrites(&mut request, &self.options.routes);

        let query_delay = first(&request.query, "_delay").and_then(js_parse_int);
        let delay = query_delay.unwrap_or(self.options.delay_ms as i64);
        if delay > 0 {
            sleep(Duration::from_millis(delay as u64));
        }

        if self.options.read_only && !matches!(method.as_str(), "GET" | "OPTIONS") {
            let generation = self.generation_for_query(&request.query, false);
            let mut response = self.finalize(
                &request,
                403,
                b"Forbidden".to_vec(),
                "text/plain; charset=utf-8",
                Vec::new(),
                generation,
            );
            if generation == Generation::V0 {
                // v0 rejects writes in its defaults middleware stack: after the
                // no-cache headers but before the router's method-override hook.
                for (name, value) in &mut response.headers {
                    if name == "Vary" {
                        *value = "Origin, Accept-Encoding".to_string();
                    }
                }
                response.headers.extend([
                    ("Cache-Control".to_string(), "no-cache".to_string()),
                    ("Pragma".to_string(), "no-cache".to_string()),
                    ("Expires".to_string(), "-1".to_string()),
                ]);
            }
            return response;
        }

        if matches!(method.as_str(), "GET" | "HEAD") {
            if let Some(response) = self.try_static(&request) {
                return response;
            }
        }

        if method == "GET" && request.path == "/__rules" && !self.options.routes.is_empty() {
            let rules = self
                .options
                .routes
                .iter()
                .map(|(key, value)| (key.clone(), Value::String(value.clone())))
                .collect::<Map<String, Value>>();
            let mut response = self.json_response(
                &request,
                200,
                Value::Object(rules),
                Vec::new(),
                Generation::V0,
            );
            // The v0 rewriter endpoint uses Express res.json rather than the
            // router's res.jsonp renderer, so it does not carry nosniff.
            response
                .headers
                .retain(|(name, _)| name != "X-Content-Type-Options");
            return response;
        }

        if matches!(method.as_str(), "GET" | "HEAD") && request.path == "/" {
            return self.index_response(&request);
        }

        let mut store = write_lock(&self.store);
        let generation_hint = self.generation_for_query(&request.query, false);
        let response = self.route_api(&mut store, &request, generation_hint);
        drop(store);

        if method == "HEAD" {
            let content_length = response.body.len();
            let generation = self.generation_for_query(&request.query, false);
            let mut response = HttpResponse {
                body: Vec::new(),
                ..response
            };
            if generation == Generation::V0 {
                response
                    .headers
                    .push(("Content-Length".to_string(), content_length.to_string()));
            }
            return response;
        }
        response
    }

    fn route_api(
        &self,
        store: &mut Store,
        request: &HttpRequest,
        generation_hint: Generation,
    ) -> HttpResponse {
        let method = request.method.as_str();
        let path = normalize_route_path(&request.path);
        let segments = path
            .trim_start_matches('/')
            .split('/')
            .filter(|segment| !segment.is_empty())
            .map(str::to_string)
            .collect::<Vec<_>>();

        // `/db` is a v0 router convenience. Upstream v1 has no such route.
        // The hybrid auto mode keeps it as an explicit compatibility feature.
        if matches!(method, "GET" | "HEAD")
            && segments == ["db".to_string()]
            && self.options.compat != CompatMode::V1
        {
            return self.json_response(
                request,
                200,
                Value::Object(store.data.clone()),
                Vec::new(),
                generation_hint,
            );
        }

        // v0-style nested routes: GET/POST /posts/1/comments. Upstream v1
        // only registers one- and two-segment resource routes.
        if segments.len() == 3
            && matches!(method, "GET" | "HEAD" | "POST")
            && self.options.compat != CompatMode::V1
        {
            let nested_generation = match self.options.compat {
                CompatMode::V1 => Generation::V1,
                _ => Generation::V0,
            };
            return self.route_nested(store, request, &segments, nested_generation);
        }

        match segments.len() {
            1 => self.route_collection(store, request, &segments[0], generation_hint),
            2 => self.route_item(store, request, &segments[0], &segments[1], generation_hint),
            _ => self.not_found(request, generation_hint),
        }
    }

    fn route_collection(
        &self,
        store: &mut Store,
        request: &HttpRequest,
        name: &str,
        generation_hint: Generation,
    ) -> HttpResponse {
        match request.method.as_str() {
            "GET" | "HEAD" => {
                let Some(resource) = store.data.get(name) else {
                    return self.not_found(request, generation_hint);
                };
                if resource.is_object() {
                    return self.json_response(
                        request,
                        200,
                        resource.clone(),
                        Vec::new(),
                        generation_hint,
                    );
                }
                if !resource.is_array() {
                    return self.not_found(request, generation_hint);
                }

                match generation_hint {
                    Generation::V1 => self.list_v1(store, request, name),
                    Generation::V0 => self.list_v0(store, request, name),
                }
            }
            "POST" => {
                let array_payload = if generation_hint == Generation::V0 {
                    store
                        .data
                        .get(name)
                        .and_then(Value::as_array)
                        .and_then(|items| {
                            if let Ok(Value::Array(array)) =
                                serde_json::from_slice::<Value>(&request.body)
                            {
                                Some((create_v0_id(items), Value::Array(array)))
                            } else {
                                None
                            }
                        })
                } else {
                    None
                };
                if let Some((id, value)) = array_payload {
                    if let Some(items) = store.data.get_mut(name).and_then(Value::as_array_mut) {
                        items.push(value.clone());
                    }
                    if let Err(response) = persist_or_error(store, request, self) {
                        return response;
                    }
                    let extra = vec![
                        (
                            "Access-Control-Expose-Headers".to_string(),
                            "Location".to_string(),
                        ),
                        (
                            "Location".to_string(),
                            format!(
                                "{}{}/{}",
                                request_root(request),
                                normalize_route_path(&request.path),
                                js_value_to_string(&id)
                            ),
                        ),
                    ];
                    return self.json_response(request, 201, value, extra, generation_hint);
                }

                match self.parse_object_body(request, generation_hint) {
                    Ok(body) => {
                        let resource_is_array = store.data.get(name).is_some_and(Value::is_array);
                        let resource_is_object = store.data.get(name).is_some_and(Value::is_object);
                        if resource_is_array {
                            if generation_hint == Generation::V0 {
                                let duplicate_id = body.get("id").is_some_and(|provided| {
                                    store.data.get(name).and_then(Value::as_array).is_some_and(
                                        |items| {
                                            items.iter().filter_map(Value::as_object).any(
                                                |existing| {
                                                    existing.get("id").is_some_and(|existing_id| {
                                                        ids_equal(
                                                            existing_id,
                                                            provided,
                                                            store.id_mode(),
                                                        )
                                                    })
                                                },
                                            )
                                        },
                                    )
                                });
                                if duplicate_id {
                                    return self.v0_upstream_error(
                                        request,
                                        500,
                                        "Error: Insert failed, duplicate id",
                                    );
                                }
                            }
                            let service = Service::new(store.id_mode());
                            let result = service.create(&mut store.data, name, &body);
                            if let Some(item) = result {
                                if let Err(response) = persist_or_error(store, request, self) {
                                    return response;
                                }
                                let mut extra = Vec::new();
                                if generation_hint == Generation::V0 {
                                    if let Some(location) = item.get("id") {
                                        let root = request_root(request);
                                        extra.push((
                                            "Access-Control-Expose-Headers".to_string(),
                                            "Location".to_string(),
                                        ));
                                        extra.push((
                                            "Location".to_string(),
                                            format!(
                                                "{}{}/{}",
                                                root,
                                                normalize_route_path(&request.path),
                                                js_value_to_string(location)
                                            ),
                                        ));
                                    }
                                }
                                self.json_response(
                                    request,
                                    201,
                                    Value::Object(item),
                                    extra,
                                    generation_hint,
                                )
                            } else {
                                self.not_found(request, generation_hint)
                            }
                        } else if resource_is_object && generation_hint == Generation::V0 {
                            store
                                .data
                                .insert(name.to_string(), Value::Object(body.clone()));
                            if let Err(response) = persist_or_error(store, request, self) {
                                return response;
                            }
                            let extra = vec![
                                (
                                    "Access-Control-Expose-Headers".to_string(),
                                    "Location".to_string(),
                                ),
                                (
                                    "Location".to_string(),
                                    request_root(request) + &normalize_route_path(&request.path),
                                ),
                            ];
                            self.json_response(
                                request,
                                201,
                                Value::Object(body),
                                extra,
                                generation_hint,
                            )
                        } else {
                            self.not_found(request, generation_hint)
                        }
                    }
                    Err(response) => response,
                }
            }
            "PUT" | "PATCH" => match self.parse_object_body(request, generation_hint) {
                Ok(body) => {
                    let service = Service::new(store.id_mode());
                    let result = if request.method == "PUT" {
                        service.update(&mut store.data, name, &body)
                    } else {
                        service.patch(&mut store.data, name, &body)
                    };
                    if let Some(item) = result {
                        if let Err(response) = persist_or_error(store, request, self) {
                            return response;
                        }
                        self.json_response(
                            request,
                            200,
                            Value::Object(item),
                            Vec::new(),
                            generation_hint,
                        )
                    } else {
                        self.not_found(request, generation_hint)
                    }
                }
                Err(response) => response,
            },
            _ => self.not_found(request, generation_hint),
        }
    }

    fn route_item(
        &self,
        store: &mut Store,
        request: &HttpRequest,
        name: &str,
        id: &str,
        generation_hint: Generation,
    ) -> HttpResponse {
        let service = Service::new(store.id_mode());
        match request.method.as_str() {
            "GET" | "HEAD" => {
                let mut embeds = values(&request.query, "_embed")
                    .into_iter()
                    .map(str::to_string)
                    .collect::<Vec<_>>();
                embeds.extend(
                    values(&request.query, "_expand")
                        .into_iter()
                        .map(str::to_string),
                );
                match service.find_by_id(&store.data, name, id, &embeds) {
                    Some(item) => self.json_response(
                        request,
                        200,
                        Value::Object(item),
                        Vec::new(),
                        generation_hint,
                    ),
                    None => self.not_found(request, generation_hint),
                }
            }
            "PUT" | "PATCH" => match self.parse_object_body(request, generation_hint) {
                Ok(body) => {
                    let result = if request.method == "PUT" {
                        service.update_by_id(&mut store.data, name, id, &body)
                    } else {
                        service.patch_by_id(&mut store.data, name, id, &body)
                    };
                    if let Some(item) = result {
                        if let Err(response) = persist_or_error(store, request, self) {
                            return response;
                        }
                        self.json_response(
                            request,
                            200,
                            Value::Object(item),
                            Vec::new(),
                            generation_hint,
                        )
                    } else {
                        self.not_found(request, generation_hint)
                    }
                }
                Err(response) => response,
            },
            "DELETE" => {
                if generation_hint == Generation::V0 {
                    match service.destroy_v0_by_id(&mut store.data, name, id) {
                        Some(()) => {
                            if let Err(response) = persist_or_error(store, request, self) {
                                return response;
                            }
                            self.json_response(request, 200, json!({}), Vec::new(), generation_hint)
                        }
                        None => self.not_found(request, generation_hint),
                    }
                } else {
                    let dependents = values(&request.query, "_dependent")
                        .into_iter()
                        .flat_map(|value| value.split(','))
                        .filter(|value| !value.is_empty())
                        .map(str::to_string)
                        .collect::<Vec<_>>();
                    match service.destroy_by_id(&mut store.data, name, id, &dependents) {
                        Some(item) => {
                            if let Err(response) = persist_or_error(store, request, self) {
                                return response;
                            }
                            self.json_response(
                                request,
                                200,
                                Value::Object(item),
                                Vec::new(),
                                generation_hint,
                            )
                        }
                        None => self.not_found(request, generation_hint),
                    }
                }
            }
            _ => self.not_found(request, generation_hint),
        }
    }

    fn route_nested(
        &self,
        store: &mut Store,
        request: &HttpRequest,
        segments: &[String],
        generation: Generation,
    ) -> HttpResponse {
        let (parent, parent_id, nested) = (&segments[0], &segments[1], &segments[2]);
        let parent_exists = store.data.get(parent).is_some_and(Value::is_array);
        let nested_exists = store.data.get(nested).is_some_and(Value::is_array);
        if !parent_exists || !nested_exists {
            return self.not_found(request, generation);
        }

        let foreign_key = format!("{}Id", singularize(parent));
        match request.method.as_str() {
            "GET" | "HEAD" => {
                let mut query = request.query.clone();
                query.push((foreign_key, parent_id.clone()));
                let mut nested_request = request.clone();
                nested_request.path = format!("/{}", nested);
                nested_request.query = query;
                nested_request.raw_query = encode_query(&nested_request.query);
                self.list_v0(store, &nested_request, nested)
            }
            "POST" => match self.parse_object_body(request, generation) {
                Ok(mut body) => {
                    body.insert(foreign_key, Value::String(parent_id.clone()));
                    let service = Service::new(store.id_mode());
                    match service.create(&mut store.data, nested, &body) {
                        Some(item) => {
                            if let Err(response) = persist_or_error(store, request, self) {
                                return response;
                            }
                            let mut extra = Vec::new();
                            if generation == Generation::V0 {
                                if let Some(location) = item.get("id") {
                                    extra.push((
                                        "Access-Control-Expose-Headers".to_string(),
                                        "Location".to_string(),
                                    ));
                                    extra.push((
                                        "Location".to_string(),
                                        format!(
                                            "{}{}/{}",
                                            request_root(request),
                                            normalize_route_path(&request.path),
                                            js_value_to_string(location)
                                        ),
                                    ));
                                }
                            }
                            self.json_response(request, 201, Value::Object(item), extra, generation)
                        }
                        None => self.not_found(request, generation),
                    }
                }
                Err(response) => response,
            },
            _ => self.not_found(request, generation),
        }
    }

    fn list_v1(&self, store: &Store, request: &HttpRequest, name: &str) -> HttpResponse {
        let reserved = ["_sort", "_page", "_per_page", "_embed", "_where"];
        let filter_params = request
            .query
            .iter()
            .filter(|(key, _)| !reserved.contains(&key.as_str()))
            .cloned()
            .collect::<Vec<_>>();
        let mut where_clause = parse_where(&encode_query(&filter_params));

        if let Some(raw_where) = first(&request.query, "_where") {
            if let Ok(parsed) = serde_json::from_str::<Value>(raw_where) {
                if let Some(parsed) = parsed.as_object() {
                    where_clause = parsed.clone();
                }
            }
        }

        let page = first(&request.query, "_page").and_then(js_parse_int);
        let per_page = first(&request.query, "_per_page").and_then(js_parse_int);
        let embed = values(&request.query, "_embed")
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let options = FindOptions {
            where_clause,
            sort: first(&request.query, "_sort").map(str::to_string),
            page,
            per_page,
            embed,
        };

        let service = Service::new(store.id_mode());
        match service.find(&store.data, name, &options) {
            Some(result) => self.json_response(
                request,
                200,
                result.into_value(),
                Vec::new(),
                Generation::V1,
            ),
            None => self.not_found(request, Generation::V1),
        }
    }

    fn list_v0(&self, store: &Store, request: &HttpRequest, name: &str) -> HttpResponse {
        let Some(items) = store.data.get(name).and_then(Value::as_array) else {
            return self.not_found(request, Generation::V0);
        };
        let mut results = items.to_vec();

        let q = first(&request.query, "q").map(str::to_string);
        let start = first(&request.query, "_start").and_then(js_parse_int);
        let end = first(&request.query, "_end").and_then(js_parse_int);
        let page = first(&request.query, "_page").and_then(js_parse_int);
        let sort = first(&request.query, "_sort").map(str::to_string);
        let order = first(&request.query, "_order").map(str::to_string);
        let limit = first(&request.query, "_limit").and_then(js_parse_int);
        let embeds = values(&request.query, "_embed")
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();
        let expands = values(&request.query, "_expand")
            .into_iter()
            .map(str::to_string)
            .collect::<Vec<_>>();

        let reserved = [
            "q", "_start", "_end", "_page", "_sort", "_order", "_limit", "_embed", "_expand",
            "_delay",
        ];
        let mut filter_keys = Vec::<String>::new();
        for (key, _) in &request.query {
            if reserved.contains(&key.as_str()) || filter_keys.contains(key) {
                continue;
            }
            if key == "callback"
                || key == "_"
                || key.ends_with("_lte")
                || key.ends_with("_gte")
                || key.ends_with("_ne")
                || key.ends_with("_like")
                || results.iter().any(|item| {
                    item.as_object()
                        .and_then(|item| crate::service::get_path(item, key))
                        .is_some()
                })
            {
                filter_keys.push(key.clone());
            }
        }

        if let Some(q) = q {
            let q = q.to_lowercase();
            results.retain(|item| deep_query(item, &q));
        }

        for key in filter_keys {
            if key == "callback" || key == "_" {
                continue;
            }
            let filter_values = values(&request.query, &key)
                .into_iter()
                .map(str::to_string)
                .collect::<Vec<_>>();
            let is_different = key.ends_with("_ne");
            let is_range = key.ends_with("_lte") || key.ends_with("_gte");
            let is_like = key.ends_with("_like");
            let path = key
                .trim_end_matches("_lte")
                .trim_end_matches("_gte")
                .trim_end_matches("_ne")
                .trim_end_matches("_like")
                .to_string();

            if is_like {
                for value in &filter_values {
                    if let Err(error) = regex::RegexBuilder::new(value)
                        .case_insensitive(true)
                        .build()
                    {
                        let detail = if value == "[" {
                            "Unterminated character class".to_string()
                        } else {
                            error
                                .to_string()
                                .lines()
                                .next()
                                .unwrap_or("invalid regular expression")
                                .trim_start_matches("regex parse error:")
                                .trim()
                                .to_string()
                        };
                        return self.v0_upstream_error(
                            request,
                            500,
                            &format!(
                                "SyntaxError: Invalid regular expression: /{}/i: {}",
                                value, detail
                            ),
                        );
                    }
                }
            }

            results.retain(|element| {
                let outcomes = filter_values
                    .iter()
                    .map(|value| {
                        let Some(element) = element.as_object() else {
                            return false;
                        };
                        let Some(element_value) = crate::service::get_path(element, &path) else {
                            return false;
                        };
                        if element_value.is_null() {
                            return false;
                        }

                        if is_range {
                            if key.ends_with("_gte") {
                                js_string_lte_value(value, element_value)
                            } else {
                                js_string_gte_value(value, element_value)
                            }
                        } else if is_different {
                            value != &js_value_to_string(element_value)
                        } else if is_like {
                            regex::RegexBuilder::new(value)
                                .case_insensitive(true)
                                .build()
                                .ok()
                                .is_some_and(|regex| {
                                    regex.is_match(&js_value_to_string(element_value))
                                })
                        } else {
                            value == &js_value_to_string(element_value)
                        }
                    })
                    .collect::<Vec<_>>();

                if is_different {
                    outcomes.iter().all(|matched| *matched)
                } else {
                    outcomes.iter().any(|matched| *matched)
                }
            });
        }

        if let Some(sort) = sort {
            let orders = order
                .unwrap_or_default()
                .split(',')
                .map(str::trim)
                .map(str::to_string)
                .collect::<Vec<_>>();
            sort_values(&mut results, &sort, Some(&orders));
        }

        let total = results.len();
        let mut extra_headers = Vec::new();
        let mut sliced = results;
        if end.is_some() || limit.is_some() || page.is_some() {
            extra_headers.push(("X-Total-Count".to_string(), total.to_string()));
            extra_headers.push((
                "Access-Control-Expose-Headers".to_string(),
                if page.is_some() {
                    "X-Total-Count, Link".to_string()
                } else {
                    "X-Total-Count".to_string()
                },
            ));
        }

        if let Some(raw_page) = page {
            let current_page = if raw_page >= 1 { raw_page } else { 1 };
            let per_page = limit.unwrap_or(10).max(1);
            let start_index = ((current_page - 1) * per_page).max(0) as usize;
            let end_index = (current_page * per_page).max(0) as usize;
            let page_items = if start_index >= sliced.len() {
                Vec::new()
            } else {
                sliced[start_index..end_index.min(sliced.len())].to_vec()
            };

            let mut links = Vec::new();
            if !page_items.is_empty() {
                let full_url = full_url(request);
                let add_link = |links: &mut Vec<String>, relation: &str, target: i64| {
                    let needle = format!("page={}", current_page);
                    let replacement = format!("page={}", target);
                    let url = full_url.replacen(&needle, &replacement, 1);
                    links.push(format!("<{}>; rel=\"{}\"", url, relation));
                };

                let has_prev = current_page > 1;
                let has_next = end_index < total;
                let paginated = page_items.len() != total;
                if paginated {
                    add_link(&mut links, "first", 1);
                }
                if has_prev {
                    add_link(&mut links, "prev", current_page - 1);
                }
                if has_next {
                    add_link(&mut links, "next", current_page + 1);
                }
                if paginated {
                    let last = ((total as i64) + per_page - 1) / per_page;
                    add_link(&mut links, "last", last);
                }
            }
            // Express's res.links({}) still emits an empty Link header when
            // the requested page has no items.
            extra_headers.push(("Link".to_string(), links.join(", ")));
            sliced = page_items;
        } else if let Some(end) = end {
            let start_index = start.unwrap_or(0).max(0) as usize;
            let end_index = end.max(0) as usize;
            sliced = if start_index >= sliced.len() {
                Vec::new()
            } else {
                sliced[start_index..end_index.min(sliced.len())].to_vec()
            };
        } else if let Some(limit) = limit {
            let start_index = start.unwrap_or(0).max(0) as usize;
            let end_index = start_index.saturating_add(limit.max(0) as usize);
            sliced = if start_index >= sliced.len() {
                Vec::new()
            } else {
                sliced[start_index..end_index.min(sliced.len())].to_vec()
            };
        }

        let mode = store.id_mode();
        sliced = sliced
            .iter()
            .map(|item| {
                let Some(object) = item.as_object() else {
                    return item.clone();
                };
                let mut item = object.clone();
                for related in &embeds {
                    item = embed(&store.data, name, &item, related, mode);
                }
                for related in &expands {
                    item = embed(&store.data, name, &item, related, mode);
                }
                Value::Object(item)
            })
            .collect();

        self.json_response(
            request,
            200,
            Value::Array(sliced),
            extra_headers,
            Generation::V0,
        )
    }

    fn generation_for_query(&self, query: &QueryParams, nested: bool) -> Generation {
        match self.options.compat {
            CompatMode::V0 => return Generation::V0,
            CompatMode::V1 => return Generation::V1,
            CompatMode::Auto => {}
        }
        if nested {
            return Generation::V0;
        }

        let v0_style = has(query, "_limit")
            || has(query, "_expand")
            || has(query, "_order")
            || has(query, "q")
            || has(query, "_start")
            || has(query, "_end")
            || has(query, "_delay")
            || query.iter().any(|(key, _)| {
                key.ends_with("_gte")
                    || key.ends_with("_lte")
                    || key.ends_with("_ne")
                    || key.ends_with("_like")
            });
        if v0_style {
            Generation::V0
        } else {
            Generation::V1
        }
    }

    /// Whether a HEAD response should be written without tiny_http's automatic
    /// `Content-Length: 0`. Upstream v1's API responses are unframed for HEAD,
    /// while v0 and v1 static-file responses retain an explicit length.
    pub fn use_unframed_head_response(
        &self,
        request: &HttpRequest,
        response: &HttpResponse,
    ) -> bool {
        request.method == "HEAD"
            && self.generation_for_query(&request.query, false) == Generation::V1
            && !response
                .headers
                .iter()
                .any(|(name, value)| name == "Cache-Control" && value == "no-store")
    }

    fn parse_object_body(
        &self,
        request: &HttpRequest,
        generation: Generation,
    ) -> Result<Item, HttpResponse> {
        if request.body.is_empty() {
            return Ok(Map::new());
        }

        let content_type = request.get_header("content-type").unwrap_or("");
        if generation == Generation::V0
            && content_type.contains("application/x-www-form-urlencoded")
        {
            let body = String::from_utf8_lossy(&request.body);
            let mut object = Map::new();
            for (key, value) in parse_query(&body) {
                object.insert(key, Value::String(value));
            }
            return Ok(object);
        }

        match serde_json::from_slice::<Value>(&request.body) {
            Ok(Value::Object(object)) => Ok(object),
            Ok(_) => Err(self.json_response(
                request,
                400,
                json!({ "error": "Body must be a JSON object" }),
                Vec::new(),
                generation,
            )),
            Err(error) => {
                let message = node_json_error_message(&request.body, &error);
                let escaped = html_escape_error(&message);
                if generation == Generation::V1 {
                    Err(self.finalize(
                        request,
                        500,
                        escaped.into_bytes(),
                        "text/plain; charset=utf-8",
                        vec![("X-Content-Type-Options".to_string(), "nosniff".to_string())],
                        generation,
                    ))
                } else {
                    let body = format!(
                        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Error</title>\n</head>\n<body>\n<pre>SyntaxError: {}</pre>\n</body>\n</html>\n",
                        escaped
                    );
                    let mut response = self.finalize(
                        request,
                        400,
                        body.into_bytes(),
                        "text/html; charset=utf-8",
                        vec![
                            ("Cache-Control".to_string(), "no-cache".to_string()),
                            ("Pragma".to_string(), "no-cache".to_string()),
                            ("Expires".to_string(), "-1".to_string()),
                            (
                                "Content-Security-Policy".to_string(),
                                "default-src 'none'".to_string(),
                            ),
                            ("X-Content-Type-Options".to_string(), "nosniff".to_string()),
                        ],
                        generation,
                    );
                    // The parse failure happens in v0's first body-parser
                    // middleware, before the router's method-override middleware
                    // has a chance to add its Vary token.
                    for (name, value) in &mut response.headers {
                        if name == "Vary" {
                            *value = "Origin, Accept-Encoding".to_string();
                        }
                    }
                    Err(response)
                }
            }
        }
    }

    fn v0_upstream_error(&self, request: &HttpRequest, status: u16, body: &str) -> HttpResponse {
        self.finalize(
            request,
            status,
            body.as_bytes().to_vec(),
            "text/html; charset=utf-8",
            vec![
                ("Cache-Control".to_string(), "no-cache".to_string()),
                ("Pragma".to_string(), "no-cache".to_string()),
                ("Expires".to_string(), "-1".to_string()),
            ],
            Generation::V0,
        )
    }

    fn not_found(&self, request: &HttpRequest, generation: Generation) -> HttpResponse {
        let body = match generation {
            Generation::V0 => json!({}),
            Generation::V1 => json!({ "error": "Not Found" }),
        };
        self.json_response(request, 404, body, Vec::new(), generation)
    }

    fn json_response(
        &self,
        request: &HttpRequest,
        status: u16,
        value: Value,
        extra_headers: Vec<(String, String)>,
        generation: Generation,
    ) -> HttpResponse {
        let mut body = serde_json::to_vec_pretty(&value).unwrap_or_else(|_| b"null".to_vec());
        let mut content_type = match generation {
            Generation::V1 => "application/json",
            Generation::V0 => "application/json; charset=utf-8",
        };
        let mut headers = extra_headers;
        if generation == Generation::V0 {
            headers.push(("Cache-Control".to_string(), "no-cache".to_string()));
            headers.push(("Pragma".to_string(), "no-cache".to_string()));
            headers.push(("Expires".to_string(), "-1".to_string()));
            headers.push(("X-Content-Type-Options".to_string(), "nosniff".to_string()));
            if let Some(callback) =
                first(&request.query, "callback").filter(|value| !value.is_empty())
            {
                let callback = callback
                    .chars()
                    .filter(|ch| {
                        ch.is_ascii_alphanumeric() || matches!(ch, '_' | '$' | '.' | '[' | ']')
                    })
                    .collect::<String>();
                if !callback.is_empty() {
                    let json = String::from_utf8_lossy(&body)
                        .replace('\u{2028}', "\\u2028")
                        .replace('\u{2029}', "\\u2029");
                    body = format!(
                        "/**/ typeof {} === 'function' && {}({});",
                        callback, callback, json
                    )
                    .into_bytes();
                    content_type = "text/javascript; charset=utf-8";
                }
            }
        }
        self.finalize(request, status, body, content_type, headers, generation)
    }

    fn finalize(
        &self,
        request: &HttpRequest,
        status: u16,
        body: Vec<u8>,
        content_type: &str,
        extra_headers: Vec<(String, String)>,
        generation: Generation,
    ) -> HttpResponse {
        let mut headers = if content_type.is_empty() {
            Vec::new()
        } else {
            vec![("Content-Type".to_string(), content_type.to_string())]
        };
        match generation {
            Generation::V1 => {
                headers.push(("Access-Control-Allow-Origin".to_string(), "*".to_string()));
                headers.push((
                    "Access-Control-Allow-Methods".to_string(),
                    "GET, HEAD, PUT, PATCH, POST, DELETE".to_string(),
                ));
                let requested_headers = request
                    .get_header("access-control-request-headers")
                    .unwrap_or("content-type");
                for header in requested_headers.split(',').map(str::trim) {
                    if !header.is_empty() {
                        headers.push((
                            "Access-Control-Allow-Headers".to_string(),
                            header.to_string(),
                        ));
                    }
                }
            }
            Generation::V0 => {
                if let Some(origin) = request.get_header("origin") {
                    headers.push((
                        "Access-Control-Allow-Origin".to_string(),
                        origin.to_string(),
                    ));
                }
                headers.push((
                    "Vary".to_string(),
                    if request.method == "OPTIONS" {
                        "Origin, Access-Control-Request-Headers".to_string()
                    } else if request.method == "POST" {
                        "Origin, X-HTTP-Method-Override, Accept-Encoding".to_string()
                    } else {
                        "Origin, Accept-Encoding".to_string()
                    },
                ));
                headers.push((
                    "Access-Control-Allow-Credentials".to_string(),
                    "true".to_string(),
                ));
                if request.method == "OPTIONS" {
                    headers.push((
                        "Access-Control-Allow-Methods".to_string(),
                        "GET,HEAD,PUT,PATCH,POST,DELETE".to_string(),
                    ));
                    if let Some(requested_headers) =
                        request.get_header("access-control-request-headers")
                    {
                        headers.push((
                            "Access-Control-Allow-Headers".to_string(),
                            requested_headers.to_string(),
                        ));
                    }
                }
            }
        }
        headers.extend(extra_headers);
        HttpResponse {
            status,
            headers,
            body,
        }
    }

    fn preflight(&self, request: &HttpRequest) -> HttpResponse {
        let generation = self.generation_for_query(&request.query, false);
        self.finalize(request, 204, Vec::new(), "", Vec::new(), generation)
    }

    fn try_static(&self, request: &HttpRequest) -> Option<HttpResponse> {
        let relative = request.path.trim_start_matches('/');
        let relative = if relative.is_empty() {
            "index.html"
        } else {
            relative
        };
        let mut relative_path = PathBuf::new();
        for part in Path::new(relative).components() {
            match part {
                Component::Normal(part) => relative_path.push(part),
                Component::CurDir => {}
                _ => return None,
            }
        }

        for directory in &self.options.static_dirs {
            let candidate = directory.join(&relative_path);
            if !candidate.is_file() {
                continue;
            }
            let body = fs::read(&candidate).ok()?;
            let generation = self.generation_for_query(&request.query, false);
            let content_type = mime_type(&candidate, generation);
            return Some(self.static_response(request, body, content_type, generation));
        }

        if self.options.compat == CompatMode::V0 {
            let embedded = match relative_path.to_str() {
                Some("index.html") => Some((
                    &include_bytes!("../assets/v0/index.html")[..],
                    "text/html; charset=UTF-8",
                )),
                Some("script.js") => Some((
                    &include_bytes!("../assets/v0/script.js")[..],
                    "text/javascript; charset=UTF-8",
                )),
                Some("style.css") => Some((
                    &include_bytes!("../assets/v0/style.css")[..],
                    "text/css; charset=UTF-8",
                )),
                Some("favicon.ico") => Some((
                    &include_bytes!("../assets/v0/favicon.ico")[..],
                    "image/x-icon",
                )),
                _ => None,
            };
            if let Some((body, content_type)) = embedded {
                return Some(self.static_response(
                    request,
                    body.to_vec(),
                    content_type,
                    Generation::V0,
                ));
            }
        }
        None
    }

    fn static_response(
        &self,
        request: &HttpRequest,
        body: Vec<u8>,
        content_type: &str,
        generation: Generation,
    ) -> HttpResponse {
        let mut response = self.finalize(request, 200, body, content_type, Vec::new(), generation);
        if generation == Generation::V1 {
            // upstream v1 mounts sirv before its CORS middleware.
            response
                .headers
                .retain(|(name, _)| !name.starts_with("Access-Control-"));
        }
        response.headers.push((
            "Cache-Control".to_string(),
            if generation == Generation::V1 {
                "no-store".to_string()
            } else {
                "public, max-age=0".to_string()
            },
        ));
        response
    }

    fn index_response(&self, request: &HttpRequest) -> HttpResponse {
        let data = {
            let store = read_lock(&self.store);
            store.data.clone()
        };
        let body = render_v1_index(&data);
        let generation = self.generation_for_query(&request.query, false);
        self.finalize(
            request,
            200,
            body.into_bytes(),
            "text/html; charset=utf-8",
            Vec::new(),
            generation,
        )
    }
}

fn render_v1_index(data: &Data) -> String {
    let template = include_str!("../../views/index.html");
    let body_start = template.find("  <body>").unwrap_or(0);
    let mut out = template[..body_start].to_string();
    out.push_str(
        "  <body>\n    \n    <header>\n      <div class=\"topbar\">\n        <a href=\"https://github.com/typicode/json-server\" target=\"_blank\">json-server</a>\n        <a href=\"https://github.com/typicode/json-server\" target=\"_blank\">README</a>\n      </div>\n      <div class=\"intro\">Available REST resources from db.json.</div>\n    </header>\n\n    <div class=\"section-title\">Resources</div>\n\n    <div class=\"list\">\n",
    );

    if data.is_empty() {
        out.push_str(
            "            <span class=\"empty\">No resources in db.json.</span>\n          </div>\n",
        );
    } else {
        for (index, (name, value)) in data.iter().enumerate() {
            let meta = if let Some(array) = value.as_array() {
                format!("{} items", array.len())
            } else {
                "object".to_string()
            };
            let indent = if index == 0 { 13 } else { 12 };
            out.push_str(&format!(
                "{}<a href=\"/{}\">\n        <span>/{}</span>\n        <span class=\"meta\">\n           {}         </span>\n      </a>\n",
                " ".repeat(indent),
                html_escape(name),
                html_escape(name),
                html_escape(&meta),
            ));
        }
        out.push_str("           </div>\n");
    }

    out.push_str(
        "\n    <footer>\n      <span>To replace this page, create public/index.html.</span>\n    </footer>\n\n    <a href=\"https://github.com/sponsors/typicode\" target=\"_blank\" class=\"heart\">❤</a>\n\n  </body>\n</html>\n",
    );
    out
}

fn persist_or_error(store: &Store, request: &HttpRequest, app: &App) -> Result<(), HttpResponse> {
    store.persist().map_err(|error| {
        app.json_response(
            request,
            500,
            json!({ "error": format!("Failed to persist database: {}", error) }),
            Vec::new(),
            Generation::V1,
        )
    })
}

fn node_json_error_message(input: &[u8], error: &serde_json::Error) -> String {
    let text = String::from_utf8_lossy(input);
    let trimmed = text.trim_start();
    let column = error.column().max(1);
    if trimmed.starts_with('{') {
        return format!(
            "Expected property name or '}}' in JSON at position {} (line {} column {})",
            column.saturating_sub(1),
            error.line(),
            column
        );
    }

    let mut chars = trimmed.chars();
    let first = chars.next().unwrap_or('\0');
    // V8 treats an alphabetic token beginning with a JSON literal prefix
    // (notably `t` for `true`) as valid until its second character.
    let literal_prefix = first.is_ascii_alphabetic() && matches!(first, 't' | 'f' | 'n');
    let token = if literal_prefix {
        chars.next().unwrap_or(first)
    } else {
        first
    };
    if token == '\0' {
        "Unexpected end of JSON input".to_string()
    } else {
        let token_index = usize::from(literal_prefix);
        let excerpt_len = token_index + 10;
        let excerpt = if trimmed.chars().count() > excerpt_len {
            format!(
                "{}\"...",
                trimmed.chars().take(excerpt_len).collect::<String>()
            )
        } else {
            format!("{}\"", trimmed)
        };
        format!(
            "Unexpected token '{}', \"{} is not valid JSON",
            token, excerpt
        )
    }
}

fn html_escape_error(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn normalize_route_path(path: &str) -> String {
    if path.len() > 1 && path.ends_with('/') {
        path.trim_end_matches('/').to_string()
    } else {
        path.to_string()
    }
}

fn read_lock(store: &RwLock<Store>) -> RwLockReadGuard<'_, Store> {
    store
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn write_lock(store: &RwLock<Store>) -> RwLockWriteGuard<'_, Store> {
    store
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn deep_query(value: &Value, q: &str) -> bool {
    match value {
        Value::Array(values) => values.iter().any(|value| deep_query(value, q)),
        Value::Object(object) => object.values().any(|value| deep_query(value, q)),
        Value::Null | Value::Bool(false) => false,
        Value::Number(number) if number.as_f64() == Some(0.0) => false,
        Value::String(value) if value.is_empty() => false,
        _ => js_value_to_string(value).to_lowercase().contains(q),
    }
}

fn js_string_lte_value(query: &str, element: &Value) -> bool {
    match element {
        Value::String(element) => query <= element.as_str(),
        Value::Number(number) => query
            .parse::<f64>()
            .ok()
            .zip(number.as_f64())
            .is_some_and(|(query, element)| query <= element),
        Value::Bool(value) => query
            .parse::<f64>()
            .ok()
            .is_some_and(|query| query <= if *value { 1.0 } else { 0.0 }),
        _ => false,
    }
}

fn js_string_gte_value(query: &str, element: &Value) -> bool {
    match element {
        Value::String(element) => query >= element.as_str(),
        Value::Number(number) => query
            .parse::<f64>()
            .ok()
            .zip(number.as_f64())
            .is_some_and(|(query, element)| query >= element),
        Value::Bool(value) => query
            .parse::<f64>()
            .ok()
            .is_some_and(|query| query >= if *value { 1.0 } else { 0.0 }),
        _ => false,
    }
}

fn full_url(request: &HttpRequest) -> String {
    let root = request_root(request);
    if request.raw_query.is_empty() {
        format!("{}{}", root, normalize_route_path(&request.path))
    } else {
        format!(
            "{}{}?{}",
            root,
            normalize_route_path(&request.path),
            request.raw_query
        )
    }
}

fn request_root(request: &HttpRequest) -> String {
    format!(
        "http://{}",
        request.get_header("host").unwrap_or("localhost")
    )
}

fn mime_type(path: &Path, generation: Generation) -> &'static str {
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if generation == Generation::V1 {
        return match extension.as_str() {
            "html" | "htm" => "text/html",
            "css" => "text/css",
            "js" | "mjs" => "text/javascript",
            "json" => "application/json",
            "svg" => "image/svg+xml",
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "ico" => "image/x-icon",
            "txt" => "text/plain",
            "xml" => "application/xml",
            "pdf" => "application/pdf",
            "wasm" => "application/wasm",
            _ => "application/octet-stream",
        };
    }
    match extension.as_str() {
        "html" | "htm" => "text/html; charset=UTF-8",
        "css" => "text/css; charset=UTF-8",
        "js" | "mjs" => "text/javascript; charset=UTF-8",
        "json" => "application/json; charset=UTF-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "ico" => "image/x-icon",
        "txt" => "text/plain; charset=UTF-8",
        "xml" => "application/xml; charset=UTF-8",
        "pdf" => "application/pdf",
        "wasm" => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn apply_rewrites(request: &mut HttpRequest, routes: &[(String, String)]) {
    for (pattern, replacement) in routes {
        if let Some((path, raw_query)) =
            rewrite_once(pattern, replacement, &request.path, &request.query)
        {
            request.path = path;
            request.raw_query = raw_query;
            request.query = parse_query(&request.raw_query);
            return;
        }
    }
}

fn rewrite_once(
    pattern: &str,
    replacement: &str,
    path: &str,
    query: &QueryParams,
) -> Option<(String, String)> {
    let pattern = pattern.replace("\\?", "?");
    let (pattern_path, pattern_query) = pattern.split_once('?').unwrap_or((pattern.as_str(), ""));
    let (regex, capture_names) = compile_rewrite_pattern(pattern_path)?;
    let captures = regex.captures(path)?;

    let mut values_by_name = Map::<String, Value>::new();
    for (index, name) in capture_names.iter().enumerate() {
        if let Some(value) = captures.get(index + 1) {
            values_by_name.insert(name.clone(), Value::String(value.as_str().to_string()));
        }
    }

    let pattern_query = pattern_query.strip_prefix('?').unwrap_or(pattern_query);
    let pattern_query_params = parse_query(pattern_query);
    for (key, expected) in &pattern_query_params {
        let actual = first(query, key)?;
        if let Some(parameter) = expected.strip_prefix(':') {
            values_by_name.insert(parameter.to_string(), Value::String(actual.to_string()));
        } else if actual != expected {
            return None;
        }
    }

    let rewritten = substitute_rewrite(replacement, &values_by_name);
    let (rewritten_path, rewritten_query) = rewritten
        .split_once('?')
        .unwrap_or((rewritten.as_str(), ""));
    let raw_query = if !rewritten_query.is_empty() {
        encode_query(&parse_query(rewritten_query))
    } else if pattern_query_params.is_empty() {
        encode_query(query)
    } else {
        String::new()
    };
    Some((rewritten_path.to_string(), raw_query))
}

fn compile_rewrite_pattern(pattern: &str) -> Option<(Regex, Vec<String>)> {
    let mut regex = String::from("^");
    let mut names = Vec::new();
    let chars = pattern.chars().collect::<Vec<_>>();
    let mut index = 0;
    while index < chars.len() {
        match chars[index] {
            ':' => {
                let start = index + 1;
                let mut end = start;
                while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_')
                {
                    end += 1;
                }
                if end == start {
                    regex.push_str(&regex::escape(":"));
                    index += 1;
                    continue;
                }
                names.push(chars[start..end].iter().collect::<String>());
                regex.push_str("([^/?&#]+?)");
                index = end;
            }
            '*' => {
                names.push("$1".to_string());
                regex.push_str("(.*)");
                index += 1;
            }
            ch => {
                regex.push_str(&regex::escape(&ch.to_string()));
                index += 1;
            }
        }
    }
    regex.push('$');
    Some((Regex::new(&regex).ok()?, names))
}

fn substitute_rewrite(replacement: &str, values: &Map<String, Value>) -> String {
    let chars = replacement.chars().collect::<Vec<_>>();
    let mut out = String::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == ':' {
            let start = index + 1;
            let mut end = start;
            while end < chars.len() && (chars[end].is_ascii_alphanumeric() || chars[end] == '_') {
                end += 1;
            }
            if end > start {
                let name = chars[start..end].iter().collect::<String>();
                if let Some(value) = values.get(&name).and_then(Value::as_str) {
                    out.push_str(value);
                    index = end;
                    continue;
                }
            }
        } else if chars[index] == '$' && chars.get(index + 1) == Some(&'1') {
            if let Some(value) = values.get("$1").and_then(Value::as_str) {
                out.push_str(value);
                index += 2;
                continue;
            }
        }
        out.push(chars[index]);
        index += 1;
    }
    out
}

pub fn create_app(store: Arc<RwLock<Store>>, options: AppOptions) -> App {
    App::new(store, options)
}

#[allow(dead_code)]
fn keep_json_object_referenced(_: &JsonObject) {}
#[allow(dead_code)]
fn keep_data_referenced(_: &Data) {}
#[allow(dead_code)]
fn keep_find_result_referenced(_: &FindResult) {}
