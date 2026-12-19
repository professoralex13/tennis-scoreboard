//! Keeps the score of one match up to date through a GraphQL subscription.

use embassy_net::Stack;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use esp_println::println;

use crate::graphql::{MatchUpdated, match_updated};

const GRAPHQL_URL: &str = env!("GRAPHQL_URL");

pub type Score = match_updated::MatchUpdatedMatchUpdated;

/// Latest score received from the server.
pub static SCORE: Signal<CriticalSectionRawMutex, Score> = Signal::new();

#[embassy_executor::task]
pub async fn subscription_task(stack: Stack<'static>) {
    // println!("Subscribing to match {MATCH_ID} at {GRAPHQL_URL}");

    graphql_sse::run::<MatchUpdated>(
        stack,
        GRAPHQL_URL,
        match_updated::Variables { id: 1 },
        |data| SCORE.signal(data.match_updated),
        |error| println!("Subscription: {error:?}"),
    )
    .await
}
