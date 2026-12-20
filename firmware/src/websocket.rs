//! A WebSocket client on an embassy-net TCP socket, for receiving a server's
//! binary messages. Plain `ws://` only, no TLS.
//!
//! The protocol (handshake and its accept-key check, frames, masking,
//! fragments) is embedded-websocket's [`WebSocketClient`]; this module only
//! moves bytes between it and the socket. That crate's own async `Framer`
//! isn't used: it mishandles messages that arrive over several TCP reads,
//! which a scoreboard frame always does.

use embassy_net::{
    Stack,
    dns::DnsQueryType,
    tcp::{self, ConnectError, TcpSocket},
};
use embedded_io_async::Write;
use embedded_websocket::{
    WebSocketClient, WebSocketOptions, WebSocketReceiveMessageType, WebSocketSendMessageType,
};
use esp_hal::rng::Rng;

#[derive(Debug)]
pub enum Error {
    Dns(embassy_net::dns::Error),
    /// The host name resolved to no addresses.
    NoAddress,
    Connect(ConnectError),
    Tcp(tcp::Error),
    /// A handshake or protocol error, including a refused upgrade.
    WebSocket(embedded_websocket::Error),
    /// The server closed the connection.
    Closed,
    /// Nothing arrived for a while (the caller's own timeout).
    Timeout,
    /// A message or the handshake response didn't fit in its buffer.
    TooLarge,
}

impl From<tcp::Error> for Error {
    fn from(e: tcp::Error) -> Self {
        Error::Tcp(e)
    }
}

impl From<embedded_websocket::Error> for Error {
    fn from(e: embedded_websocket::Error) -> Self {
        Error::WebSocket(e)
    }
}

/// Memory for one connection.
pub struct Buffers<'a> {
    pub socket_rx: &'a mut [u8],
    pub socket_tx: &'a mut [u8],
    pub rx: &'a mut [u8],
}

pub struct WebSocket<'a> {
    socket: TcpSocket<'a>,
    client: WebSocketClient<Rng>,
    /// Bytes read from the socket; those in `start..end` aren't decoded yet.
    rx: &'a mut [u8],
    start: usize,
    end: usize,
}

impl<'a> WebSocket<'a> {
    /// Opens a WebSocket to `ws://host:port/path`. The TCP socket uses
    /// `socket_rx` and `socket_tx`. `rx` holds bytes read but not yet
    /// decoded: it must fit the server's handshake response.
    pub async fn connect(
        stack: Stack<'a>,
        buffers: Buffers<'a>,
        host: &str,
        port: u16,
        path: &str,
    ) -> Result<Self, Error> {
        // Takes an IP address as is, without asking a DNS server.
        let address = *stack
            .dns_query(host, DnsQueryType::A)
            .await
            .map_err(Error::Dns)?
            .first()
            .ok_or(Error::NoAddress)?;

        let mut socket = TcpSocket::new(stack, buffers.socket_rx, buffers.socket_tx);
        socket
            .connect((address, port))
            .await
            .map_err(Error::Connect)?;

        let mut ws = Self {
            socket,
            client: WebSocketClient::new_client(Rng::new()),
            rx: buffers.rx,
            start: 0,
            end: 0,
        };
        ws.handshake(host, path).await?;

        Ok(ws)
    }

    async fn handshake(&mut self, host: &str, path: &str) -> Result<(), Error> {
        let options = WebSocketOptions {
            path,
            host,
            // Only browsers send a meaningful one; the server ignores it.
            origin: "",
            sub_protocols: None,
            additional_headers: None,
        };

        let mut request = [0u8; 256];
        let (len, key) = self.client.client_connect(&options, &mut request)?;
        self.socket.write_all(&request[..len]).await?;
        self.socket.flush().await?;

        // Read until the response headers are complete. Anything after them
        // is the start of the first frame, and stays in `rx`.
        loop {
            self.fill().await?;

            match self.client.client_accept(&key, &self.rx[..self.end]) {
                Ok((len, _)) => {
                    self.start = len;
                    return Ok(());
                }
                Err(embedded_websocket::Error::HttpHeaderIncomplete) => {}
                Err(e) => return Err(e.into()),
            }
        }
    }

    /// Waits for the next binary message, puts it at the start of `buf`, and
    /// returns its length. Answers pings and skips text messages meanwhile.
    pub async fn receive(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        // How much of the message being read is in `buf` so far.
        let mut len = 0;

        loop {
            if self.start == self.end {
                self.fill().await?;
            }

            // A message longer than `buf` would decode nothing more.
            if len == buf.len() && len > 0 {
                return Err(Error::TooLarge);
            }

            let result = match self
                .client
                .read(&self.rx[self.start..self.end], &mut buf[len..])
            {
                Ok(result) => result,
                // The next frame's header isn't all here yet.
                Err(embedded_websocket::Error::ReadFrameIncomplete) => {
                    self.fill().await?;
                    continue;
                }
                Err(e) => return Err(e.into()),
            };

            self.start += result.len_from;
            let payload = len..len + result.len_to;

            match result.message_type {
                WebSocketReceiveMessageType::Binary => {
                    len += result.len_to;
                    if result.end_of_message {
                        return Ok(len);
                    }
                }
                WebSocketReceiveMessageType::Text => {
                    len += result.len_to;
                    if result.end_of_message {
                        len = 0;
                    }
                }
                WebSocketReceiveMessageType::Ping => {
                    self.reply(WebSocketSendMessageType::Pong, &buf[payload])
                        .await?;
                }
                WebSocketReceiveMessageType::Pong => {}
                WebSocketReceiveMessageType::CloseMustReply => {
                    let _ = self
                        .reply(WebSocketSendMessageType::CloseReply, &buf[payload])
                        .await;
                    return Err(Error::Closed);
                }
                WebSocketReceiveMessageType::CloseCompleted => return Err(Error::Closed),
            }
        }
    }

    /// Reads more bytes from the socket, after the undecoded ones.
    async fn fill(&mut self) -> Result<(), Error> {
        // Move the undecoded bytes to the front, to make room after them.
        self.rx.copy_within(self.start..self.end, 0);
        self.end -= self.start;
        self.start = 0;

        if self.end == self.rx.len() {
            return Err(Error::TooLarge);
        }

        match self.socket.read(&mut self.rx[self.end..]).await? {
            0 => Err(Error::Closed),
            n => {
                self.end += n;
                Ok(())
            }
        }
    }

    /// Sends a control frame: a pong or a close reply.
    async fn reply(
        &mut self,
        message_type: WebSocketSendMessageType,
        payload: &[u8],
    ) -> Result<(), Error> {
        // Control frames carry at most 125 bytes, plus a 14-byte header.
        let mut frame = [0u8; 139];
        let len = self.client.write(message_type, true, payload, &mut frame)?;
        self.socket.write_all(&frame[..len]).await?;
        self.socket.flush().await?;
        Ok(())
    }
}
