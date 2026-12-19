use arrform::{ArrForm, arrform};
use embedded_graphics::{
    Drawable,
    mono_font::{MonoTextStyle, ascii::FONT_7X14_BOLD},
    pixelcolor::Rgb888,
    prelude::{DrawTarget, Point, Primitive, RgbColor, Size},
    primitives::{Circle, PrimitiveStyleBuilder, Rectangle},
    text::Text,
};

pub fn write_score<T: DrawTarget<Color = Rgb888>>(
    display: &mut T,
    sets: u8,
    games: u8,
    points: u8,
) -> Result<(), T::Error> {
    let style = MonoTextStyle::new(&FONT_7X14_BOLD, Rgb888::WHITE);

    Text::new(arrform!(1, "{sets}").as_str(), Point::new(5, 10), style).draw(display)?;
    Text::new(arrform!(1, "{games}").as_str(), Point::new(13, 10), style).draw(display)?;
    Text::new(arrform!(2, "{points}").as_str(), Point::new(21, 10), style).draw(display)?;

    Text::new(arrform!(1, "{sets}").as_str(), Point::new(5, 23), style).draw(display)?;
    Text::new(arrform!(1, "{games}").as_str(), Point::new(13, 23), style).draw(display)?;
    Text::new(arrform!(2, "{points}").as_str(), Point::new(21, 23), style).draw(display)?;

    let outline_style = PrimitiveStyleBuilder::new()
        .stroke_color(Rgb888::GREEN)
        .stroke_width(1)
        .build();

    let filled_style = PrimitiveStyleBuilder::new()
        .fill_color(Rgb888::GREEN)
        .build();

    // Draw outine. The right box is one pixel wider than the others because the
    // points need two digits (13 px).
    Rectangle::new(Point::new(4, 0), Size::new(31, 25))
        .into_styled(outline_style)
        .draw(display)?;

    Rectangle::new(Point::new(11, 0), Size::new(2, 25))
        .into_styled(filled_style)
        .draw(display)?;

    Rectangle::new(Point::new(19, 0), Size::new(2, 25))
        .into_styled(filled_style)
        .draw(display)?;

    Rectangle::new(Point::new(4, 11), Size::new(31, 3))
        .into_styled(filled_style)
        .draw(display)?;

    Circle::with_center(Point::new(1, 5), 4)
        .into_styled(
            PrimitiveStyleBuilder::new()
                .fill_color(Rgb888::YELLOW)
                .build(),
        )
        .draw(display)?;

    Ok(())
}
