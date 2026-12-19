#![no_std]
#![no_main]

extern crate alloc;
// Code from `#[derive(GraphQLQuery)]` imports `std::result::Result`.
extern crate core as std;

use embassy_executor::Spawner;
use embassy_time::{Delay, Timer};
use embedded_graphics::{
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, RgbColor, Size},
};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    dma::{DmaRxBuf, DmaTxBuf},
    dma_buffers,
    spi::master::{Config, Spi},
    time::Rate,
    timer::timg::TimerGroup,
};
use esp_println::println;
use ws2812_async::{Rgb, Ws2812};

use crate::{
    display::{SideScore, write_score},
    matrix::{Layout, LedMatrix},
    subscription::{SCORE, subscription_task},
};

esp_bootloader_esp_idf::esp_app_desc!();

pub mod display;
pub mod graphql;
pub mod matrix;
pub mod net;
pub mod subscription;

const COLUMNS: u32 = 35;
const ROWS: u32 = 25;
const LEDS: usize = (ROWS * COLUMNS) as usize;

struct SnakingMatrix<const ROWS: u32, const COLS: u32>;

impl<const ROWS: u32, const COLS: u32> Layout for SnakingMatrix<ROWS, COLS> {
    fn map(&self, p: Point) -> Option<usize> {
        if p.x < 0 || p.y >= COLUMNS as i32 || p.y < 0 || p.y >= ROWS as i32 {
            return None;
        }

        Some(if p.y % 2 == 0 {
            p.y * COLUMNS as i32 + p.x
        } else {
            (p.y + 1) * COLUMNS as i32 - p.x - 1
        } as usize)
    }

    fn size(&self) -> Size {
        Size {
            width: COLS,
            height: ROWS,
        }
    }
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

    let mut matrix = LedMatrix::<_, _, LEDS>::new(
        Ws2812::<_, Rgb, LEDS>::new(spi),
        SnakingMatrix::<ROWS, COLUMNS>,
    );

    matrix.set_brightness(50);
    matrix.clear(Rgb888::BLACK).unwrap();
    write_score(&mut matrix, SideScore::default(), SideScore::default()).unwrap();
    matrix.flush_with_gamma().await.unwrap();

    let stack = net::init(spawner, peripherals.WIFI).await;
    spawner.must_spawn(subscription_task(stack));

    loop {
        let score = SCORE.wait().await;

        matrix.clear(Rgb888::BLACK).unwrap();

        // The server only counts points so far; sets and games come later.
        let side = |points: i64| SideScore {
            points: points.clamp(0, 99) as u8,
            ..SideScore::default()
        };

        write_score(
            &mut matrix,
            side(score.as_ref().map_or(0, |s| s.player1_score)),
            side(score.as_ref().map_or(0, |s| s.player2_score)),
        )
        .unwrap();

        matrix.flush_with_gamma().await.unwrap();
    }
}
