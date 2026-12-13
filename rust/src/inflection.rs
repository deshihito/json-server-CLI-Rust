fn irregular_singular(word: &str) -> Option<&'static str> {
    match word.to_ascii_lowercase().as_str() {
        "people" => Some("person"),
        "children" => Some("child"),
        "men" => Some("man"),
        "women" => Some("woman"),
        "mice" => Some("mouse"),
        "geese" => Some("goose"),
        "teeth" => Some("tooth"),
        "feet" => Some("foot"),
        _ => None,
    }
}

fn irregular_plural(word: &str) -> Option<&'static str> {
    match word.to_ascii_lowercase().as_str() {
        "person" => Some("people"),
        "child" => Some("children"),
        "man" => Some("men"),
        "woman" => Some("women"),
        "mouse" => Some("mice"),
        "goose" => Some("geese"),
        "tooth" => Some("teeth"),
        "foot" => Some("feet"),
        _ => None,
    }
}

/// Small local subset of the JavaScript `inflection` package. It intentionally
/// covers the regular English resource names commonly used with json-server
/// plus a few common irregular nouns, rather than embedding a large inflection
/// dictionary dependency.
pub fn singularize(word: &str) -> String {
    if let Some(singular) = irregular_singular(word) {
        return singular.to_string();
    }

    let lower = word.to_ascii_lowercase();
    if lower.ends_with("ies") && word.len() > 3 {
        return format!("{}y", &word[..word.len() - 3]);
    }
    if lower.ends_with("ches") || lower.ends_with("shes") {
        return word[..word.len() - 2].to_string();
    }
    if (lower.ends_with("ses") && !lower.ends_with("sses"))
        || lower.ends_with("xes")
        || lower.ends_with("zes")
    {
        return word[..word.len() - 2].to_string();
    }
    if lower.ends_with('s') && !lower.ends_with("ss") && !lower.ends_with("us") && word.len() > 1 {
        return word[..word.len() - 1].to_string();
    }
    word.to_string()
}

pub fn pluralize(word: &str) -> String {
    if let Some(plural) = irregular_plural(word) {
        return plural.to_string();
    }

    let lower = word.to_ascii_lowercase();
    if lower.ends_with('y')
        && !lower.ends_with("ay")
        && !lower.ends_with("ey")
        && !lower.ends_with("oy")
        && !lower.ends_with("uy")
    {
        return format!("{}ies", &word[..word.len() - 1]);
    }
    if lower.ends_with("ch")
        || lower.ends_with("sh")
        || lower.ends_with('s')
        || lower.ends_with('x')
        || lower.ends_with('z')
    {
        return format!("{}es", word);
    }
    format!("{}s", word)
}
