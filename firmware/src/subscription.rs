//! Keeps the score of one match up to date through a GraphQL subscription.

use crate::graphql::{ScoreboardState, scoreboard_state};
use embassy_net::Stack;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use esp_println::println;

const GRAPHQL_URL: &str = env!("GRAPHQL_URL");

/// Scores of the match on the scoreboard; `None` when no match is set.
pub type Score = Option<scoreboard_state::ScoreboardStateScoreboardStateMatch>;

/// Latest score received from the server.
pub static SCORE: Signal<CriticalSectionRawMutex, Score> = Signal::new();

#[embassy_executor::task]
pub async fn subscription_task(stack: Stack<'static>) {
    graphql_sse::run::<ScoreboardState>(
        stack,
        GRAPHQL_URL,
        scoreboard_state::Variables,
        |data| SCORE.signal(data.scoreboard_state.match_),
        |error| println!("Subscription: {error:?}"),
    )
    .await
}
