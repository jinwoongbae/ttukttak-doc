//! Saving: asking what kind of file to save as, and warning when saving
//! over the original would drop what the program could not read.

use eframe::egui::{self, Color32, Key, Rect, Sense, Stroke};

use crate::entities::document::model::Format;
use crate::shared::ui::theme;

pub enum Lossy {
    Cancel,
    /// Save under another name instead (on to "which kind?").
    SaveAs,
    SaveAnyway,
}

/// "Saving over the original loses `what`": what to do.
pub fn ask_lossy(ctx: &egui::Context, what: &str) -> Option<Lossy> {
    let mut answer = None;
    egui::Modal::new(egui::Id::new("lossy")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.label(egui::RichText::new("원래 파일에 저장하면 빠지는 내용이 있습니다").heading().color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("이 문서의 {what}은(는) 뚝딱문서가 아직 다루지 못해, 그대로 저장하면 원래 파일에서 사라집니다. 다른 이름으로 저장하면 원래 파일은 그대로 남습니다.")).color(theme::TEXT_DIM));
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("취소").min_size(egui::vec2(72.0, 30.0))).clicked() || ui.input(|i| i.key_pressed(Key::Escape)) {
                answer = Some(Lossy::Cancel);
            }
            if ui.add(egui::Button::new("그래도 저장").min_size(egui::vec2(96.0, 30.0))).clicked() {
                answer = Some(Lossy::SaveAnyway);
            }
            if ui.add(egui::Button::new(egui::RichText::new("다른 이름으로 저장").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(128.0, 30.0))).clicked() {
                answer = Some(Lossy::SaveAs);
            }
        });
    });
    answer
}

/// "Save as which kind?" for the document called `name`, now of kind
/// `format`: Some(Some(kind)) when picked, Some(None) when cancelled.
pub fn ask_format(ctx: &egui::Context, name: &str, format: Option<Format>) -> Option<Option<Format>> {
    let current = match format {
        Some(Format::Docx) => Format::Docx,
        _ => Format::Hwpx,
    };
    // A new document has no kind yet: 한글 is offered as the default.
    let tag = if format.is_none() { "기본" } else { "지금 형식" };
    let mut pick = None;
    let mut cancel = false;
    egui::Modal::new(egui::Id::new("save-kind")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
        ui.set_width(452.0);
        ui.label(egui::RichText::new("어떤 문서로 저장할까요?").heading().color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(format!("'{name}'")).color(theme::TEXT_DIM));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            for (fmt, letter, col, title, ext, note) in [
                (Format::Hwpx, "한", Color32::from_rgb(28, 150, 190), "한글 문서", ".hwpx", "한글 2010 이후, 한컴오피스"),
                (Format::Docx, "W", Color32::from_rgb(52, 112, 220), "워드 문서", ".docx", "MS 워드, 구글 문서, 한컴오피스"),
            ] {
                let (r, resp) = ui.allocate_exact_size(egui::vec2(220.0, 132.0), Sense::click());
                let p = ui.painter();
                let chosen = fmt == current;
                let bg = if resp.is_pointer_button_down_on() { theme::ACCENT_DIM } else if resp.hovered() { Color32::from_rgb(50, 55, 63) } else { Color32::from_rgb(40, 44, 51) };
                p.rect_filled(r, 10.0, bg);
                let stroke = if resp.hovered() { Stroke::new(2.0, theme::ACCENT) } else if chosen { Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.6)) } else { Stroke::new(1.0, theme::BORDER) };
                p.rect_stroke(r, 10.0, stroke, egui::StrokeKind::Inside);
                let badge = Rect::from_min_size(r.min + egui::vec2(16.0, 16.0), egui::vec2(40.0, 40.0));
                p.rect_filled(badge, 9.0, col);
                p.text(badge.center() + egui::vec2(0.0, 1.0), egui::Align2::CENTER_CENTER, letter, egui::FontId::proportional(22.0), Color32::WHITE);
                p.text(egui::pos2(badge.right() + 12.0, badge.top() + 3.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(16.0), Color32::WHITE);
                p.text(egui::pos2(badge.right() + 12.0, badge.bottom() - 2.0), egui::Align2::LEFT_BOTTOM, ext, egui::FontId::proportional(13.0), theme::TEXT_DIM);
                p.text(egui::pos2(r.left() + 16.0, r.bottom() - 40.0), egui::Align2::LEFT_CENTER, "여는 프로그램", egui::FontId::proportional(11.0), theme::TEXT_DIM);
                p.text(egui::pos2(r.left() + 16.0, r.bottom() - 22.0), egui::Align2::LEFT_CENTER, note, egui::FontId::proportional(12.0), theme::TEXT);
                if chosen {
                    p.text(egui::pos2(r.right() - 14.0, r.top() + 14.0), egui::Align2::RIGHT_TOP, tag, egui::FontId::proportional(10.5), theme::ACCENT);
                }
                if resp.clicked() {
                    pick = Some(fmt);
                }
            }
        });
        ui.add_space(14.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add(egui::Button::new("취소").min_size(egui::vec2(88.0, 30.0))).clicked() {
                cancel = true;
            }
            ui.label(egui::RichText::new(format!("Enter: {} 형식({})으로", tag.trim_end_matches(" 형식"), if current == Format::Docx { "워드" } else { "한글" })).small().color(theme::TEXT_DIM));
        });
    });
    if ctx.input(|i| i.key_pressed(Key::Escape)) {
        cancel = true;
    }
    if ctx.input(|i| i.key_pressed(Key::Enter)) {
        pick = Some(current);
    }
    if let Some(f) = pick {
        Some(Some(f))
    } else if cancel {
        Some(None)
    } else {
        None
    }
}

/// "These fonts will look different there": after saving as `format`,
/// naming `fonts` the reader most likely lacks. True when closed.
pub fn font_notice(ctx: &egui::Context, fonts: &[String], format: Format) -> bool {
    let mut close = false;
    let list = fonts.join(", ");
    let (title, body) = match format {
        Format::Docx => (
            "워드에서 다르게 보일 글꼴이 있습니다",
            format!("{list}은(는) 문서 안에 넣을 수 없는 글꼴이라(글꼴 만든 곳이 막았거나 .otf 방식), 이 글꼴이 없는 PC의 워드에서는 다른 글꼴로 바뀌어 보입니다. 받는 분이 같은 글꼴을 설치하면 그대로 보입니다."),
        ),
        _ => (
            "한컴오피스에서는 적용되지 않는 글꼴이 있습니다",
            format!("{list}은(는) 한컴오피스에 들어 있지 않은 글꼴입니다. 한글 문서는 글꼴을 함께 담아 보낼 수 없어서, 이 글꼴이 없는 PC의 한글에서는 다른 글꼴로 바뀌어 보이고 줄이 나뉘는 곳도 달라질 수 있습니다.\n\n그대로 보여야 하면 받는 분이 같은 글꼴을 설치하거나, 워드 문서(docx)로 저장해 보내세요. docx에는 글꼴이 함께 들어갑니다."),
        ),
    };
    egui::Modal::new(egui::Id::new("font-notice")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(20)).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(egui::RichText::new(title).heading().color(theme::TEXT));
        ui.add_space(4.0);
        ui.label(egui::RichText::new(body).color(theme::TEXT_DIM));
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let ok = ui.add(egui::Button::new(egui::RichText::new("확인").color(Color32::WHITE).strong()).fill(theme::ACCENT_DIM).stroke(Stroke::new(1.0, theme::ACCENT)).min_size(egui::vec2(72.0, 30.0)));
            if ok.clicked() || ui.input(|i| i.key_pressed(Key::Escape) || i.key_pressed(Key::Enter)) {
                close = true;
            }
        });
    });
    close
}
