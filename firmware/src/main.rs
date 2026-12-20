#![no_std]
#![no_main]

use embassy_executor::Spawner;
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    dma::{DmaRxBuf, DmaTxBuf},
    dma_buffers,
    spi::master::{Config, Spi},
    time::Rate,
    timer::timg::TimerGroup,
};
use smart_leds::{RGB8, SmartLedsWriteAsync, gamma};
use ws2812_async::{Rgb, Ws2812};

esp_bootloader_esp_idf::esp_app_desc!();

pub mod net;
pub mod scoreboard;
pub mod websocket;

const COLUMNS: u32 = 35;
const ROWS: u32 = 25;
const LEDS: usize = (ROWS * COLUMNS) as usize;

/// The LEDs, in strip order, for a frame of rows from the top left. The strip
/// snakes: even rows run left to right, odd rows right to left.
fn strip_order(frame: &[u8; scoreboard::FRAME_BYTES]) -> impl Iterator<Item = RGB8> + '_ {
    let columns = COLUMNS as usize;
    (0..LEDS).map(move |led| {
        let (row, column) = (led / columns, led % columns);
        let column = if row % 2 == 0 {
            column
        } else {
            columns - 1 - column
        };
        let i = (row * columns + column) * 3;
        RGB8::new(frame[i], frame[i + 1], frame[i + 2])
    })
}

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::_240MHz);
    let peripherals = esp_hal::init(config);

    // The Wi-Fi driver needs a heap.
    esp_alloc::heap_allocator!(size: 72 * 1024);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    esp_rtos::start(timg0.timer0);

    // The whole frame (12 SPI bytes per LED) fits in one DMA transfer, so the
    // LED data goes out without gaps while the CPU does other work.
    let (rx_buffer, rx_descriptors, tx_buffer, tx_descriptors) = dma_buffers!(32, LEDS * 12);
    let dma_rx_buf = DmaRxBuf::new(rx_descriptors, rx_buffer).unwrap();
    let dma_tx_buf = DmaTxBuf::new(tx_descriptors, tx_buffer).unwrap();

    let spi = Spi::new(
        peripherals.SPI2,
        Config::default().with_frequency(Rate::from_mhz(2)),
    )
    .unwrap()
    .with_mosi(peripherals.GPIO4)
    .with_dma(peripherals.DMA_SPI2)
    .with_buffers(dma_rx_buf, dma_tx_buf)
    .into_async();

    // Off until the server sends the first frame.
    let mut leds = Ws2812::<_, Rgb, LEDS>::new(spi);
    leds.write([RGB8::default(); LEDS]).await.unwrap();

    let stack = net::init(spawner, peripherals.WIFI).await;

    // The server draws the picture: show each frame as it comes.
    scoreboard::run(stack, async |frame| {
        let pixels = gamma(strip_order(frame));

        leds.write(pixels).await.unwrap();
    })
    .await
}
