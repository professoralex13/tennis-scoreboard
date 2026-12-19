use arrform::{ArrForm, arrform};
use embedded_graphics::{
    Drawable,
    mono_font::{MonoTextStyle, ascii::FONT_7X14_BOLD},
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, Primitive, RgbColor, Size},
    primitives::{Circle, PrimitiveStyleBuilder, Rectangle},
    text::Text,
};

/// One player's row on the scoreboard.
#[derive(Clone, Copy, Debug, Default)]
pub struct SideScore {
    pub sets: u8,
    pub games: u8,
    pub points: u8,
}

pub fn write_score<T: DrawTarget<Color = Rgb888>>(
    display: &mut T,
    top: SideScore,
    bottom: SideScore,
) -> Result<(), T::Error> {
    let style = MonoTextStyle::new(&FONT_7X14_BOLD, Rgb888::WHITE);

    for (score, y) in [(top, 10), (bottom, 23)] {
        let SideScore {
            sets,
            games,
            points,
        } = score;
        Text::new(arrform!(1, "{sets}").as_str(), Point::new(5, y), style).draw(display)?;
        Text::new(arrform!(1, "{games}").as_str(), Point::new(13, y), style).draw(display)?;
        Text::new(arrform!(2, "{points}").as_str(), Point::new(21, y), style).draw(display)?;
    }

    Circle::with_center(Point::new(1, 5), 4)
        .into_styled(
            PrimitiveStyleBuilder::new()
                .fill_color(Rgb888::YELLOW)
                .build(),
        )
        .draw(display)?;

    Ok(())
}
