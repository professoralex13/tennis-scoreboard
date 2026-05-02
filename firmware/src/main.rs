#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embedded_graphics::{
    Drawable,
    mono_font::{MonoTextStyle, ascii::FONT_6X10},
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, Primitive, RgbColor, Size},
    primitives::Rectangle,
    text::Text,
};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    spi::master::{Config, Spi},
    time::{Duration, Instant, Rate},
};
use smart_leds_matrix::{SmartLedMatrix, layout::Layout};
use ws2812_spi::{RGB, Ws2812};

esp_bootloader_esp_idf::esp_app_desc!();

const COLUMNS: u32 = 35;
const ROWS: u32 = 25;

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

    let spi = Spi::new(
        peripherals.SPI2,
        Config::default().with_frequency(Rate::from_mhz(2)),
    )
    .unwrap()
    .with_mosi(peripherals.GPIO4);

    let ws = Ws2812::<_, _, RGB>::new(spi);

    let mut matrix = SmartLedMatrix::<_, _, { (ROWS * COLUMNS) as usize }>::new(
        ws,
        SnakingMatrix::<ROWS, COLUMNS>,
    );

    matrix.set_brightness(15);
    matrix.clear(Rgb888::BLACK);

    let rectangle = Rectangle::new(Point::new(0, 0), Size::new(COLUMNS as u32, ROWS as u32));

    let style = embedded_graphics::primitives::PrimitiveStyleBuilder::new()
        .fill_color(Rgb888::GREEN)
        .build();

    rectangle.into_styled(style).draw(&mut matrix).unwrap();

    // Create a new text style.
    let text_style = embedded_graphics::text::TextStyleBuilder::new()
        .alignment(embedded_graphics::text::Alignment::Center)
        .line_height(embedded_graphics::text::LineHeight::Percent(80))
        .build();

    let character_style = MonoTextStyle::new(&FONT_6X10, Rgb888::RED);

    Text::with_text_style(
        "I\nLove\nTennis",
        Point::new(COLUMNS as i32 / 2, 7),
        character_style,
        text_style,
    )
    .draw(&mut matrix)
    .unwrap();

    matrix.flush_with_gamma().unwrap();

    loop {
        let delay_start = Instant::now();

        while delay_start.elapsed() < Duration::from_millis(40) {}
    }
}
