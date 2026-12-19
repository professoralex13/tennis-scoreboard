//! An embedded-graphics framebuffer for an LED matrix, flushed through an
//! async LED driver so the SPI transfer doesn't block the executor.

use embedded_graphics::{
    Pixel,
    pixelcolor::Rgb888,
    prelude::{DrawTarget, OriginDimensions, Point, RgbColor, Size},
};
use smart_leds::{RGB8, SmartLedsWriteAsync, brightness, gamma};

/// Maps matrix coordinates to the LED's index along the strip.
pub trait Layout {
    fn map(&self, p: Point) -> Option<usize>;
    fn size(&self) -> Size;
}

pub struct LedMatrix<W, L, const N: usize> {
    writer: W,
    layout: L,
    content: [RGB8; N],
    brightness: u8,
}

impl<W, L, const N: usize> LedMatrix<W, L, N>
where
    W: SmartLedsWriteAsync<Color = RGB8>,
    L: Layout,
{
    pub fn new(writer: W, layout: L) -> Self {
        Self {
            writer,
            layout,
            content: [RGB8::default(); N],
            brightness: 255,
        }
    }

    pub fn set_brightness(&mut self, brightness: u8) {
        self.brightness = brightness;
    }

    pub async fn flush_with_gamma(&mut self) -> Result<(), W::Error> {
        let pixels = brightness(gamma(self.content.iter().copied()), self.brightness);
        self.writer.write(pixels).await
    }
}

impl<W, L: Layout, const N: usize> DrawTarget for LedMatrix<W, L, N> {
    type Color = Rgb888;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Rgb888>>,
    {
        for Pixel(point, color) in pixels {
            if let Some(led) = self
                .layout
                .map(point)
                .and_then(|index| self.content.get_mut(index))
            {
                *led = RGB8::new(color.r(), color.g(), color.b());
            }
        }
        Ok(())
    }
}

impl<W, L: Layout, const N: usize> OriginDimensions for LedMatrix<W, L, N> {
    fn size(&self) -> Size {
        self.layout.size()
    }
}
