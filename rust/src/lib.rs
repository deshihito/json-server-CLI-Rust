#[path = "adapters/normalized-adapter.rs"]
pub mod adapters_normalized_adapter;
#[path = "adapters/observer.rs"]
pub mod adapters_observer;
#[path = "app.rs"]
pub mod app;
#[path = "inflection.rs"]
pub mod inflection;
#[path = "matches-where.rs"]
pub mod matches_where;
#[path = "paginate.rs"]
pub mod paginate;
#[path = "parse-where.rs"]
pub mod parse_where;
#[path = "query.rs"]
pub mod query;
#[path = "random-id.rs"]
pub mod random_id;
#[path = "service.rs"]
pub mod service;
#[path = "store.rs"]
pub mod store;
#[path = "where-operators.rs"]
pub mod where_operators;

#[cfg(test)]
#[path = "adapters/normalized-adapter.test.rs"]
mod adapters_normalized_adapter_test;
#[cfg(test)]
#[path = "app.test.rs"]
mod app_test;
#[cfg(test)]
#[path = "matches-where.test.rs"]
mod matches_where_test;
#[cfg(test)]
#[path = "paginate.test.rs"]
mod paginate_test;
#[cfg(test)]
#[path = "parse-where.test.rs"]
mod parse_where_test;
#[cfg(test)]
#[path = "roundtrip.test.rs"]
mod roundtrip_test;
#[cfg(test)]
#[path = "service.test.rs"]
mod service_test;
