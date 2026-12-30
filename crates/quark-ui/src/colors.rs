use iced::Color;
use quark_core::RgbColor;

#[inline]
pub fn to_iced(c: RgbColor) -> Color {
    Color::from_rgb8(c.r, c.g, c.b)
}

#[inline]
pub fn to_iced_alpha(c: RgbColor, alpha: f32) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, alpha)
}
