//! Which writing system a character belongs to.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Script {
    #[default]
    Hangul,
    Latin,
    Hanja,
    Japanese,
    Other,
    Symbol,
}

impl Script {
    pub fn of(c: char) -> Script {
        match c as u32 {
            0x1100..=0x11FF | 0x3130..=0x318F | 0xA960..=0xA97F | 0xAC00..=0xD7AF | 0xD7B0..=0xD7FF => Script::Hangul,
            0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2FFFF => Script::Hanja,
            0x3040..=0x30FF | 0x31F0..=0x31FF => Script::Japanese,
            0x0000..=0x024F | 0x1E00..=0x1EFF => Script::Latin,
            0x2000..=0x2BFF | 0x3000..=0x303F | 0xFF00..=0xFFEF => Script::Symbol,
            _ => Script::Other,
        }
    }
}
