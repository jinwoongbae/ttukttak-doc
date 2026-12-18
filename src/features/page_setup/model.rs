//! 쪽 설정: paper size and margins, edited in millimetres.

use crate::entities::document::model::Page;
use crate::shared::lib::text::trim_num;

pub const PAPERS: [(&str, f32, f32); 7] = [
    ("A4", 210.0, 297.0),
    ("A3", 297.0, 420.0),
    ("A5", 148.0, 210.0),
    ("B4", 257.0, 364.0),
    ("B5", 182.0, 257.0),
    ("레터", 215.9, 279.4),
    ("리걸", 215.9, 355.6),
];

/// Margin presets: top, bottom, left, right in mm.
pub const MARGIN_PRESETS: [(&str, [f32; 4]); 4] = [
    ("한글 기본", [20.0, 15.0, 30.0, 30.0]),
    ("워드 기본", [25.4, 25.4, 25.4, 25.4]),
    ("좁게", [12.7, 12.7, 12.7, 12.7]),
    ("넓게", [25.4, 25.4, 50.8, 50.8]),
];

/// The 쪽 설정 values being edited, in millimetres.
#[derive(Clone)]
pub struct PageDlg {
    pub w: f32,
    pub h: f32,
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub header: f32,
    pub footer: f32,
    pub all: bool,
}

pub const PT_PER_MM: f32 = 72.0 / 25.4;

impl PageDlg {
    pub fn from_page(p: &Page) -> Self {
        let mm = |v: f32| (v / PT_PER_MM * 10.0).round() / 10.0;
        PageDlg { w: mm(p.width), h: mm(p.height), top: mm(p.top), bottom: mm(p.bottom), left: mm(p.left), right: mm(p.right), header: mm(p.header), footer: mm(p.footer), all: true }
    }

    pub fn to_page(&self) -> Page {
        // Leave at least 20 mm to write in, whatever was typed.
        let fit = |a: f32, b: f32, room: f32| {
            let over = (a + b - (room - 20.0)).max(0.0);
            if over > 0.0 && a + b > 0.0 { (a - over * a / (a + b), b - over * b / (a + b)) } else { (a, b) }
        };
        let (left, right) = fit(self.left, self.right, self.w);
        let (top, bottom) = fit(self.top, self.bottom, self.h);
        Page {
            width: self.w * PT_PER_MM,
            height: self.h * PT_PER_MM,
            left: left * PT_PER_MM,
            right: right * PT_PER_MM,
            top: top * PT_PER_MM,
            bottom: bottom * PT_PER_MM,
            header: self.header * PT_PER_MM,
            footer: self.footer * PT_PER_MM,
        }
    }

    pub fn margins(&self) -> [f32; 4] {
        [self.top, self.bottom, self.left, self.right]
    }

    pub fn paper_name(&self) -> String {
        let (a, b) = (self.w.min(self.h), self.w.max(self.h));
        PAPERS.iter().find(|(_, w, h)| (w - a).abs() < 1.0 && (h - b).abs() < 1.0).map(|p| p.0.to_string()).unwrap_or_else(|| format!("사용자 정의 {} × {}", trim_num(self.w), trim_num(self.h)))
    }
}
