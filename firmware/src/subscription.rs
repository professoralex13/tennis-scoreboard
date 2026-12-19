//! GraphQL subscription over Server-Sent Events (GraphQL over SSE,
//! "distinct connections" mode), using reqwless as the HTTP client.
//!
//! The subscription is a single long-lived `POST` whose response is a
//! `text/event-stream`. Each `next` event carries one GraphQL result as JSON.

use embassy_net::{
    Stack,
    dns::DnsSocket,
    tcp::client::{TcpClient, TcpClientState},
};
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, signal::Signal};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_io_async::Read;
use esp_println::println;
use heapless::{String, Vec};
use reqwless::{
    client::HttpClient,
    headers::ContentType,
    request::{Method, RequestBuilder},
};
use serde::Deserialize;

/// e.g. `http://192.168.1.10:3000/graphql`. Plain HTTP only (reqwless is built
/// without TLS support).
const GRAPHQL_URL: &str = env!("GRAPHQL_URL");

/// The subscription request. Must be valid JSON, so escape any quotes in the
/// query.
const SUBSCRIPTION_BODY: &str = r#"{"query":"subscription { debugScore { sets games points } }"}"#;

const HEADERS: &[(&str, &str)] = &[("Accept", "text/event-stream")];

/// If nothing (not even a keep-alive comment) arrives for this long, assume
/// the connection is dead and reconnect.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RECONNECT_DELAY: Duration = Duration::from_secs(5);

/// Largest single SSE line / event payload we can hold.
const MAX_EVENT_SIZE: usize = 512;

/// Latest score received from the server.
pub static SCORE: Signal<CriticalSectionRawMutex, Score> = Signal::new();

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct Score {
    pub sets: u8,
    pub games: u8,
    pub points: u8,
}

/// `{"data": {"debugScore": {...}}}`. Unknown fields (e.g. `errors`) are
/// ignored.
#[derive(Deserialize)]
struct ExecutionResult {
    data: Option<SubscriptionData>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SubscriptionData {
    debug_score: Score,
}

#[derive(Debug)]
#[allow(dead_code)] // fields are only read through `Debug` when logging
enum Error {
    Http(reqwless::Error),
    Status(u16),
    Timeout,
    Closed,
    EventTooLarge,
    Complete,
}

impl From<reqwless::Error> for Error {
    fn from(e: reqwless::Error) -> Self {
        Error::Http(e)
    }
}

#[embassy_executor::task]
pub async fn subscription_task(stack: Stack<'static>) {
    let state = TcpClientState::<1, 1024, 1024>::new();
    let tcp = TcpClient::new(stack, &state);
    let dns = DnsSocket::new(stack);

    loop {
        match subscribe(&tcp, &dns).await {
            Ok(()) => {}
            Err(e) => println!("Subscription ended: {e:?}"),
        }
        Timer::after(RECONNECT_DELAY).await;
    }
}

async fn subscribe(tcp: &TcpClient<'_, 1, 1024, 1024>, dns: &DnsSocket<'_>) -> Result<(), Error> {
    let mut client = HttpClient::new(tcp, dns);
    let mut header_buf = [0u8; 1024];

    let mut request = client
        .request(Method::POST, GRAPHQL_URL)
        .await?
        .headers(HEADERS)
        .content_type(ContentType::ApplicationJson)
        .body(SUBSCRIPTION_BODY.as_bytes());

    let response = request.send(&mut header_buf).await?;
    let status = response.status.0;
    if !(200..300).contains(&status) {
        return Err(Error::Status(status));
    }
    println!("Subscribed to {GRAPHQL_URL}");

    // Read the body as it arrives instead of waiting for it to end.
    let mut reader = response.body().reader();
    let mut parser = SseParser::new();
    let mut chunk = [0u8; 256];

    loop {
        let n = with_timeout(READ_TIMEOUT, reader.read(&mut chunk))
            .await
            .map_err(|_| Error::Timeout)??;
        if n == 0 {
            return Err(Error::Closed);
        }

        for &byte in &chunk[..n] {
            if parser.push(byte)? {
                handle_event(parser.event(), parser.data())?;
                parser.clear_event();
            }
        }
    }
}

fn handle_event(event: &str, data: &[u8]) -> Result<(), Error> {
    match event {
        // Some servers omit `event:` and only send `data:` lines.
        "next" | "" => match serde_json_core::from_slice::<ExecutionResult>(data) {
            Ok((ExecutionResult { data: Some(data) }, _)) => SCORE.signal(data.debug_score),
            Ok((ExecutionResult { data: None }, _)) => println!("Result without data"),
            Err(e) => println!("Could not parse event: {e:?}"),
        },
        "complete" => return Err(Error::Complete),
        _ => {}
    }
    Ok(())
}

/// Minimal incremental `text/event-stream` parser. Feed it one byte at a time;
/// `push` returns `true` when a complete event is ready.
struct SseParser {
    line: Vec<u8, MAX_EVENT_SIZE>,
    event: String<32>,
    data: Vec<u8, MAX_EVENT_SIZE>,
    has_data: bool,
}

impl SseParser {
    fn new() -> Self {
        Self {
            line: Vec::new(),
            event: String::new(),
            data: Vec::new(),
            has_data: false,
        }
    }

    fn event(&self) -> &str {
        &self.event
    }

    fn data(&self) -> &[u8] {
        &self.data
    }

    fn clear_event(&mut self) {
        self.event.clear();
        self.data.clear();
        self.has_data = false;
    }

    fn push(&mut self, byte: u8) -> Result<bool, Error> {
        match byte {
            b'\r' => Ok(false),
            b'\n' if self.line.is_empty() => Ok(self.has_data || !self.event.is_empty()),
            b'\n' => {
                self.process_line()?;
                self.line.clear();
                Ok(false)
            }
            _ => {
                self.line.push(byte).map_err(|_| Error::EventTooLarge)?;
                Ok(false)
            }
        }
    }

    fn process_line(&mut self) -> Result<(), Error> {
        let line = self.line.as_slice();
        let (field, value) = match line.iter().position(|&b| b == b':') {
            // Lines starting with ':' are comments (often used as keep-alives).
            Some(0) => return Ok(()),
            Some(i) => {
                let value = &line[i + 1..];
                (&line[..i], value.strip_prefix(b" ").unwrap_or(value))
            }
            None => (line, &[][..]),
        };

        match field {
            b"event" => {
                self.event.clear();
                let value = core::str::from_utf8(value).unwrap_or("");
                self.event
                    .push_str(value)
                    .map_err(|_| Error::EventTooLarge)?;
            }
            b"data" => {
                if self.has_data {
                    self.data.push(b'\n').map_err(|_| Error::EventTooLarge)?;
                }
                self.data
                    .extend_from_slice(value)
                    .map_err(|_| Error::EventTooLarge)?;
                self.has_data = true;
            }
            _ => {}
        }
        Ok(())
    }
}
