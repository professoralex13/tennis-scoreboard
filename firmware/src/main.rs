#![no_std]
#![no_main]

use esp_backtrace as _; // Provides the panic handler // Sometimes required for linking depending on your setup

use embassy_executor::Spawner;
use esp_hal::time::Duration;
use esp_hal::time::Instant;
use esp_println::println;

esp_bootloader_esp_idf::esp_app_desc!();

#[esp_rtos::main]
async fn main(spawner: Spawner) {
    println!("Hello World!");

    loop {
        let delay_start = Instant::now();

        while delay_start.elapsed() < Duration::from_millis(1) {}
    }
}
