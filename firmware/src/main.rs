#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embedded_graphics::{
    Drawable, Pixel,
    mono_font::{MonoTextStyle, ascii::FONT_6X10},
    pixelcolor::Rgb555,
    prelude::{Dimensions, DrawTarget, Point, Primitive, RgbColor, Size},
    primitives::Rectangle,
    text::Text,
};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    spi::master::{Config, Spi},
    time::{Duration, Instant, Rate},
};
use smart_leds::{RGB, RGB8, SmartLedsWrite};
use ws2812_spi::Ws2812;

esp_bootloader_esp_idf::esp_app_desc!();

fn convert_rgb(input: impl RgbColor) -> RGB8 {
    RGB8 {
        r: input.g(), // ws2812_spi flips these for some reason
        g: input.r(),
        b: input.b(),
    }
}

const COLUMNS: usize = 35;
const ROWS: usize = 25;

struct SnakingLedDriver<D> {
    driver: D,

    pixels: [RGB8; ROWS * COLUMNS],
}

impl<D, E> SnakingLedDriver<D>
where
    D: SmartLedsWrite<Error = E, Color = RGB8>,
{
    fn update(&mut self) -> Result<(), E> {
        self.driver.write(self.pixels)
    }
}

impl<D> Dimensions for SnakingLedDriver<D> {
    fn bounding_box(&self) -> Rectangle {
        Rectangle {
            top_left: Point::zero(),
            size: Size::new(COLUMNS as u32, ROWS as u32),
        }
    }
}

impl<D, E> DrawTarget for SnakingLedDriver<D>
where
    D: SmartLedsWrite<Error = E, Color = RGB8>,
{
    type Color = Rgb555;
    type Error = E;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = embedded_graphics::Pixel<Self::Color>>,
    {
        for Pixel(Point { x, y }, color) in pixels {
            if x < 0 || x >= COLUMNS as i32 || y < 0 || y >= ROWS as i32 {
                continue;
            }

            let index = if y % 2 == 0 {
                y as usize * COLUMNS + x as usize
            } else {
                (y + 1) as usize * COLUMNS - x as usize - 1
            };

            self.pixels[index] = convert_rgb(color);
        }

        self.update()
    }

    fn clear(&mut self, color: Self::Color) -> Result<(), Self::Error> {
        self.pixels = [convert_rgb(color); _];

        self.update()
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

    let mut display_driver = SnakingLedDriver {
        driver: Ws2812::new(spi),
        pixels: [RGB::new(0, 0, 0); _],
    };

    let rectangle = Rectangle::new(Point::new(0, 0), Size::new(COLUMNS as u32, ROWS as u32));

    let style = embedded_graphics::primitives::PrimitiveStyleBuilder::new()
        .fill_color(Rgb555::GREEN)
        .build();

    rectangle
        .into_styled(style)
        .draw(&mut display_driver)
        .unwrap();

    // Create a new text style.
    let text_style = embedded_graphics::text::TextStyleBuilder::new()
        .alignment(embedded_graphics::text::Alignment::Center)
        .line_height(embedded_graphics::text::LineHeight::Percent(80))
        .build();

    let character_style = MonoTextStyle::new(&FONT_6X10, Rgb555::RED);

    Text::with_text_style(
        "I\nLove\nTennis",
        Point::new(COLUMNS as i32 / 2, 7),
        character_style,
        text_style,
    )
    .draw(&mut display_driver)
    .unwrap();

    loop {
        let delay_start = Instant::now();

        while delay_start.elapsed() < Duration::from_millis(40) {}
    }
}
