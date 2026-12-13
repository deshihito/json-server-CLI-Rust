use serde_json::{Map, Value};

use crate::inflection::{pluralize, singularize};
use crate::matches_where::{js_strict_eq, matches_where};
use crate::paginate::{paginate, PaginationResult};
use crate::parse_where::JsonObject;
use crate::random_id::{nanoid7, random_id};

pub type Item = Map<String, Value>;
pub type Data = Map<String, Value>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum IdMode {
    /// v1: ids are strings in memory and newly created ids are random base64url strings.
    String,
    /// v0.17.4: numeric ids stay numeric; newly created numeric-id resources increment.
    Preserve,
}

#[derive(Clone, Debug, Default)]
pub struct FindOptions {
    pub where_clause: JsonObject,
    pub sort: Option<String>,
    pub page: Option<i64>,
    pub per_page: Option<i64>,
    pub embed: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum FindResult {
    Items(Vec<Item>),
    Paginated(PaginationResult<Item>),
    Object(Item),
}

impl FindResult {
    pub fn into_value(self) -> Value {
        match self {
            Self::Items(items) => Value::Array(items.into_iter().map(Value::Object).collect()),
            Self::Paginated(result) => serde_json::to_value(result).unwrap_or(Value::Null),
            Self::Object(object) => Value::Object(object),
        }
    }
}

pub fn is_item(value: &Value) -> bool {
    matches!(value, Value::Object(_))
}

pub fn get_path<'a>(item: &'a Item, path: &str) -> Option<&'a Value> {
    let mut current: Option<&Value> = None;
    for (index, part) in path.split('.').enumerate() {
        if index == 0 {
            current = item.get(part);
        } else {
            current = current?.as_object()?.get(part);
        }
    }
    current
}

pub fn id_matches(candidate: &Value, id: &str, mode: IdMode) -> bool {
    match candidate {
        Value::String(candidate) => candidate == id,
        Value::Number(number) if mode == IdMode::Preserve => {
            if let Some(integer) = number.as_i64() {
                integer.to_string() == id
            } else if let Some(unsigned) = number.as_u64() {
                unsigned.to_string() == id
            } else {
                number
                    .as_f64()
                    .is_some_and(|number| crate::query::js_number_to_string(number) == id)
            }
        }
        _ => false,
    }
}

pub(crate) fn ids_equal(left: &Value, right: &Value, mode: IdMode) -> bool {
    if js_strict_eq(left, right) {
        return true;
    }
    if mode != IdMode::Preserve {
        return false;
    }
    match (left, right) {
        (Value::String(string), Value::Number(_)) => id_matches(right, string, mode),
        (Value::Number(_), Value::String(string)) => id_matches(left, string, mode),
        _ => false,
    }
}

pub fn embed(data: &Data, name: &str, item: &Item, related: &str, mode: IdMode) -> Item {
    let mut embedded = item.clone();

    if singularize(related) == related {
        let plural = pluralize(related);
        let Some(Value::Array(related_data)) = data.get(&plural) else {
            return embedded;
        };
        let foreign_key = format!("{}Id", related);
        let related_item = related_data
            .iter()
            .filter_map(Value::as_object)
            .find(
                |related_item| match (related_item.get("id"), item.get(&foreign_key)) {
                    (Some(id), Some(foreign_id)) => ids_equal(id, foreign_id, mode),
                    _ => false,
                },
            );
        if let Some(related_item) = related_item {
            embedded.insert(related.to_string(), Value::Object(related_item.clone()));
        }
        return embedded;
    }

    let Some(Value::Array(related_data)) = data.get(related) else {
        return embedded;
    };

    let foreign_key = format!("{}Id", singularize(name));
    let related_items = related_data
        .iter()
        .filter_map(Value::as_object)
        .filter(
            |related_item| match (related_item.get(&foreign_key), item.get("id")) {
                (Some(foreign_id), Some(id)) => ids_equal(foreign_id, id, mode),
                _ => false,
            },
        )
        .cloned()
        .map(Value::Object)
        .collect::<Vec<_>>();

    embedded.insert(related.to_string(), Value::Array(related_items));
    embedded
}

fn collection<'a>(data: &'a Data, name: &str) -> Option<&'a Vec<Value>> {
    data.get(name).and_then(Value::as_array)
}

fn collection_mut<'a>(data: &'a mut Data, name: &str) -> Option<&'a mut Vec<Value>> {
    data.get_mut(name).and_then(Value::as_array_mut)
}

fn nullify_foreign_key(data: &mut Data, name: &str, id: &str, mode: IdMode) {
    let foreign_key = format!("{}Id", singularize(name));
    let target_id = Value::String(id.to_string());

    for (key, items) in data.iter_mut() {
        if key == name {
            continue;
        }
        let Some(items) = items.as_array_mut() else {
            continue;
        };
        for item in items.iter_mut().filter_map(Value::as_object_mut) {
            let matches = item
                .get(&foreign_key)
                .is_some_and(|foreign_id| ids_equal(foreign_id, &target_id, mode));
            if matches {
                item.insert(foreign_key.clone(), Value::Null);
            }
        }
    }
}

fn delete_dependents(data: &mut Data, name: &str, dependents: &[String]) {
    let foreign_key = format!("{}Id", singularize(name));
    let keys = data.keys().cloned().collect::<Vec<_>>();

    for key in keys {
        if key == name || !dependents.iter().any(|dependent| dependent == &key) {
            continue;
        }
        if let Some(items) = data.get_mut(&key).and_then(Value::as_array_mut) {
            items.retain(|item| {
                item.as_object().and_then(|item| item.get(&foreign_key)) != Some(&Value::Null)
            });
        }
    }
}

fn compare_json(left: &Value, right: &Value) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    fn rank(value: &Value) -> u8 {
        match value {
            Value::Null => 0,
            Value::Bool(_) => 1,
            Value::Number(_) => 2,
            Value::String(_) => 3,
            Value::Array(_) => 4,
            Value::Object(_) => 5,
        }
    }

    match (left, right) {
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Bool(left), Value::Bool(right)) => left.cmp(right),
        (Value::Number(left), Value::Number(right)) => left
            .as_f64()
            .unwrap_or(f64::NAN)
            .partial_cmp(&right.as_f64().unwrap_or(f64::NAN))
            .unwrap_or(Ordering::Equal),
        (Value::String(left), Value::String(right)) => left.cmp(right),
        (Value::Array(left), Value::Array(right)) => {
            for (left, right) in left.iter().zip(right.iter()) {
                let ordering = compare_json(left, right);
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
            left.len().cmp(&right.len())
        }
        _ => rank(left).cmp(&rank(right)),
    }
}

fn compare_items(
    left: &Item,
    right: &Item,
    keys: &[String],
    orders: Option<&[String]>,
) -> std::cmp::Ordering {
    for (index, raw_key) in keys.iter().enumerate() {
        let (key, descending) = if let Some(orders) = orders {
            (
                raw_key.as_str(),
                orders
                    .get(index)
                    .is_some_and(|order| order.eq_ignore_ascii_case("desc")),
            )
        } else if let Some(stripped) = raw_key.strip_prefix('-') {
            (stripped, true)
        } else {
            (raw_key.as_str(), false)
        };

        let left_value = get_path(left, key).unwrap_or(&Value::Null);
        let right_value = get_path(right, key).unwrap_or(&Value::Null);
        let ordering = compare_json(left_value, right_value);
        if ordering != std::cmp::Ordering::Equal {
            return if descending {
                ordering.reverse()
            } else {
                ordering
            };
        }
    }
    std::cmp::Ordering::Equal
}

fn sort_keys(sort: &str) -> Vec<String> {
    sort.split(',')
        .map(str::trim)
        .filter(|key| !key.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn sort_items(items: &mut [Item], sort: &str, orders: Option<&[String]>) {
    let keys = sort_keys(sort);
    items.sort_by(|left, right| compare_items(left, right, &keys, orders));
}

pub fn sort_values(items: &mut [Value], sort: &str, orders: Option<&[String]>) {
    let keys = sort_keys(sort);
    items.sort_by(|left, right| {
        for (index, raw_key) in keys.iter().enumerate() {
            let (key, descending) = if let Some(orders) = orders {
                (
                    raw_key.as_str(),
                    orders
                        .get(index)
                        .is_some_and(|order| order.eq_ignore_ascii_case("desc")),
                )
            } else if let Some(stripped) = raw_key.strip_prefix('-') {
                (stripped, true)
            } else {
                (raw_key.as_str(), false)
            };

            let ordering = match (left.as_object(), right.as_object()) {
                (Some(left), Some(right)) => compare_json(
                    get_path(left, key).unwrap_or(&Value::Null),
                    get_path(right, key).unwrap_or(&Value::Null),
                ),
                _ => compare_json(left, right),
            };
            if ordering != std::cmp::Ordering::Equal {
                return if descending {
                    ordering.reverse()
                } else {
                    ordering
                };
            }
        }
        std::cmp::Ordering::Equal
    });
}

fn sort_item_refs(items: &mut [&Item], sort: &str, orders: Option<&[String]>) {
    let keys = sort_keys(sort);
    items.sort_by(|left, right| compare_items(left, right, &keys, orders));
}

fn paginate_refs(
    items: &[&Item],
    page: i64,
    per_page: i64,
) -> crate::paginate::PaginationResult<Item> {
    let result = paginate(items, page, per_page);
    crate::paginate::PaginationResult {
        first: result.first,
        prev: result.prev,
        next: result.next,
        last: result.last,
        pages: result.pages,
        items: result.items,
        data: result.data.into_iter().cloned().collect(),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Service {
    pub id_mode: IdMode,
}

impl Service {
    pub fn new(id_mode: IdMode) -> Self {
        Self { id_mode }
    }

    pub fn has(data: &Data, name: &str) -> bool {
        data.contains_key(name)
    }

    pub fn find_by_id(&self, data: &Data, name: &str, id: &str, embeds: &[String]) -> Option<Item> {
        let items = collection(data, name)?;
        let mut item = items
            .iter()
            .filter_map(Value::as_object)
            .find(|item| {
                item.get("id")
                    .is_some_and(|candidate| id_matches(candidate, id, self.id_mode))
            })?
            .clone();

        for related in embeds {
            item = embed(data, name, &item, related, self.id_mode);
        }
        Some(item)
    }

    pub fn find(&self, data: &Data, name: &str, opts: &FindOptions) -> Option<FindResult> {
        let value = data.get(name)?;
        if let Value::Object(object) = value {
            return Some(FindResult::Object(object.clone()));
        }
        let items = value.as_array()?;

        if opts.embed.is_empty() {
            // Keep references through filter/sort/pagination and clone only the
            // rows that will actually be serialized. This is important for
            // large databases: unlike JavaScript objects, serde_json values are
            // expensive to deep-copy.
            let mut results = items
                .iter()
                .filter_map(Value::as_object)
                .filter(|item| matches_where(item, &opts.where_clause))
                .collect::<Vec<_>>();
            if let Some(sort) = &opts.sort {
                sort_item_refs(&mut results, sort, None);
            }

            if let Some(page) = opts.page {
                return Some(FindResult::Paginated(paginate_refs(
                    &results,
                    page,
                    opts.per_page.unwrap_or(10),
                )));
            }

            return Some(FindResult::Items(
                results.into_iter().cloned().collect::<Vec<_>>(),
            ));
        }

        // Include relationships before filtering, matching the v1 TypeScript
        // implementation (filters can therefore inspect embedded data too).
        let mut results = items
            .iter()
            .filter_map(Value::as_object)
            .cloned()
            .collect::<Vec<_>>();
        for related in &opts.embed {
            results = results
                .iter()
                .map(|item| embed(data, name, item, related, self.id_mode))
                .collect();
        }
        results.retain(|item| matches_where(item, &opts.where_clause));
        if let Some(sort) = &opts.sort {
            sort_items(&mut results, sort, None);
        }

        if let Some(page) = opts.page {
            return Some(FindResult::Paginated(paginate(
                &results,
                page,
                opts.per_page.unwrap_or(10),
            )));
        }

        Some(FindResult::Items(results))
    }

    pub fn create(&self, data: &mut Data, name: &str, body: &Item) -> Option<Item> {
        let items = collection(data, name)?.clone();
        let mut item = body.clone();

        let id = match self.id_mode {
            IdMode::String => Value::String(random_id()),
            IdMode::Preserve => {
                let provided = item.get("id").cloned();
                let id_available = provided.as_ref().is_some_and(|provided| {
                    !items.iter().filter_map(Value::as_object).any(|existing| {
                        existing.get("id").is_some_and(|existing_id| {
                            ids_equal(existing_id, provided, self.id_mode)
                        })
                    })
                });
                if id_available {
                    provided.expect("checked")
                } else {
                    create_v0_id(&items)
                }
            }
        };

        item.insert("id".to_string(), id);
        let items_mut = collection_mut(data, name)?;
        items_mut.push(Value::Object(item.clone()));
        Some(item)
    }

    pub fn update(&self, data: &mut Data, name: &str, body: &Item) -> Option<Item> {
        let existing = data.get(name)?;
        if existing.is_array() {
            return None;
        }
        if !existing.is_object() {
            return None;
        }
        let next_item = body.clone();
        data.insert(name.to_string(), Value::Object(next_item.clone()));
        Some(next_item)
    }

    pub fn patch(&self, data: &mut Data, name: &str, body: &Item) -> Option<Item> {
        let existing = data.get(name)?.as_object()?.clone();
        let mut next_item = existing;
        for (key, value) in body {
            next_item.insert(key.clone(), value.clone());
        }
        data.insert(name.to_string(), Value::Object(next_item.clone()));
        Some(next_item)
    }

    pub fn update_by_id(&self, data: &mut Data, name: &str, id: &str, body: &Item) -> Option<Item> {
        self.update_or_patch_by_id(data, name, id, body, false)
    }

    pub fn patch_by_id(&self, data: &mut Data, name: &str, id: &str, body: &Item) -> Option<Item> {
        self.update_or_patch_by_id(data, name, id, body, true)
    }

    fn update_or_patch_by_id(
        &self,
        data: &mut Data,
        name: &str,
        id: &str,
        body: &Item,
        is_patch: bool,
    ) -> Option<Item> {
        let items = collection_mut(data, name)?;
        let index = items.iter().position(|candidate| {
            candidate.as_object().is_some_and(|candidate| {
                candidate
                    .get("id")
                    .is_some_and(|candidate_id| id_matches(candidate_id, id, self.id_mode))
            })
        })?;
        let existing = items[index].as_object()?.clone();
        let id_value = match self.id_mode {
            IdMode::String => Value::String(id.to_string()),
            IdMode::Preserve => existing
                .get("id")
                .cloned()
                .unwrap_or(Value::String(id.to_string())),
        };

        let mut next_item = if is_patch { existing } else { Map::new() };
        for (key, value) in body {
            next_item.insert(key.clone(), value.clone());
        }
        next_item.insert("id".to_string(), id_value);
        items[index] = Value::Object(next_item.clone());
        Some(next_item)
    }

    pub fn destroy_by_id(
        &self,
        data: &mut Data,
        name: &str,
        id: &str,
        dependents: &[String],
    ) -> Option<Item> {
        let items = collection_mut(data, name)?;
        let index = items.iter().position(|candidate| {
            candidate.as_object().is_some_and(|candidate| {
                candidate
                    .get("id")
                    .is_some_and(|candidate_id| id_matches(candidate_id, id, self.id_mode))
            })
        })?;
        let removed = items.remove(index).as_object().cloned().unwrap_or_default();

        nullify_foreign_key(data, name, id, self.id_mode);
        delete_dependents(data, name, dependents);
        Some(removed)
    }

    /// v0.17.4 delete semantics: after deleting the resource, remove documents
    /// whose foreign keys no longer resolve. Unlike v1 this is automatic rather
    /// than opt-in through `_dependent`.
    pub fn destroy_v0_by_id(&self, data: &mut Data, name: &str, id: &str) -> Option<()> {
        let items = collection_mut(data, name)?;
        let index = items.iter().position(|candidate| {
            candidate.as_object().is_some_and(|candidate| {
                candidate
                    .get("id")
                    .is_some_and(|candidate_id| id_matches(candidate_id, id, self.id_mode))
            })
        })?;
        items.remove(index);

        let removable = get_removable(data, self.id_mode);
        for (collection_name, removable_id) in removable {
            if let Some(items) = collection_mut(data, &collection_name) {
                items.retain(|item| {
                    !item.as_object().is_some_and(|item| {
                        item.get("id")
                            .is_some_and(|id| ids_equal(id, &removable_id, self.id_mode))
                    })
                });
            }
        }
        Some(())
    }
}

pub(crate) fn create_v0_id(items: &[Value]) -> Value {
    if items.is_empty() {
        return Value::Number(1.into());
    }

    let mut max_numeric = None::<f64>;
    for item in items {
        if let Some(value) = item
            .as_object()
            .and_then(|item| item.get("id"))
            .and_then(Value::as_f64)
            .filter(|number| number.is_finite())
        {
            max_numeric = Some(max_numeric.map_or(value, |max: f64| max.max(value)));
        } else if !item.is_object() {
            // lodash-id can attach an `id` property to a JavaScript array
            // inserted as a collection item. JSON cannot persist that hidden
            // property, but while the server is running it still participates
            // in subsequent max-id allocation. Treat non-object collection
            // entries as occupying the next numeric id in insertion order.
            if let Some(max) = max_numeric {
                max_numeric = Some(max + 1.0);
            }
        }
    }

    if let Some(max_numeric) = max_numeric {
        let incremented = max_numeric + 1.0;
        if incremented.fract() == 0.0
            && incremented >= i64::MIN as f64
            && incremented <= i64::MAX as f64
        {
            return Value::Number((incremented as i64).into());
        }
        if let Some(number) = serde_json::Number::from_f64(incremented) {
            return Value::Number(number);
        }
    }

    Value::String(nanoid7())
}

fn get_removable(data: &Data, mode: IdMode) -> Vec<(String, Value)> {
    let mut removable = Vec::new();

    for (collection_name, collection_value) in data {
        let Some(items) = collection_value.as_array() else {
            continue;
        };
        for item in items.iter().filter_map(Value::as_object) {
            let Some(item_id) = item.get("id").cloned() else {
                continue;
            };
            for (key, foreign_value) in item {
                if !key.ends_with("Id") || key == "id" {
                    continue;
                }
                let reference_name = pluralize(&key[..key.len() - 2]);
                let Some(reference_collection) =
                    data.get(&reference_name).and_then(Value::as_array)
                else {
                    continue;
                };
                let exists = reference_collection
                    .iter()
                    .filter_map(Value::as_object)
                    .any(|reference| {
                        reference
                            .get("id")
                            .is_some_and(|id| ids_equal(id, foreign_value, mode))
                    });
                if !exists {
                    removable.push((collection_name.clone(), item_id.clone()));
                    break;
                }
            }
        }
    }

    removable
}
