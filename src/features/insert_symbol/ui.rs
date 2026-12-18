//! 특수 문자: symbols, circled numbers and units to put in.

use eframe::egui::{self, Color32, Sense, Stroke};

use crate::shared::ui::theme;

pub const SYMBOL_TABS: [(&str, &str); 6] = [
    ("기호", "※★☆●○◎◆◇■□▲△▼▽▶▷◀◁♥♡♣♧♠♤☎☏☞☜✓✗·…‥〃§¶†‡※"),
    ("괄호", "「」『』【】〈〉《》〔〕（）［］｛｝‘’“”〝〟"),
    ("화살표", "→←↑↓↔↕⇒⇔⇐⇑⇓↗↘↙↖"),
    ("수학", "±×÷≠≤≥≒≡∞∴∵√∑∏∫∮∂∇∈∋⊂⊃∪∩∧∨¬∀∃°′″‰％"),
    ("번호", "①②③④⑤⑥⑦⑧⑨⑩⑪⑫⑬⑭⑮⑯⑰⑱⑲⑳㉠㉡㉢㉣㉤㉥㉦㉧㉨㉩㉪㉫㉬㉭㉮㉯㉰㉱㉲㉳㉴㉵㉶㉷㉸㉹㉺㉻ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩⅰⅱⅲⅳⅴⅵⅶⅷⅸⅹ⑴⑵⑶⑷⑸⑹⑺⑻⑼⑽"),
    ("단위", "㎜㎝㎞㎡㎥㎎㎏㎖ℓ㏄㎾㎽℃℉₩$€¥£¢㈜㉿№™©®㏇"),
];

/// The 특수 문자 panel: pages of symbols and the ones used lately. Returns the
/// symbol clicked.
pub fn symbol_panel(ui: &mut egui::Ui, tab: &mut usize, recent: &mut Vec<String>) -> Option<String> {
    const CELL: f32 = 30.0;
    const COLS: usize = 10;
    let width = COLS as f32 * CELL;
    ui.set_width(width);
    let mut out = None;
    // Page tabs as a segmented bar.
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let w = width / SYMBOL_TABS.len() as f32;
        for (i, (name, _)) in SYMBOL_TABS.iter().enumerate() {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(w, 26.0), Sense::click());
            let on = *tab == i;
            let p = ui.painter();
            if on {
                p.rect_filled(r.shrink(1.0), 4.0, theme::ACCENT_DIM);
            } else if resp.hovered() {
                p.rect_filled(r.shrink(1.0), 4.0, theme::HOVER);
            }
            p.text(r.center(), egui::Align2::CENTER_CENTER, *name, egui::FontId::proportional(12.5), if on { Color32::WHITE } else { theme::TEXT });
            if resp.clicked() {
                *tab = i;
            }
        }
    });
    ui.add_space(6.0);
    let mut grid = |ui: &mut egui::Ui, items: Vec<String>| {
        ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
        for row in items.chunks(COLS) {
            ui.horizontal(|ui| {
                for t in row {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(CELL, CELL), Sense::click());
                    let p = ui.painter();
                    if resp.hovered() {
                        p.rect_filled(r.shrink(1.0), 4.0, theme::HOVER);
                        p.rect_stroke(r.shrink(1.0), 4.0, Stroke::new(1.0, theme::ACCENT), egui::StrokeKind::Inside);
                    }
                    p.text(r.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(16.0), if resp.hovered() { Color32::WHITE } else { theme::TEXT });
                    let code = t.chars().next().map(|c| format!("U+{:04X}", c as u32)).unwrap_or_default();
                    if resp.on_hover_text(code).clicked() {
                        out = Some(t.clone());
                    }
                }
            });
        }
    };
    let items: Vec<String> = SYMBOL_TABS[*tab].1.chars().map(String::from).collect();
    egui::ScrollArea::vertical().id_salt("symbol-grid").max_height(6.0 * CELL).show(ui, |ui| grid(ui, items));
    if !recent.is_empty() {
        ui.add_space(6.0);
        ui.label(egui::RichText::new("최근에 쓴 문자").size(11.5).color(theme::TEXT_DIM));
        grid(ui, recent.clone());
    }
    if let Some(t) = &out {
        recent.retain(|r| r != t);
        recent.insert(0, t.clone());
        recent.truncate(COLS);
    }
    out
}

/// The panel's page and the symbols put in lately (kept between runs).
#[derive(Default)]
pub struct Symbols {
    tab: usize,
    recent: Vec<String>,
}

impl Symbols {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Symbols {
        let recent = storage.and_then(|st| st.get_string("recent_symbols")).map(|v| v.split('\u{1f}').filter(|x| !x.is_empty()).map(String::from).collect()).unwrap_or_default();
        Symbols { tab: 0, recent }
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string("recent_symbols", self.recent.join("\u{1f}"));
    }

    /// The panel; the symbol clicked, to put in.
    pub fn panel(&mut self, ui: &mut egui::Ui) -> Option<String> {
        symbol_panel(ui, &mut self.tab, &mut self.recent)
    }
}
