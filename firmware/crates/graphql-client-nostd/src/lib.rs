//! A `no_std` stand-in for the [`graphql_client`] runtime crate, which needs
//! std. It provides what `#[derive(GraphQLQuery)]` generates code against, so
//! queries are typed and checked against a schema at compile time.
//!
//! Depend on it under the name `graphql_client`, because that is the path the
//! derive's code uses:
//!
//! ```toml
//! graphql_client = { package = "graphql-client-nostd", path = "..." }
//! ```
//!
//! Two things the generated code expects must be set up in the crate that
//! uses the derive:
//!
//! - `extern crate core as std;` at the crate root, because the generated
//!   modules `use std::result::Result`.
//! - `String`, `Vec` and `Box` from `alloc` in the module with the derive, if
//!   the queries select strings or lists, because the generated modules `use
//!   super::*`.
//!
//! [`graphql_client`]: https://docs.rs/graphql_client

#![no_std]

pub use graphql_query_derive::GraphQLQuery;

/// Used by the derive's `#[serde(crate = ...)]`.
#[doc(hidden)]
pub mod _private {
    pub use ::serde;
}

/// Implemented by `#[derive(GraphQLQuery)]` for each operation.
pub trait GraphQLQuery {
    type Variables: serde::Serialize;
    type ResponseData: for<'de> serde::Deserialize<'de>;

    fn build_query(variables: Self::Variables) -> QueryBody<Self::Variables>;
}

/// The JSON body of a GraphQL request.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QueryBody<V> {
    pub variables: V,
    pub query: &'static str,
    pub operation_name: &'static str,
}

/// A GraphQL result: `{"data": ...}`. Unknown fields (e.g. `errors`) are
/// ignored.
#[derive(serde::Deserialize)]
pub struct Response<T> {
    pub data: Option<T>,
}
