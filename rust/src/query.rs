use std::borrow::Cow;

pub type QueryParams = Vec<(String, String)>;

fn decode_hex(bytes: &[u8], index: usize) -> Option<u8> {
    if index + 1 >= bytes.len() {
        return None;
    }
    let hi = (bytes[index] as char).to_digit(16)?;
    let lo = (bytes[index + 1] as char).to_digit(16)?;
    Some((hi * 16 + lo) as u8)
}

pub fn percent_decode(input: &str, plus_as_space: bool) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' => {
                if let Some(byte) = decode_hex(bytes, i + 1) {
                    out.push(byte);
                    i += 3;
                } else {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
            b'+' if plus_as_space => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub fn percent_encode(input: &str) -> String {
    let mut out = String::new();
    for byte in input.as_bytes() {
        match *byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

pub fn parse_query(query: &str) -> QueryParams {
    let query = query.strip_prefix('?').unwrap_or(query);
    if query.is_empty() {
        return Vec::new();
    }

    query
        .split('&')
        .map(|part| {
            let (key, value) = part.split_once('=').unwrap_or((part, ""));
            (percent_decode(key, true), percent_decode(value, true))
        })
        .collect()
}

pub fn encode_query(params: &[(String, String)]) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

pub fn values<'a>(query: &'a QueryParams, key: &str) -> Vec<&'a str> {
    query
        .iter()
        .filter(|(candidate, _)| candidate == key)
        .map(|(_, value)| value.as_str())
        .collect()
}

pub fn first<'a>(query: &'a QueryParams, key: &str) -> Option<&'a str> {
    values(query, key).into_iter().next()
}

pub fn has(query: &QueryParams, key: &str) -> bool {
    query.iter().any(|(candidate, _)| candidate == key)
}

pub fn split_url(url: &str) -> (Cow<'_, str>, QueryParams, String) {
    let (path, raw_query) = url.split_once('?').unwrap_or((url, ""));
    (
        percent_decode(path, false).into(),
        parse_query(raw_query),
        raw_query.to_string(),
    )
}

pub fn js_parse_int(value: &str) -> Option<i64> {
    let trimmed = value.trim_start();
    let mut len = 0;
    let mut negative = false;
    let mut chars = trimmed.chars().peekable();

    if let Some(sign) = chars.peek().copied() {
        if sign == '-' || sign == '+' {
            negative = sign == '-';
            chars.next();
        }
    }

    for ch in chars {
        if ch.is_ascii_digit() {
            len += 1;
        } else {
            break;
        }
    }

    if len == 0 {
        return None;
    }

    let digits: String = trimmed
        .trim_start_matches(['+', '-'])
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    let mut parsed = digits.parse::<i64>().ok()?;
    if negative {
        parsed = -parsed;
    }
    Some(parsed)
}

pub fn js_number_to_string(value: f64) -> String {
    if value.fract() == 0.0 && value.is_finite() && value.abs() <= 9_007_199_254_740_991.0 {
        format!("{}", value as i64)
    } else {
        let mut rendered = format!("{}", value);
        if rendered.contains('.') {
            while rendered.ends_with('0') {
                rendered.pop();
            }
            if rendered.ends_with('.') {
                rendered.pop();
            }
        }
        rendered
    }
}

pub fn js_value_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".to_string(),
        serde_json::Value::Bool(value) => value.to_string(),
        serde_json::Value::Number(value) => {
            if let Some(integer) = value.as_i64() {
                integer.to_string()
            } else if let Some(unsigned) = value.as_u64() {
                unsigned.to_string()
            } else {
                js_number_to_string(value.as_f64().unwrap_or(f64::NAN))
            }
        }
        serde_json::Value::String(value) => value.clone(),
        serde_json::Value::Array(values) => values
            .iter()
            .map(js_value_to_string)
            .collect::<Vec<_>>()
            .join(","),
        serde_json::Value::Object(_) => "[object Object]".to_string(),
    }
}
