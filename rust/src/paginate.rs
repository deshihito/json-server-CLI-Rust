struct PaginationResult {
    first: f64,
    prev: f64,
    next: f64,
    last: f64,
    pages: f64,
    items: f64,
    data: Vec<T>,
}

fn paginate(items: Vec<T>, page: f64, perPage: f64) -> PaginationResult {
    let mut totalItems = (items.len() as i64);
    let mut safePerPage = if Number.isFinite(perPage) && perPage > 0.0 { Math.floor(perPage) } else { 1 };
    let mut pages = Math.max(1, Math.ceil(totalItems / safePerPage));
    let mut safePage = if Number.isFinite(page) { Math.floor(page) } else { 1 };
    let mut currentPage = Math.max(1, Math.min(safePage, pages));
    let mut first: f64 = 1.0;
    let mut prev = if currentPage > 1 { currentPage - 1 } else { () };
    let mut next = if currentPage < pages { currentPage + 1 } else { () };
    let mut last = pages;
    let mut start = (currentPage - 1) * safePerPage;
    let mut end = start + safePerPage;
    let mut data = items.slice(start, end);
    PaginationResult { first: first, prev: prev, next: next, last: last, pages: pages, items: totalItems, data: data }
}

fn main() {}
