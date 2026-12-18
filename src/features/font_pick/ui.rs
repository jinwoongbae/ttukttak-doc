//! Choosing a font: a short menu of favourites (and the fonts the document
//! uses), and a window with every font, a search box, star toggles and
//! names drawn in their own typeface.

use std::collections::HashMap;

use eframe::egui::{self, Color32, Rect, Sense, Stroke, TextureHandle, Vec2, pos2, vec2};

use crate::shared::lib::fonts::{FontClass, FontDb};
use crate::entities::document::layout::Layouter;
use crate::entities::document::model::*;
use crate::entities::document::render::Renderer;
use crate::shared::ui::theme;


#[derive(Default)]
pub struct FontPicker {
    pub favorites: Vec<String>,
    all: Vec<Entry>,
    window: bool,
    query: String,
    sample: String,
    cat: Cat,
    hangul_only: bool,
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
            let (hangul, class) = fonts.meta(&f);
            Entry { name: f, key, hangul, class }
        });
        let all: Vec<Entry> = all.collect();
        let favorites = match saved {
            Some(s) => s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect(),
            None => ["맑은 고딕", "나눔고딕", "나눔명조", "바탕", "돋움", "굴림"].iter().filter(|n| all.iter().any(|e| e.name == **n)).map(|n| n.to_string()).collect(),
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

    pub fn is_open(&self) -> bool {
        self.window
    }

    pub fn open_window(&mut self) {
        self.window = true;
        self.cat = if self.favorites.is_empty() { Cat::All } else { self.cat };
        self.focus_search = true;
        self.query.clear();
    }

    /// `text` set in `font` at `size` pt, cropped to the ink, as a texture (cached).
    fn preview(&mut self, ctx: &egui::Context, fonts: &mut FontDb, font: &str, text: &str, size: f32) -> Option<(TextureHandle, Vec2)> {
        let ppp = ctx.pixels_per_point();
        // Size and screen scale both in the key; samples typed and dropped don't pile up.
        let key = (font.to_string(), text.to_string(), (size * 10.0 * ppp) as u32);
        if let Some(p) = self.previews.get(&key) {
            return p.clone();
        }
        if self.previews.len() > 800 {
            self.previews.clear();
        }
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
    pub fn combo(&mut self, ui: &mut egui::Ui, fonts: &mut FontDb, current: &str, in_doc: &[String], size: egui::Vec2) -> Option<String> {
        let mut picked = None;
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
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

    /// The big window with every font as a card. Returns a font when one is clicked.
    pub fn window(&mut self, ctx: &egui::Context, fonts: &mut FontDb, current: &str, in_doc: &[String]) -> Option<String> {
        if !self.window {
            return None;
        }
        let mut picked = None;
        let screen = ctx.content_rect();
        let size = vec2((screen.width() - 80.0).clamp(560.0, 940.0), (screen.height() - 80.0).clamp(420.0, 680.0));
        let modal = egui::Modal::new(egui::Id::new("font-window")).frame(egui::Frame::new().fill(theme::PANEL).stroke(Stroke::new(1.0, theme::BORDER)).corner_radius(12).inner_margin(16)).show(ctx, |ui| {
            ui.set_width(size.x);
            ui.set_height(size.y);
            // Header: title, search, sample text, close.
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("글꼴").size(18.0).strong().color(theme::TEXT));
                ui.add_space(12.0);
                let r = ui.add(egui::TextEdit::singleline(&mut self.query).hint_text("🔍 글꼴 이름 (한글·영문)").desired_width(220.0));
                if self.focus_search {
                    r.request_focus();
                    self.focus_search = false;
                }
                ui.add(egui::TextEdit::singleline(&mut self.sample).hint_text("견본 글자를 직접 써 보세요").desired_width(220.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, resp) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::click());
                    if resp.hovered() {
                        ui.painter().rect_filled(r, 6.0, theme::HOVER);
                    }
                    let c = r.center();
                    let k = Stroke::new(1.6, if resp.hovered() { Color32::WHITE } else { theme::TEXT_DIM });
                    ui.painter().line_segment([c - vec2(6.0, 6.0), c + vec2(6.0, 6.0)], k);
                    ui.painter().line_segment([c + vec2(-6.0, 6.0), c + vec2(6.0, -6.0)], k);
                    if resp.on_hover_text("닫기 (Esc)").clicked() {
                        close = true;
                    }
                });
            });
            ui.add_space(10.0);
            let body_h = ui.available_height() - 26.0;
            ui.horizontal_top(|ui| {
                // Sidebar: kinds of fonts.
                ui.vertical(|ui| {
                    ui.set_width(150.0);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let count = |c: Cat, me: &Self| if c == Cat::Doc { in_doc.len() } else { me.all.iter().filter(|e| me.in_cat(e, c, in_doc)).count() };
                    for (c, label) in [(Cat::Fav, "★ 즐겨찾기"), (Cat::All, "모든 글꼴"), (Cat::Doc, "이 문서의 글꼴"), (Cat::Sans, "고딕"), (Cat::Serif, "명조·바탕"), (Cat::Fancy, "손글씨·꾸밈"), (Cat::Mono, "고정폭")] {
                        let n = count(c, self);
                        let on = self.cat == c;
                        let (r, resp) = ui.allocate_exact_size(vec2(150.0, 30.0), Sense::click());
                        if on {
                            ui.painter().rect_filled(r, 6.0, theme::ACCENT_DIM);
                        } else if resp.hovered() {
                            ui.painter().rect_filled(r, 6.0, theme::HOVER);
                        }
                        let col = if on { Color32::WHITE } else { theme::TEXT };
                        ui.painter().text(r.left_center() + vec2(10.0, 0.0), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(13.5), col);
                        ui.painter().text(r.right_center() - vec2(10.0, 0.0), egui::Align2::RIGHT_CENTER, n.to_string(), egui::FontId::proportional(12.0), if on { col } else { theme::TEXT_DIM });
                        if resp.clicked() {
                            self.cat = c;
                        }
                    }
                    ui.add_space(10.0);
                    ui.checkbox(&mut self.hangul_only, "한글이 되는 글꼴만");
                });
                ui.add_space(12.0);
                // Cards.
                let right_w = ui.available_width();
                ui.vertical(|ui| {
                ui.set_width(right_w);
                let q = self.query.trim().to_lowercase();
                // Fonts the document names are listed even when this PC lacks them (shown through their stand-in).
                let list: Vec<(String, bool)> = if self.cat == Cat::Doc {
                    in_doc.iter().filter(|f| q.is_empty() || f.to_lowercase().contains(&q)).map(|f| (f.clone(), true)).collect()
                } else {
                    self.all.iter().filter(|e| (q.is_empty() || e.key.contains(&q)) && (!self.hangul_only || e.hangul) && self.in_cat(e, self.cat, in_doc)).map(|e| (e.name.clone(), e.hangul)).collect()
                };
                let avail_w = ui.available_width();
                let cols = if avail_w > 620.0 { 3 } else { 2 };
                let gap = 10.0;
                let cw = ((avail_w - 14.0 - gap * (cols as f32 - 1.0)) / cols as f32).floor();
                let ch = 92.0;
                if list.is_empty() {
                    ui.allocate_ui(vec2(avail_w, body_h), |ui| {
                        ui.add_space(40.0);
                        ui.vertical_centered(|ui| {
                            let msg = if self.cat == Cat::Fav && q.is_empty() { "아직 즐겨찾기한 글꼴이 없습니다.\n'모든 글꼴'에서 카드의 ☆를 누르면 여기와 툴바 목록에 나옵니다." } else { "맞는 글꼴이 없습니다" };
                            ui.label(egui::RichText::new(msg).color(theme::TEXT_DIM));
                        });
                        ui.allocate_space(vec2(avail_w, (ui.available_height()).max(0.0)));
                    });
                } else {
                    let rows = list.len().div_ceil(cols);
                    let mut star_toggle = None;
                    egui::ScrollArea::vertical().max_height(body_h).auto_shrink([false, false]).show_rows(ui, ch + gap, rows, |ui, range| {
                        ui.set_width(avail_w - 14.0);
                        for row in range {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for (name, hangul) in list.iter().skip(row * cols).take(cols) {
                                    let (name, hangul) = (name.clone(), *hangul);
                                    let (pick, st) = self.card(ui, fonts, &name, hangul, name.eq_ignore_ascii_case(current), vec2(cw, ch));
                                    if pick {
                                        picked = Some(name.clone());
                                    }
                                    if st {
                                        star_toggle = Some(name);
                                    }
                                }
                            });
                            ui.add_space(gap - ui.spacing().item_spacing.y);
                        }
                    });
                    if let Some(f) = star_toggle {
                        self.toggle_fav(&f);
                    }
                }
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("카드를 누르면 그 글꼴로 바뀝니다 · ☆를 누르면 툴바 목록(즐겨찾기)에 나옵니다").small().color(theme::TEXT_DIM));
            });
            close
        });
        if picked.is_some() || modal.inner || modal.should_close() {
            self.window = false;
        }
        picked
    }

    fn in_cat(&self, e: &Entry, c: Cat, in_doc: &[String]) -> bool {
        match c {
            Cat::All => true,
            Cat::Fav => self.is_fav(&e.name),
            Cat::Doc => in_doc.iter().any(|f| f.eq_ignore_ascii_case(&e.name) || e.key.lines().any(|k| k == f.to_lowercase())),
            Cat::Sans => e.class == FontClass::Sans,
            Cat::Serif => e.class == FontClass::Serif,
            Cat::Mono => e.class == FontClass::Mono,
            Cat::Fancy => e.class == FontClass::Fancy,
        }
    }

    /// One font card: name and star on top, a big sample below.
    fn card(&mut self, ui: &mut egui::Ui, fonts: &mut FontDb, name: &str, hangul: bool, current: bool, size: Vec2) -> (bool, bool) {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let star_rect = Rect::from_min_size(pos2(rect.right() - 32.0, rect.top() + 6.0), vec2(26.0, 26.0));
        let star_resp = ui.interact(star_rect, ui.scope_id().with(("card-star", name)), Sense::click());
        let p = ui.painter().clone();
        let bg = if resp.hovered() { Color32::from_rgb(50, 55, 63) } else { Color32::from_rgb(40, 44, 51) };
        p.rect_filled(rect, 10.0, bg);
        let stroke = if current { Stroke::new(2.0, theme::ACCENT) } else if resp.hovered() { Stroke::new(1.0, Color32::from_rgb(80, 88, 100)) } else { Stroke::new(1.0, theme::BORDER) };
        p.rect_stroke(rect, 10.0, stroke, egui::StrokeKind::Inside);
        // Name, and a tag for the one in use.
        let mut x = rect.left() + 12.0;
        let name_g = p.layout_no_wrap(name.to_string(), egui::FontId::proportional(12.0), if current { theme::ACCENT } else { theme::TEXT_DIM });
        let nw = name_g.size().x.min(rect.width() - 110.0);
        p.with_clip_rect(Rect::from_min_size(pos2(x, rect.top()), vec2(nw, 30.0))).galley(pos2(x, rect.top() + 10.0), name_g, Color32::WHITE);
        x += nw + 6.0;
        if current {
            let t = p.layout_no_wrap("사용 중".into(), egui::FontId::proportional(10.5), Color32::WHITE);
            let tr = Rect::from_min_size(pos2(x, rect.top() + 9.0), t.size() + vec2(10.0, 2.0));
            p.rect_filled(tr, 7.0, theme::ACCENT_DIM);
            p.galley(tr.min + vec2(5.0, 1.0), t, Color32::WHITE);
        }
        let fav = self.is_fav(name);
        if star_resp.hovered() {
            p.rect_filled(star_rect, 6.0, theme::HOVER);
        }
        star(&p, star_rect.center(), 8.0, fav, if fav { Color32::from_rgb(255, 196, 60) } else if star_resp.hovered() || resp.hovered() { theme::TEXT } else { Color32::from_gray(85) });
        let star_resp = star_resp.on_hover_text(if fav { "즐겨찾기에서 빼기" } else { "즐겨찾기에 넣기" });
        // The sample.
        let text = if !self.sample.trim().is_empty() {
            self.sample.trim().to_string()
        } else if hangul {
            "가나다라 AaBb 123".to_string()
        } else {
            "AaBbCc 0123".to_string()
        };
        if let Some((tex, ts)) = self.preview(ui.ctx(), fonts, name, &text, 22.0) {
            let maxw = rect.width() - 24.0;
            let w = ts.x.min(maxw);
            let r = Rect::from_min_size(pos2(rect.left() + 12.0, rect.bottom() - ts.y - 10.0), vec2(w, ts.y));
            p.image(tex.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(w / ts.x, 1.0)), if resp.hovered() || current { Color32::WHITE } else { theme::TEXT });
            if ts.x > maxw {
                // Fade the cut end.
                let fade = Rect::from_min_max(pos2(r.right() - 28.0, r.top()), r.right_bottom());
                let mut mesh = egui::Mesh::default();
                mesh.add_colored_rect(fade, Color32::TRANSPARENT);
                let n = mesh.vertices.len();
                mesh.vertices[n - 3].color = bg;
                mesh.vertices[n - 2].color = bg;
                p.add(mesh);
            }
        }
        (resp.clicked() && !star_resp.clicked(), star_resp.clicked())
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Cat {
    Fav,
    #[default]
    All,
    Doc,
    Sans,
    Serif,
    Mono,
    Fancy,
}

struct Entry {
    name: String,
    /// All names, lower case, one per line, for searching.
    key: String,
    hangul: bool,
    class: FontClass,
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
