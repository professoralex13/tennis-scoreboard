//! GraphQL operations from `graphql/`, typed against the tournament-system
//! schema, which `build.rs` exports to `target/schema.graphql`.
//!
//! Each `#[derive(GraphQLQuery)]` struct gets a module of the same name in
//! snake case, with its `Variables` and `ResponseData`.

// The generated modules `use super::*` for these.
#[allow(unused_imports)]
use alloc::{boxed::Box, string::String, vec::Vec};

use graphql_client::GraphQLQuery;

#[derive(GraphQLQuery)]
#[graphql(
    schema_path = "target/schema.graphql",
    query_path = "graphql/scoreboard_state.graphql",
    response_derives = "Debug, Clone"
)]
pub struct ScoreboardState;
