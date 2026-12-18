//! Look and feel, shared with 뚝딱캐드 (dark chrome), with this program's green.

use eframe::egui::{self, Color32, CornerRadius, FontId, Stroke, TextStyle, Visuals};

use crate::fonts::FontDb;

pub const ACCENT: Color32 = Color32::from_rgb(38, 176, 124);
pub const ACCENT_DIM: Color32 = Color32::from_rgb(26, 92, 68);
pub const PANEL: Color32 = Color32::from_rgb(32, 35, 40);
pub const PANEL_DARK: Color32 = Color32::from_rgb(25, 28, 32);
pub const BORDER: Color32 = Color32::from_rgb(48, 52, 59);
pub const TEXT: Color32 = Color32::from_rgb(214, 218, 224);
pub const TEXT_DIM: Color32 = Color32::from_rgb(140, 147, 158);
pub const HOVER: Color32 = Color32::from_rgb(52, 57, 65);
/// Behind the pages.
pub const DESK: Color32 = Color32::from_rgb(58, 62, 69);
pub const WARN: Color32 = Color32::from_rgb(255, 196, 92);

/// The family for titles: 뚝딱체 Bold, the 뚝딱 series' own typeface.
pub fn title_font(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name(TITLE.into()))
}

const TITLE: &str = "ttukttak";

/// Korean UI font first, so Hangul and Latin share one typeface. Titles use
/// 뚝딱체 (built into the program: the 2,350 common Hangul syllables, Latin
/// and punctuation; anything else falls back to the UI font).
fn install_font(ctx: &egui::Context, fonts: &FontDb) {
    let mut defs = egui::FontDefinitions::default();
    for name in ["맑은 고딕", "나눔고딕", "noto sans kr", "굴림"] {
        if let Some((path, index)) = fonts.file_of(name)
            && let Ok(bytes) = std::fs::read(&path)
        {
            let mut fd = egui::FontData::from_owned(bytes);
            fd.index = index;
            defs.font_data.insert("korean".into(), fd.into());
            defs.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "korean".into());
            defs.families.entry(egui::FontFamily::Monospace).or_default().push("korean".into());
            break;
        }
    }
    defs.font_data.insert(
        TITLE.into(),
        egui::FontData::from_static(include_bytes!("../assets/brand/fonts/Ttukttak-Bold-ui.ttf")).into(),
    );
    let mut title = vec![TITLE.to_string()];
    title.extend(defs.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default());
    defs.families.insert(egui::FontFamily::Name(TITLE.into()), title);
    ctx.set_fonts(defs);
}

pub fn apply(ctx: &egui::Context, fonts: &FontDb) {
    install_font(ctx, fonts);
    let mut v = Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = Color32::from_rgb(38, 42, 48);
    v.extreme_bg_color = PANEL_DARK;
    v.faint_bg_color = Color32::from_rgb(36, 40, 45);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    v.selection.bg_fill = ACCENT_DIM;
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.hyperlink_color = ACCENT;
    let r = CornerRadius::same(4);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = r;
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.bg_fill = Color32::from_rgb(44, 48, 55);
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(44, 48, 55);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_fill = Color32::from_rgb(56, 61, 70);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(56, 61, 70);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(72, 78, 88));
    v.widgets.active.bg_fill = ACCENT_DIM;
    v.widgets.active.weak_bg_fill = ACCENT_DIM;
    v.widgets.open.weak_bg_fill = Color32::from_rgb(56, 61, 70);
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.all_styles_mut(|s| {
        s.text_styles = [
            (TextStyle::Small, FontId::proportional(11.5)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Heading, title_font(16.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        s.spacing.item_spacing = egui::vec2(6.0, 5.0);
        s.spacing.button_padding = egui::vec2(8.0, 4.0);
        s.spacing.interact_size.y = 24.0;
        s.spacing.menu_margin = egui::Margin::same(6);
    });
}
