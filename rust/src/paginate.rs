use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaginationResult<T> {
    pub first: i64,
    pub prev: Option<i64>,
    pub next: Option<i64>,
    pub last: i64,
    pub pages: i64,
    pub items: i64,
    pub data: Vec<T>,
}

pub fn paginate<T: Clone>(items: &[T], page: i64, per_page: i64) -> PaginationResult<T> {
    let total_items = items.len() as i64;
    let safe_per_page = if per_page > 0 { per_page } else { 1 };
    let pages = std::cmp::max(1, (total_items + safe_per_page - 1) / safe_per_page);
    let current_page = std::cmp::max(1, std::cmp::min(page, pages));

    let first = 1;
    let prev = if current_page > 1 {
        Some(current_page - 1)
    } else {
        None
    };
    let next = if current_page < pages {
        Some(current_page + 1)
    } else {
        None
    };
    let last = pages;

    let start = ((current_page - 1) * safe_per_page) as usize;
    let end = std::cmp::min(items.len(), start + safe_per_page as usize);
    let data = items[start..end].to_vec();

    PaginationResult {
        first,
        prev,
        next,
        last,
        pages,
        items: total_items,
        data,
    }
}
