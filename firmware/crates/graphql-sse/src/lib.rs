//! GraphQL subscriptions over Server-Sent Events (GraphQL over SSE,
//! "distinct connections" mode), using reqwless as the HTTP client.
//!
//! A subscription is a single long-lived `POST` whose response is a
//! `text/event-stream`. Each `next` event carries one GraphQL result as JSON.
//!
//! ```ignore
//! graphql_sse::run::<MyQuery>(
//!     stack,
//!     "http://192.168.1.10:3000/graphql",
//!     my_query::Variables { .. },
//!     |data| { /* each result */ },
//!     |error| println!("{error:?}"),
//! )
//! .await
//! ```

#![no_std]

use embassy_net::{
    Stack,
    dns::DnsSocket,
    tcp::client::{TcpClient, TcpClientState},
};
use embassy_time::{Duration, Timer, with_timeout};
use embedded_io_async::Read;
use graphql_client::{GraphQLQuery, Response};
use heapless::{String, Vec};
use reqwless::{
    client::HttpClient,
    headers::ContentType,
    request::{Method, RequestBuilder},
};

const HEADERS: &[(&str, &str)] = &[("Accept", "text/event-stream")];

/// If nothing (not even a keep-alive comment) arrives for this long, assume
/// the connection is dead and reconnect.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RECONNECT_DELAY: Duration = Duration::from_secs(5);

/// Largest single SSE line / event payload we can hold.
pub const MAX_EVENT_SIZE: usize = 512;

/// Largest request body (the query and its variables as JSON) we can send.
pub const MAX_REQUEST_SIZE: usize = 512;

type Tcp<'d> = TcpClient<'d, 1, 1024, 1024>;

#[derive(Debug)]
pub enum Error {
    /// The request did not fit in [`MAX_REQUEST_SIZE`]. Retrying won't help.
    RequestTooLarge,
    Http(reqwless::Error),
    /// The server answered with a non-2xx status.
    Status(u16),
    /// Nothing arrived for a while.
    Timeout,
    /// The server closed the connection.
    Closed,
    /// The server ended the subscription with a `complete` event.
    Complete,
    /// An SSE line or event did not fit in [`MAX_EVENT_SIZE`].
    EventTooLarge,
    /// A result could not be parsed. The subscription carries on.
    Parse(serde_json_core::de::Error),
    /// A result had no `data`, e.g. because it had `errors`. The subscription
    /// carries on.
    NoData,
}

impl From<reqwless::Error> for Error {
    fn from(e: reqwless::Error) -> Self {
        Error::Http(e)
    }
}

/// Subscribes to `Q` at `url` and calls `on_data` with each result, forever.
/// Reconnects after a short delay whenever the connection ends, and reports
/// every error to `on_error`.
pub async fn run<Q: GraphQLQuery>(
    stack: Stack<'_>,
    url: &str,
    variables: Q::Variables,
    mut on_data: impl FnMut(Q::ResponseData),
    mut on_error: impl FnMut(Error),
) -> ! {
    let mut body = [0u8; MAX_REQUEST_SIZE];
    let body = match serde_json_core::to_slice(&Q::build_query(variables), &mut body) {
        Ok(len) => &body[..len],
        Err(_) => {
            on_error(Error::RequestTooLarge);
            loop {
                Timer::after(Duration::from_secs(3600)).await;
            }
        }
    };

    let state = TcpClientState::<1, 1024, 1024>::new();
    let tcp = TcpClient::new(stack, &state);
    let dns = DnsSocket::new(stack);

    loop {
        let error = subscribe::<Q>(&tcp, &dns, url, body, &mut on_data, &mut on_error).await;
        on_error(error);
        Timer::after(RECONNECT_DELAY).await;
    }
}

/// Runs one subscription until it ends, and returns why.
async fn subscribe<Q: GraphQLQuery>(
    tcp: &Tcp<'_>,
    dns: &DnsSocket<'_>,
    url: &str,
    body: &[u8],
    on_data: &mut impl FnMut(Q::ResponseData),
    on_error: &mut impl FnMut(Error),
) -> Error {
    let mut client = HttpClient::new(tcp, dns);
    let mut header_buf = [0u8; 1024];

    let mut request = match client.request(Method::POST, url).await {
        Ok(request) => request
            .headers(HEADERS)
            .content_type(ContentType::ApplicationJson)
            .body(body),
        Err(e) => return e.into(),
    };

    let response = match request.send(&mut header_buf).await {
        Ok(response) => response,
        Err(e) => return e.into(),
    };
    let status = response.status.0;
    if !(200..300).contains(&status) {
        return Error::Status(status);
    }

    // Read the body as it arrives instead of waiting for it to end.
    let mut reader = response.body().reader();
    let mut parser = SseParser::new();
    let mut chunk = [0u8; 256];

    loop {
        let n = match with_timeout(READ_TIMEOUT, reader.read(&mut chunk)).await {
            Err(_) => return Error::Timeout,
            Ok(Err(e)) => return e.into(),
            Ok(Ok(0)) => return Error::Closed,
            Ok(Ok(n)) => n,
        };

        for &byte in &chunk[..n] {
            match parser.push(byte) {
                Ok(false) => {}
                Ok(true) => {
                    match parser.event() {
                        // Some servers omit `event:` and only send `data:` lines.
                        "next" | "" => {
                            match serde_json_core::from_slice::<Response<Q::ResponseData>>(
                                parser.data(),
                            ) {
                                Ok((Response { data: Some(data) }, _)) => on_data(data),
                                Ok((Response { data: None }, _)) => on_error(Error::NoData),
                                Err(e) => on_error(Error::Parse(e)),
                            }
                        }
                        "complete" => return Error::Complete,
                        _ => {}
                    }
                    parser.clear_event();
                }
                Err(e) => return e,
            }
        }
    }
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
