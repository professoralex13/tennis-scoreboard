#![no_std]
#![no_main]

use embassy_executor::Spawner;
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    spi::master::{Config, Spi},
    time::{Duration, Instant, Rate},
};
use smart_leds::{
    RGB, SmartLedsWrite,
    hsv::{Hsv, hsv2rgb},
};
use ws2812_spi::Ws2812;

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::_240MHz);
    let peripherals = esp_hal::init(config);

    let spi = Spi::new(
        peripherals.SPI2,
        Config::default().with_frequency(Rate::from_mhz(2)),
    )
    .unwrap()
    .with_mosi(peripherals.GPIO4);

    let mut led_driver = Ws2812::new(spi);

    loop {
        let delay_start = Instant::now();

        led_driver
            .write(
                [RGB {
                    r: 40,
                    g: 40,
                    b: 40,
                }; 875],
            )
            .unwrap();

        while delay_start.elapsed() < Duration::from_millis(1) {}
    }
}
