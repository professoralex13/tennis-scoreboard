//! Receives the scoreboard's picture from the tournament-system server, over
//! its `/scoreboard` WebSocket.
//!
//! Each binary message is one whole frame: `ROWS` × `COLUMNS` pixels, row by
//! row from the top left, 3 bytes (R, G, B) each. The server draws it, so
//! what the scoreboard shows is decided there.

use embassy_net::Stack;
use embassy_time::{Duration, Timer, with_timeout};
use esp_println::println;

use crate::{
    COLUMNS, ROWS,
    websocket::{self, Buffers, WebSocket},
};

// The server's `/scoreboard` WebSocket, from `.env`.
const HOST: &str = env!("SCOREBOARD_HOST");
const PATH: &str = env!("SCOREBOARD_PATH");
const PORT: u16 = match u16::from_str_radix(env!("SCOREBOARD_PORT"), 10) {
    Ok(port) => port,
    Err(_) => panic!("SCOREBOARD_PORT must be a port number"),
};

pub const FRAME_BYTES: usize = (ROWS * COLUMNS * 3) as usize;

/// The server pings every 20 s: this long without anything means the
/// connection is dead.
const READ_TIMEOUT: Duration = Duration::from_secs(60);
const RECONNECT_DELAY: Duration = Duration::from_secs(5);

/// Calls `on_frame` with each frame, forever. Whenever the connection ends,
/// calls it with an all-black frame, then reconnects after a short delay.
pub async fn run(stack: Stack<'_>, mut on_frame: impl AsyncFnMut(&[u8; FRAME_BYTES])) -> ! {
    // Room for a whole frame in flight, so the server needn't wait for us.
    let mut socket_rx = [0u8; FRAME_BYTES + 1024];
    let mut socket_tx = [0u8; 256];
    // Bytes read but not yet decoded: the handshake response, or a frame's
    // start. Messages decode straight into `frame`.
    let mut rx = [0u8; 1024];
    let mut frame = [0u8; FRAME_BYTES];

    loop {
        let error = receive_frames(
            stack,
            Buffers {
                socket_rx: &mut socket_rx,
                socket_tx: &mut socket_tx,
                rx: &mut rx,
            },
            &mut frame,
            &mut on_frame,
        )
        .await;
        println!("Scoreboard: {error:?}");

        // Without the server there's nothing true to show: turn the LEDs off
        // until the next connection sends a frame.
        frame.fill(0);
        on_frame(&frame).await;

        Timer::after(RECONNECT_DELAY).await;
    }
}

/// Runs one connection until it ends, and returns why.
async fn receive_frames(
    stack: Stack<'_>,
    buffers: Buffers<'_>,
    frame: &mut [u8; FRAME_BYTES],
    on_frame: &mut impl AsyncFnMut(&[u8; FRAME_BYTES]),
) -> websocket::Error {
    let mut ws = match WebSocket::connect(stack, buffers, HOST, PORT, PATH).await {
        Ok(ws) => ws,
        Err(e) => return e,
    };
    println!("Scoreboard: connected to ws://{HOST}:{PORT}{PATH}");

    loop {
        match with_timeout(READ_TIMEOUT, ws.receive(frame)).await {
            Err(_) => return websocket::Error::Timeout,
            Ok(Err(e)) => return e,
            Ok(Ok(FRAME_BYTES)) => on_frame(frame).await,
            Ok(Ok(len)) => println!("Scoreboard: ignored a {len}-byte message"),
        }
    }
}
