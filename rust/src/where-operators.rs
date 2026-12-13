pub const WHERE_OPERATORS: [&str; 10] = [
    "lt",
    "lte",
    "gt",
    "gte",
    "eq",
    "ne",
    "in",
    "contains",
    "startsWith",
    "endsWith",
];

pub fn is_where_operator(value: &str) -> bool {
    WHERE_OPERATORS.contains(&value)
}
