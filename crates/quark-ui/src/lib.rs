//! QuarkCode native GPU user interface (`iced` / `wgpu`).

mod app;
mod colors;
mod editor_view;
mod i18n;
mod text_utils;

pub use app::{Message, QuarkApp, run};
