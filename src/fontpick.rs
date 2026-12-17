//! Choosing a font: a short menu of favourites (and the fonts the document
//! uses), and a window with every font, a search box, star toggles and
//! names drawn in their own typeface.

use std::collections::HashMap;

use eframe::egui::{self, Color32, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};

use crate::fonts::FontDb;
use crate::layout::Layouter;
use crate::model::*;
use crate::render::Renderer;
use crate::theme;

const SAMPLE: &str = "가나다라마바사 ABC abc 123";

#[derive(Default)]
pub struct FontPicker {
    pub favorites: Vec<String>,
    /// Every font, as shown, with all its names for searching.
    all: Vec<(String, String)>,
    window: bool,
    query: String,
    only_favorites: bool,
    focus_search: bool,
    hovered: Option<String>,
    renderer: Renderer,
    previews: HashMap<(String, String, u32), Option<(TextureHandle, Vec2)>>,
}

impl FontPicker {
    pub fn new(fonts: &FontDb, saved: Option<String>) -> FontPicker {
        let all = fonts.families().into_iter().map(|f| {
            let mut key = f.to_lowercase();
            for n in fonts.all_names(&f) {
                key.push('\n');
                key.push_str(&n);
            }
            (f, key)
        });
        let all: Vec<(String, String)> = all.collect();
        let favorites = match saved {
            Some(s) => s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            None => ["맑은 고딕", "나눔고딕", "나눔명조", "바탕", "돋움", "굴림"].iter().filter(|n| all.iter().any(|(f, _)| f == *n)).map(|n| n.to_string()).collect(),
        };
        FontPicker { favorites, all, ..Default::default() }
    }

    pub fn saved(&self) -> String {
        self.favorites.join("\n")
    }

    fn is_fav(&self, name: &str) -> bool {
        self.favorites.iter().any(|f| f.eq_ignore_ascii_case(name))
    }

    fn toggle_fav(&mut self, name: &str) {
        if self.is_fav(name) {
            self.favorites.retain(|f| !f.eq_ignore_ascii_case(name));
        } else {
            self.favorites.push(name.to_string());
        }
    }

    pub fn open_window(&mut self) {
        self.window = true;
        self.focus_search = true;
        self.query.clear();
    }

    /// `text` set in `font` at `size` pt, cropped to the ink, as a texture (cached).
    fn preview(&mut self, ctx: &egui::Context, fonts: &mut FontDb, font: &str, text: &str, size: f32) -> Option<(TextureHandle, Vec2)> {
        let key = (font.to_string(), text.to_string(), (size * 10.0) as u32);
        if let Some(p) = self.previews.get(&key) {
            return p.clone();
        }
        let ppp = ctx.pixels_per_point();
        let mut doc = Document::blank();
        doc.char_styles[0] = CharStyle { font: font.into(), latin: font.into(), size, ..CharStyle::default() };
        doc.para_styles[0] = ParaStyle { align: Align::Left, line: LineSpacing::Percent(130.0), ..ParaStyle::default() };
        let sec = &mut doc.sections[0];
        sec.page = Page { width: 900.0, height: size * 2.0, left: 0.0, right: 0.0, top: size * 0.25, bottom: 0.0, header: 0.0, footer: 0.0 };
        sec.header.clear();
        sec.footer.clear();
        sec.page_num = PageNumPos::default();
        let mut para = Para::new(0);
        para.insert_text(0, text, 0);
        sec.blocks = vec![Block::Para(para)];
        let layout = Layouter::run(&doc, fonts);
        let out = (|| {
            let page = layout.pages.first()?;
            let w = layout.lines.first().and_then(|l| l.xs.last().copied()).unwrap_or(0.0).max(1.0);
            let pm = self.renderer.page(&doc, fonts, page, ppp);
            let pw = ((w * ppp).ceil() as usize + 2).min(pm.width() as usize);
            let ph = pm.height() as usize;
            let full = pm.width() as usize;
            let mut px = Vec::with_capacity(pw * ph * 4);
            // Ink becomes alpha over white, so the caller can tint it any colour.
            for y in 0..ph {
                for c in pm.data()[(y * full) * 4..(y * full + pw) * 4].chunks_exact(4) {
                    let a = 255 - ((c[0] as u16 + c[1] as u16 + c[2] as u16) / 3) as u8;
                    px.extend_from_slice(&[a, a, a, a]);
                }
            }
            let img = egui::ColorImage::from_rgba_premultiplied([pw, ph], &px);
            let tex = ctx.load_texture(format!("font:{font}:{text}:{size}"), img, egui::TextureOptions::LINEAR);
            Some((tex, vec2(pw as f32, ph as f32) / ppp))
        })();
        self.previews.insert(key, out.clone());
        out
    }

    /// A row: star, then the name in its own font. Returns (picked, star clicked).
    fn row(&mut self, ui: &mut egui::Ui, fonts: &mut FontDb, name: &str, current: bool, width: f32) -> (bool, bool) {
        let h = 32.0;
        let (rect, resp) = ui.allocate_exact_size(vec2(width, h), Sense::click());
        let star_rect = Rect::from_min_size(rect.min + vec2(4.0, 6.0), vec2(20.0, 20.0));
        let star_resp = ui.interact(star_rect, ui.scope_id().with(("star", name)), Sense::click());
        let p = ui.painter().clone();
        if current {
            p.rect_filled(rect, 4.0, theme::ACCENT_DIM);
        } else if resp.hovered() {
            p.rect_filled(rect, 4.0, theme::HOVER);
        }
        if resp.hovered() {
            self.hovered = Some(name.to_string());
        }
        let fav = self.is_fav(name);
        star(&p, star_rect.center(), 7.0, fav, if fav { Color32::from_rgb(255, 196, 60) } else if star_resp.hovered() { theme::TEXT } else { Color32::from_gray(90) });
        let star_resp = star_resp.on_hover_text(if fav { "즐겨찾기에서 빼기" } else { "즐겨찾기에 넣기" });
        // The name drawn in its own font on a light chip, so dark text reads.
        let x0 = star_rect.right() + 8.0;
        if let Some((tex, size)) = self.preview(ui.ctx(), fonts, name, name, 14.0) {
            let maxw = rect.right() - x0 - 6.0;
            let w = size.x.min(maxw);
            let r = Rect::from_min_size(pos2(x0, rect.center().y - size.y / 2.0), vec2(w, size.y));
            let ink = if current || resp.hovered() { Color32::WHITE } else { theme::TEXT };
            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(w / size.x, 1.0)), ink);
        } else {
            p.text(pos2(x0, rect.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(13.0), theme::TEXT);
        }
        (resp.clicked() && !star_resp.clicked(), star_resp.clicked())
    }

    /// The toolbar's font box: favourites and the document's fonts, plus "모든 글꼴…".
    pub fn combo(&mut self, ui: &mut egui::Ui, fonts: &mut FontDb, current: &str, in_doc: &[String]) -> Option<String> {
        let mut picked = None;
        let (rect, resp) = ui.allocate_exact_size(vec2(158.0, 24.0), Sense::click());
        let v = ui.style().interact(&resp);
        ui.painter().rect(rect, 4.0, v.weak_bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
        let text_rect = rect.shrink2(vec2(8.0, 0.0));
        ui.painter().with_clip_rect(text_rect.with_max_x(rect.right() - 20.0)).text(text_rect.left_center(), egui::Align2::LEFT_CENTER, current, egui::FontId::proportional(13.5), theme::TEXT);
        let c = pos2(rect.right() - 11.0, rect.center().y);
        ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-4.0, -2.0), c + vec2(4.0, -2.0), c + vec2(0.0, 3.0)], theme::TEXT_DIM, Stroke::NONE));
        let resp = resp.on_hover_text("글꼴");
        egui::Popup::from_toggle_button_response(&resp).id(egui::Id::new("font-menu")).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(260.0);
            ui.spacing_mut().item_spacing.y = 1.0;
            let w = ui.available_width();
            ui.label(egui::RichText::new("즐겨찾기").small().color(theme::TEXT_DIM));
            if self.favorites.is_empty() {
                ui.label(egui::RichText::new("모든 글꼴에서 ★를 눌러 넣으세요").small().color(theme::TEXT_DIM));
            }
            let mut star_toggle = None;
            for f in self.favorites.clone() {
                let (pick, st) = self.row(ui, fonts, &f, f.eq_ignore_ascii_case(current), w);
                if pick {
                    picked = Some(f.clone());
                }
                if st {
                    star_toggle = Some(f.clone());
                }
            }
            let others: Vec<String> = in_doc.iter().filter(|f| !self.is_fav(f)).cloned().collect();
            if !others.is_empty() {
                ui.add_space(6.0);
                ui.label(egui::RichText::new("이 문서에 쓰인 글꼴").small().color(theme::TEXT_DIM));
                for f in others {
                    let (pick, st) = self.row(ui, fonts, &f, f.eq_ignore_ascii_case(current), w);
                    if pick {
                        picked = Some(f.clone());
                    }
                    if st {
                        star_toggle = Some(f.clone());
                    }
                }
            }
            if let Some(f) = star_toggle {
                self.toggle_fav(&f);
            }
            ui.add_space(6.0);
            ui.separator();
            if ui.add(egui::Button::new(format!("모든 글꼴 보기… ({}개)", self.all.len())).frame(false)).clicked() {
                self.open_window();
                ui.close();
            }
            if picked.is_some() {
                ui.close();
            }
        });
        picked
    }

    /// The window with every font. Returns a font when one is clicked.
    pub fn window(&mut self, ctx: &egui::Context, fonts: &mut FontDb, current: &str) -> Option<String> {
        if !self.window {
            return None;
        }
        let mut picked = None;
        let mut open = true;
        self.hovered = None;
        egui::Window::new("글꼴 고르기").open(&mut open).collapsible(false).resizable(true).default_size([420.0, 560.0]).min_width(340.0).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("글꼴 이름 찾기 (한글·영문 이름 모두)").desired_width(ui.available_width() - 150.0));
                if self.focus_search {
                    r.request_focus();
                    self.focus_search = false;
                }
                ui.selectable_value(&mut self.only_favorites, false, format!("전체 {}", self.all.len()));
                ui.selectable_value(&mut self.only_favorites, true, format!("★ {}", self.favorites.len()));
            });
            ui.add_space(4.0);
            let q = self.query.trim().to_lowercase();
            let list: Vec<String> = self
                .all
                .iter()
                .filter(|(f, key)| (q.is_empty() || key.contains(&q)) && (!self.only_favorites || self.is_fav(f)))
                .map(|(f, _)| f.clone())
                .collect();
            let sample_h = 64.0;
            let list_h = (ui.available_height() - sample_h - 12.0).max(120.0);
            let w = ui.available_width();
            let mut star_toggle = None;
            if list.is_empty() {
                ui.allocate_ui(vec2(w, list_h), |ui| {
                    ui.label(egui::RichText::new(if self.only_favorites { "즐겨찾기한 글꼴이 없습니다. ★를 눌러 넣으세요." } else { "찾는 글꼴이 없습니다" }).color(theme::TEXT_DIM));
                    ui.allocate_space(vec2(w, (list_h - 24.0).max(0.0)));
                });
            } else {
                egui::ScrollArea::vertical().max_height(list_h).auto_shrink([false, false]).show_rows(ui, 32.0, list.len(), |ui, range| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let w = ui.available_width();
                    for f in &list[range] {
                        let (pick, st) = self.row(ui, fonts, f, f.eq_ignore_ascii_case(current), w);
                        if pick {
                            picked = Some(f.clone());
                        }
                        if st {
                            star_toggle = Some(f.clone());
                        }
                    }
                });
            }
            if let Some(f) = star_toggle {
                self.toggle_fav(&f);
            }
            // A bigger sample of the font under the mouse (or the current one).
            ui.separator();
            let show = self.hovered.clone().unwrap_or_else(|| current.to_string());
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), sample_h), Sense::hover());
            ui.painter().rect_filled(r, 6.0, Color32::WHITE);
            ui.painter().text(r.left_top() + vec2(8.0, 5.0), egui::Align2::LEFT_TOP, &show, egui::FontId::proportional(11.0), Color32::from_gray(120));
            if let Some((tex, size)) = self.preview(ctx, fonts, &show, SAMPLE, 22.0) {
                let w = size.x.min(r.width() - 16.0);
                let ir = Rect::from_min_size(pos2(r.left() + 8.0, r.bottom() - size.y - 6.0), vec2(w, size.y));
                ui.painter().image(tex.id(), ir, Rect::from_min_max(pos2(0.0, 0.0), pos2(w / size.x, 1.0)), Color32::BLACK);
            }
        });
        if picked.is_some() || !open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.window = false;
        }
        picked
    }
}

/// A five-pointed star, filled or outlined.
pub fn star(p: &egui::Painter, c: egui::Pos2, r: f32, filled: bool, color: Color32) {
    let pts: Vec<egui::Pos2> = (0..10)
        .map(|i| {
            let a = -std::f32::consts::FRAC_PI_2 + i as f32 * std::f32::consts::PI / 5.0;
            let rr = if i % 2 == 0 { r } else { r * 0.45 };
            c + vec2(a.cos(), a.sin()) * rr
        })
        .collect();
    if filled {
        // Concave, so fill the inner pentagon and the five points separately.
        let inner: Vec<egui::Pos2> = pts.iter().skip(1).step_by(2).copied().collect();
        p.add(egui::Shape::convex_polygon(inner, color, Stroke::NONE));
        for i in (0..10).step_by(2) {
            p.add(egui::Shape::convex_polygon(vec![pts[(i + 9) % 10], pts[i], pts[i + 1]], color, Stroke::NONE));
        }
    }
    p.add(egui::Shape::closed_line(pts, Stroke::new(1.2, color)));
}
