//! GraphQL operations from `graphql/`, typed against the tournament-system
//! schema. `build.rs` also validates their arguments and variables.
//!
//! Each `#[derive(GraphQLQuery)]` struct gets a module of the same name in
//! snake case, with its `Variables` and `ResponseData`.

// The generated modules `use super::*` for these.
#[allow(unused_imports)]
use alloc::{boxed::Box, string::String, vec::Vec};

use graphql_client::GraphQLQuery;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "graphql/schema.graphql",
    query_path = "graphql/match_updated.graphql",
    response_derives = "Debug, Clone"
)]
pub struct MatchUpdated;
