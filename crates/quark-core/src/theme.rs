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
    pub const PRESETS: &'static [(&'static str, &'static str)] = &[
        ("quark-dark", "Quark Dark"),
        ("tokyo-night", "Tokyo Night"),
        ("nord", "Nord"),
        ("dracula", "Dracula"),
        ("quark-light", "Quark Light"),
    ];

    pub fn by_id(id: &str) -> Self {
        match id {
            "tokyo-night" => Self::tokyo_night(),
            "nord" => Self::nord(),
            "dracula" => Self::dracula(),
            "quark-light" => Self::quark_light(),
            _ => Self::quark_dark(),
        }
    }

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

    pub fn tokyo_night() -> Self {
        Self {
            name: "Tokyo Night".to_string(),
            background: RgbColor::new(26, 27, 38),
            sidebar_bg: RgbColor::new(22, 22, 30),
            status_bar_bg: RgbColor::new(18, 19, 26),
            tab_bar_bg: RgbColor::new(22, 22, 30),
            active_line_bg: RgbColor::new(36, 40, 59),
            selection_bg: RgbColor::new(54, 74, 130),
            border: RgbColor::new(41, 46, 66),
            foreground: RgbColor::new(192, 202, 245),
            muted: RgbColor::new(86, 95, 137),
            accent: RgbColor::new(122, 162, 247),
            error: RgbColor::new(247, 118, 142),
            warning: RgbColor::new(224, 175, 104),
        }
    }

    pub fn nord() -> Self {
        Self {
            name: "Nord".to_string(),
            background: RgbColor::new(46, 52, 64),
            sidebar_bg: RgbColor::new(39, 44, 54),
            status_bar_bg: RgbColor::new(34, 39, 48),
            tab_bar_bg: RgbColor::new(39, 44, 54),
            active_line_bg: RgbColor::new(59, 66, 82),
            selection_bg: RgbColor::new(67, 76, 94),
            border: RgbColor::new(67, 76, 94),
            foreground: RgbColor::new(216, 222, 233),
            muted: RgbColor::new(129, 141, 163),
            accent: RgbColor::new(136, 192, 208),
            error: RgbColor::new(191, 97, 106),
            warning: RgbColor::new(235, 203, 139),
        }
    }

    pub fn dracula() -> Self {
        Self {
            name: "Dracula".to_string(),
            background: RgbColor::new(40, 42, 54),
            sidebar_bg: RgbColor::new(33, 34, 44),
            status_bar_bg: RgbColor::new(27, 28, 36),
            tab_bar_bg: RgbColor::new(33, 34, 44),
            active_line_bg: RgbColor::new(52, 55, 70),
            selection_bg: RgbColor::new(68, 71, 90),
            border: RgbColor::new(68, 71, 90),
            foreground: RgbColor::new(248, 248, 242),
            muted: RgbColor::new(139, 148, 179),
            accent: RgbColor::new(189, 147, 249),
            error: RgbColor::new(255, 85, 85),
            warning: RgbColor::new(241, 250, 140),
        }
    }

    pub fn quark_light() -> Self {
        Self {
            name: "Quark Light".to_string(),
            background: RgbColor::new(250, 251, 253),
            sidebar_bg: RgbColor::new(240, 242, 246),
            status_bar_bg: RgbColor::new(232, 235, 241),
            tab_bar_bg: RgbColor::new(240, 242, 246),
            active_line_bg: RgbColor::new(234, 239, 248),
            selection_bg: RgbColor::new(186, 214, 247),
            border: RgbColor::new(214, 219, 228),
            foreground: RgbColor::new(36, 41, 47),
            muted: RgbColor::new(110, 119, 129),
            accent: RgbColor::new(9, 105, 218),
            error: RgbColor::new(207, 34, 46),
            warning: RgbColor::new(154, 103, 0),
        }
    }

    pub fn is_light(&self) -> bool {
        (self.background.r as u16 + self.background.g as u16 + self.background.b as u16) > 384
    }

    pub fn token_color(&self, token: SyntaxToken) -> RgbColor {
        if self.is_light() {
            return match token {
                SyntaxToken::Plain => self.foreground,
                SyntaxToken::Comment => RgbColor::new(110, 119, 129),
                SyntaxToken::Keyword => RgbColor::new(130, 80, 223),
                SyntaxToken::String => RgbColor::new(17, 99, 41),
                SyntaxToken::Number => RgbColor::new(5, 80, 174),
                SyntaxToken::Function => RgbColor::new(102, 57, 186),
                SyntaxToken::Type => RgbColor::new(149, 56, 0),
                SyntaxToken::Variable => self.foreground,
                SyntaxToken::Operator => RgbColor::new(5, 80, 174),
                SyntaxToken::Punctuation => RgbColor::new(87, 96, 106),
                SyntaxToken::Attribute => RgbColor::new(207, 34, 46),
                SyntaxToken::Constant => RgbColor::new(5, 80, 174),
            };
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_theme_presets_resolve() {
        for &(id, name) in Theme::PRESETS {
            let t = Theme::by_id(id);
            assert_eq!(t.name, name);
        }
        assert!(Theme::quark_light().is_light());
        assert!(!Theme::quark_dark().is_light());
    }
}
