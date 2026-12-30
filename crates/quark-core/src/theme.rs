use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SyntaxToken {
    Plain,
    Comment,
    Keyword,
    String,
    Number,
    Function,
    Type,
    Variable,
    Operator,
    Punctuation,
    Attribute,
    Constant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Theme {
    pub name: String,
    pub background: RgbColor,
    pub sidebar_bg: RgbColor,
    pub status_bar_bg: RgbColor,
    pub tab_bar_bg: RgbColor,
    pub active_line_bg: RgbColor,
    pub selection_bg: RgbColor,
    pub border: RgbColor,
    pub foreground: RgbColor,
    pub muted: RgbColor,
    pub accent: RgbColor,
    pub error: RgbColor,
    pub warning: RgbColor,
}

impl Theme {
    pub fn quark_dark() -> Self {
        Self {
            name: "Quark Dark".to_string(),
            background: RgbColor::new(22, 24, 29),
            sidebar_bg: RgbColor::new(18, 20, 24),
            status_bar_bg: RgbColor::new(15, 17, 21),
            tab_bar_bg: RgbColor::new(18, 20, 24),
            active_line_bg: RgbColor::new(31, 35, 43),
            selection_bg: RgbColor::new(45, 76, 124),
            border: RgbColor::new(40, 44, 52),
            foreground: RgbColor::new(212, 218, 228),
            muted: RgbColor::new(118, 128, 144),
            accent: RgbColor::new(97, 175, 239),
            error: RgbColor::new(224, 108, 117),
            warning: RgbColor::new(229, 192, 123),
        }
    }

    pub fn token_color(&self, token: SyntaxToken) -> RgbColor {
        match token {
            SyntaxToken::Plain => self.foreground,
            SyntaxToken::Comment => RgbColor::new(108, 118, 134),
            SyntaxToken::Keyword => RgbColor::new(198, 120, 221),
            SyntaxToken::String => RgbColor::new(152, 195, 121),
            SyntaxToken::Number => RgbColor::new(209, 154, 102),
            SyntaxToken::Function => RgbColor::new(97, 175, 239),
            SyntaxToken::Type => RgbColor::new(229, 192, 123),
            SyntaxToken::Variable => self.foreground,
            SyntaxToken::Operator => RgbColor::new(86, 182, 194),
            SyntaxToken::Punctuation => RgbColor::new(171, 178, 191),
            SyntaxToken::Attribute => RgbColor::new(224, 108, 117),
            SyntaxToken::Constant => RgbColor::new(209, 154, 102),
        }
    }
}
