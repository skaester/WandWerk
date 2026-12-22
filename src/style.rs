//! Aussehen und Bedienelemente – übernommen aus StartFolge, Gruppenrahmen und Regler nach der Design-Richtlinie von myMagic.

use crate::icons::{self, Icon};
use crate::store::ThemeChoice;
use egui::{Align, Color32, CornerRadius, FontId, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use std::path::Path;

pub fn semi() -> egui::FontFamily {
    egui::FontFamily::Name("semi".into())
}

pub fn small(t: &str) -> RichText {
    RichText::new(t).size(12.5)
}

/// Senkrechter Trennstrich in der Werkzeugleiste
/// Sprachumschalter: zwei Flaggen als Segment-Schalter. Gibt die neu gewählte Sprache zurück.
pub fn lang_switch(ui: &mut Ui, cur: crate::i18n::Lang) -> Option<crate::i18n::Lang> {
    use crate::i18n::Lang;
    let mut out = None;
    let v = ui.visuals().clone();
    egui::Frame::new()
        .fill(v.extreme_bg_color)
        .stroke(v.widgets.noninteractive.bg_stroke)
        .corner_radius(8.0)
        .inner_margin(3.0)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            // rechts nach links: zuerst Englisch, damit Deutsch links steht
            for (l, tip) in [(Lang::En, "English"), (Lang::De, "Deutsch")] {
                let (r, resp) = ui.allocate_exact_size(vec2(46.0, 30.0), Sense::click());
                let sel = l == cur;
                let p = ui.painter();
                if sel {
                    p.rect(r, 6.0, v.selection.bg_fill.gamma_multiply(0.35), Stroke::new(1.5, v.selection.bg_fill), egui::StrokeKind::Inside);
                } else if resp.hovered() {
                    p.rect_filled(r, 6.0, v.widgets.hovered.weak_bg_fill);
                }
                let f = Rect::from_center_size(r.center(), vec2(27.0, 18.0));
                match l {
                    Lang::De => flag_de(p, f),
                    Lang::En => flag_uk(p, f),
                }
                if !sel {
                    p.rect_filled(f, 2.0, v.panel_fill.gamma_multiply(0.35));
                }
                if resp.on_hover_text(tip).clicked() && !sel {
                    out = Some(l);
                }
            }
        });
    out
}

pub fn flag_de(p: &egui::Painter, r: Rect) {
    let h = r.height() / 3.0;
    for (i, c) in [Color32::from_rgb(0, 0, 0), Color32::from_rgb(221, 0, 0), Color32::from_rgb(255, 206, 0)].into_iter().enumerate() {
        let y = r.top() + h * i as f32;
        p.rect_filled(Rect::from_min_max(egui::pos2(r.left(), y), egui::pos2(r.right(), y + h)), 0.0, c);
    }
    p.rect_stroke(r, 2.0, Stroke::new(0.5, Color32::from_gray(120)), egui::StrokeKind::Inside);
}

pub fn flag_uk(p: &egui::Painter, r: Rect) {
    let blue = Color32::from_rgb(1, 33, 105);
    let red = Color32::from_rgb(200, 16, 46);
    p.with_clip_rect(r).rect_filled(r, 0.0, blue);
    let cp = p.with_clip_rect(r);
    let s = r.height() / 18.0;
    // Andreaskreuz (weiß) mit rotem Patrickskreuz
    for (a, b) in [(r.left_top(), r.right_bottom()), (r.left_bottom(), r.right_top())] {
        cp.line_segment([a, b], Stroke::new(4.0 * s, Color32::WHITE));
        cp.line_segment([a, b], Stroke::new(1.4 * s, red));
    }
    // Georgskreuz
    let c = r.center();
    cp.rect_filled(Rect::from_center_size(c, vec2(r.width(), 6.0 * s)), 0.0, Color32::WHITE);
    cp.rect_filled(Rect::from_center_size(c, vec2(6.0 * s, r.height())), 0.0, Color32::WHITE);
    cp.rect_filled(Rect::from_center_size(c, vec2(r.width(), 3.6 * s)), 0.0, red);
    cp.rect_filled(Rect::from_center_size(c, vec2(3.6 * s, r.height())), 0.0, red);
    p.rect_stroke(r, 2.0, Stroke::new(0.5, Color32::from_gray(120)), egui::StrokeKind::Inside);
}

pub fn vsep(ui: &mut Ui) {
    let (r, _) = ui.allocate_exact_size(vec2(9.0, 26.0), Sense::hover());
    ui.painter().vline(r.center().x, r.y_range(), Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
}

/// Menüeintrag mit Tastenkürzel rechts
pub fn menu_item(ui: &mut Ui, label: &str, key: &str) -> egui::Response {
    ui.add(egui::Button::new(label).shortcut_text(key))
}

pub fn badge(ui: &mut Ui, t: &str, color: Option<Color32>) {
    let fg = color.unwrap_or(ui.visuals().weak_text_color());
    let g = ui.painter().layout_no_wrap(t.to_string(), FontId::proportional(11.5), fg);
    let (r, _) = ui.allocate_exact_size(g.size() + vec2(14.0, 4.0), Sense::hover());
    let bg = match color {
        Some(c) => c.gamma_multiply(0.14),
        None => ui.visuals().faint_bg_color,
    };
    ui.painter().rect_filled(r, CornerRadius::same(9), bg);
    ui.painter().galley(r.min + vec2(7.0, 2.0), g, Color32::WHITE);
}

pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, size: f32) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let v = ui.visuals();
    if resp.hovered() {
        ui.painter().rect_filled(r, CornerRadius::same(6), v.widgets.hovered.weak_bg_fill);
    }
    let col = if !ui.is_enabled() {
        v.weak_text_color().gamma_multiply(0.6)
    } else if resp.hovered() {
        v.strong_text_color()
    } else {
        v.text_color()
    };
    icons::paint(ui.painter(), Rect::from_center_size(r.center(), Vec2::splat(16.0)), icon, col);
    resp.on_hover_text(tip)
}

pub fn text_icon_button(ui: &mut Ui, icon: Icon, label: &str, primary: bool) -> egui::Response {
    let font = FontId::new(14.0, if primary { semi() } else { egui::FontFamily::Proportional });
    let v = ui.visuals().clone();
    let fg = if primary { if v.dark_mode { Color32::from_rgb(0, 38, 66) } else { Color32::WHITE } } else { v.text_color() };
    let g = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let size = vec2(g.size().x + 46.0, 36.0);
    let (r, resp) = ui.allocate_exact_size(size, Sense::click());
    let (fill, stroke) = if primary {
        (if resp.hovered() { blend(accent(ui), Color32::WHITE, 0.1) } else { accent(ui) }, Stroke::NONE)
    } else {
        (if resp.hovered() { v.widgets.hovered.weak_bg_fill } else { surface(ui) }, Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color))
    };
    ui.painter().rect(r, CornerRadius::same(6), fill, stroke, StrokeKind::Inside);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 21.0, r.center().y), Vec2::splat(15.0)), icon, fg);
    ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, fg);
    resp
}

/// Aktionsknopf mit eigener Füllfarbe; `fill = None` zeichnet ihn grau und deaktiviert (nicht klickbar).
/// Für die Fußzeilen „Verwerfen“ (rot) / „Übernehmen“ (blau), die grau sind, solange nichts geändert wurde.
pub fn action_button(ui: &mut Ui, icon: Icon, label: &str, fill: Option<Color32>) -> egui::Response {
    let v = ui.visuals().clone();
    let on = fill.is_some();
    let fg = match fill {
        Some(c) if c.r() as u32 + c.g() as u32 + c.b() as u32 > 360 && !v.dark_mode => Color32::WHITE,
        Some(_) => Color32::WHITE,
        None => v.weak_text_color(),
    };
    let font = FontId::new(14.0, if on { semi() } else { egui::FontFamily::Proportional });
    let g = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let size = vec2(g.size().x + 46.0, 36.0);
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (r, resp) = ui.allocate_exact_size(size, sense);
    let (bg, stroke) = match fill {
        Some(c) => (if resp.hovered() { blend(c, Color32::WHITE, 0.12) } else { c }, Stroke::NONE),
        None => (surface(ui), Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color)),
    };
    ui.painter().rect(r, CornerRadius::same(6), bg, stroke, StrokeKind::Inside);
    icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 21.0, r.center().y), Vec2::splat(15.0)), icon, fg);
    ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, fg);
    resp
}

pub fn accent(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(0x4c, 0xc2, 0xff) } else { Color32::from_rgb(0x00, 0x5f, 0xb8) }
}

pub fn surface(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode { Color32::from_rgb(0x2d, 0x2d, 0x2d) } else { Color32::WHITE }
}

pub fn ok_color(dark: bool) -> Color32 {
    if dark { Color32::from_rgb(0x6c, 0xcb, 0x5f) } else { Color32::from_rgb(0x0f, 0x7b, 0x0f) }
}

pub fn err_color(dark: bool) -> Color32 {
    if dark { Color32::from_rgb(0xff, 0x99, 0xa4) } else { Color32::from_rgb(0xc4, 0x2b, 0x1c) }
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn apply_theme(ctx: &egui::Context, t: ThemeChoice) {
    ctx.set_theme(match t {
        ThemeChoice::System => egui::ThemePreference::System,
        ThemeChoice::Light => egui::ThemePreference::Light,
        ThemeChoice::Dark => egui::ThemePreference::Dark,
    });
}

pub fn setup_style(ctx: &egui::Context) {
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        ctx.style_mut_of(theme, |s| {
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(8.0, 6.0);
            s.spacing.button_padding = vec2(12.0, 6.0);
            s.spacing.interact_size.y = 30.0;
            let v = &mut s.visuals;
            let acc = if dark { Color32::from_rgb(0x4c, 0xc2, 0xff) } else { Color32::from_rgb(0x00, 0x5f, 0xb8) };
            if dark {
                v.panel_fill = Color32::from_rgb(0x20, 0x20, 0x20);
                v.window_fill = Color32::from_rgb(0x27, 0x27, 0x27);
                v.extreme_bg_color = Color32::from_rgb(0x1c, 0x1c, 0x1c);
                v.faint_bg_color = Color32::from_rgb(0x3a, 0x3a, 0x3a);
                v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(0x3d, 0x3d, 0x3d);
            } else {
                v.panel_fill = Color32::from_rgb(0xf3, 0xf3, 0xf3);
                v.window_fill = Color32::from_rgb(0xfa, 0xfa, 0xfa);
                v.extreme_bg_color = Color32::WHITE;
                v.faint_bg_color = Color32::from_rgb(0xee, 0xee, 0xee);
                v.widgets.noninteractive.bg_stroke.color = Color32::from_rgb(0xe1, 0xe1, 0xe1);
            }
            v.selection.bg_fill = acc.gamma_multiply(0.35);
            v.selection.stroke.color = acc;
            v.hyperlink_color = acc;
            for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
                w.corner_radius = CornerRadius::same(5);
            }
            v.window_corner_radius = CornerRadius::same(10);
            v.menu_corner_radius = CornerRadius::same(8);
        });
    }
}

/// Segoe UI von Windows verwenden, falls vorhanden; sonst die eingebauten Schriften.
pub fn load_system_fonts(ctx: &egui::Context) {
    let mut defs = egui::FontDefinitions::default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    let load = |f: &str| std::fs::read(Path::new(&windir).join("Fonts").join(f)).ok();
    let mut semi_fam = vec![];
    if let Some(d) = load("segoeui.ttf") {
        defs.font_data.insert("segoe".into(), egui::FontData::from_owned(d).into());
        defs.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe".into());
    }
    if let Some(d) = load("seguisb.ttf") {
        defs.font_data.insert("segoe-sb".into(), egui::FontData::from_owned(d).into());
        semi_fam.push("segoe-sb".to_string());
    }
    if let Some(d) = load("consola.ttf") {
        defs.font_data.insert("consolas".into(), egui::FontData::from_owned(d).into());
        defs.families.entry(egui::FontFamily::Monospace).or_default().insert(0, "consolas".into());
    }
    let prop = defs.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    semi_fam.extend(prop);
    defs.families.insert(egui::FontFamily::Name("semi".into()), semi_fam);
    ctx.set_fonts(defs);
}

/// Gruppenrahmen mit Titel im oberen Rand
pub fn group<R>(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.add_space(8.0);
    let v = ui.visuals().clone();
    let r = egui::Frame::new()
        .fill(surface(ui))
        .stroke(Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color))
        .corner_radius(6.0)
        .inner_margin(Margin { left: 12, right: 12, top: 15, bottom: 11 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let g = ui.painter().layout_no_wrap(title.to_string(), FontId::proportional(13.0), v.text_color());
    let pos = r.response.rect.left_top() + vec2(12.0, -g.size().y / 2.0);
    let back = Rect::from_min_size(pos - vec2(5.0, 0.0), g.size() + vec2(10.0, 0.0));
    ui.painter().rect_filled(back, 3.0, v.window_fill);
    ui.painter().galley(pos, g, v.text_color());
    ui.add_space(4.0);
    r.inner
}

/// Moderner Schieberegler: dünne Schiene, blau gefüllter Teil links, runder weißer Knopf mit Schatten.
pub fn modern_slider(ui: &mut Ui, v: &mut f32, range: std::ops::RangeInclusive<f32>, log: bool) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let acc = accent(ui);
    let r = 9.0; // Radius des Knopfs
    let (rect, mut resp) = ui.allocate_exact_size(vec2(ui.spacing().slider_width, 2.0 * r + 4.0), Sense::click_and_drag());
    let (min, max) = (*range.start(), *range.end());
    let lmin = min.max(1e-4).ln();
    let lmax = max.max(1e-4).ln();
    let to_frac = |val: f32| {
        let f = if log { (val.max(1e-4).ln() - lmin) / (lmax - lmin) } else { (val - min) / (max - min) };
        f.clamp(0.0, 1.0)
    };
    let from_frac = |f: f32| if log { (lmin + f * (lmax - lmin)).exp() } else { min + f * (max - min) };
    let (x0, x1, cy) = (rect.left() + r, rect.right() - r, rect.center().y);
    // Bedienung: Klicken oder Ziehen setzt den Wert anhand der Mausposition
    if (resp.clicked() || resp.dragged())
        && let Some(p) = resp.interact_pointer_pos()
    {
        let f = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        let nv = from_frac(f).clamp(min, max);
        if (nv - *v).abs() > f32::EPSILON {
            *v = nv;
            resp.mark_changed();
        }
    }
    let cx = x0 + to_frac(*v) * (x1 - x0);
    let painter = ui.painter();
    // Schiene (grau) über die ganze Breite
    let rail_h = 4.0;
    let rail = Rect::from_min_max(pos2(rect.left(), cy - rail_h / 2.0), pos2(rect.right(), cy + rail_h / 2.0));
    let grey = if dark { Color32::from_rgb(0x55, 0x55, 0x55) } else { Color32::from_rgb(0xcf, 0xcf, 0xcf) };
    painter.rect_filled(rail, rail_h / 2.0, grey);
    // Gefüllter Teil links bis zum Knopf (blau)
    let fill = Rect::from_min_max(pos2(rect.left(), cy - rail_h / 2.0), pos2(cx, cy + rail_h / 2.0));
    painter.rect_filled(fill, rail_h / 2.0, acc);
    // Weicher Schatten unter dem Knopf
    painter.circle_filled(pos2(cx, cy + 1.0), r + 0.5, Color32::from_black_alpha(if dark { 90 } else { 40 }));
    // Knopf: weiß, dünner Rand; beim Überfahren/Ziehen blauer Rand
    let active = resp.hovered() || resp.dragged();
    let border = if active { acc } else if dark { Color32::from_rgb(0x8a, 0x8a, 0x8a) } else { Color32::from_rgb(0xbd, 0xbd, 0xbd) };
    painter.circle(pos2(cx, cy), r, Color32::WHITE, Stroke::new(if active { 2.0 } else { 1.0 }, border));
    // Beim Ziehen ein kleiner blauer Kern als Rückmeldung
    if resp.dragged() {
        painter.circle_filled(pos2(cx, cy), r * 0.45, acc);
    }
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// Regler mit Beschriftung, Wertfeld und Zurücksetzen-Knopf
pub fn slider(ui: &mut Ui, label: &str, v: &mut f32, range: std::ops::RangeInclusive<f32>, default: f32, log: bool) {
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(vec2(72.0, 26.0), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(72.0);
            ui.label(label);
        });
        ui.spacing_mut().slider_width = (ui.available_width() - 108.0).max(40.0);
        modern_slider(ui, v, range.clone(), log);
        ui.add_sized([58.0, 24.0], egui::DragValue::new(v).range(range).speed(0.5).fixed_decimals(0).suffix(" %"));
        if icon_button(ui, Icon::Reset, t!("Zurücksetzen", "Reset"), 24.0).clicked() {
            *v = default;
        }
    });
}

/// Auswahlliste mit Beschriftung darüber
pub fn combo<T: PartialEq + Copy>(ui: &mut Ui, label: &str, v: &mut T, all: &[T], name: impl Fn(T) -> &'static str) {
    if !label.is_empty() {
        ui.label(small(label).weak());
    }
    egui::ComboBox::from_id_salt(label).selected_text(name(*v)).width(ui.available_width() - 8.0).show_ui(ui, |ui| {
        for &o in all {
            ui.selectable_value(v, o, name(o));
        }
    });
}

pub fn hint(ui: &mut Ui, t: &str) {
    ui.add(egui::Label::new(small(t).weak()).wrap());
}

/// Farbwähler als Farbfeld; beim Klick öffnet sich eine Auswahl mit „Übernehmen“ (✓) und „Verwerfen“ (✗).
/// Die Farbe wird live geändert; „Verwerfen“ stellt den Stand beim Öffnen wieder her.
/// Wird an mehreren Stellen genutzt (Rahmen, Tönung, Farbfläche, Hintergrund, Zonen-Linien).
pub fn color_button(ui: &mut Ui, id_src: impl std::hash::Hash, col: &mut [u8; 3]) {
    let v = ui.visuals().clone();
    let (r, resp) = ui.allocate_exact_size(vec2(34.0, 22.0), Sense::click());
    let c = Color32::from_rgb(col[0], col[1], col[2]);
    ui.painter().rect(r, CornerRadius::same(5), c, Stroke::new(1.0, v.widgets.inactive.fg_stroke.color), StrokeKind::Inside);
    let _ = &id_src;
    let bak_id = resp.id.with("farbe-sicherung");
    if resp.clicked() {
        ui.data_mut(|d| d.insert_temp(bak_id, *col));
    }
    egui::Popup::menu(&resp).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.spacing_mut().interact_size.y = 16.0;
        // Breite der beiden Schalter (Label + Symbol + Abstand); das Farbfeld bekommt genau diese Breite
        let btn = |s: &str| ui.painter().layout_no_wrap(s.to_string(), FontId::new(14.0, semi()), Color32::WHITE).size().x + 46.0;
        let width = btn(crate::t!("Übernehmen", "Apply")) + btn(crate::t!("Verwerfen", "Discard")) + ui.spacing().item_spacing.x;
        ui.set_min_width(width);
        ui.spacing_mut().slider_width = width;
        let mut c32 = Color32::from_rgb(col[0], col[1], col[2]);
        egui::color_picker::color_picker_color32(ui, &mut c32, egui::color_picker::Alpha::Opaque);
        *col = [c32.r(), c32.g(), c32.b()];
        ui.add_space(4.0);
        ui.separator();
        ui.horizontal(|ui| {
            if text_icon_button(ui, Icon::Check, crate::t!("Übernehmen", "Apply"), true).clicked() {
                ui.close();
            }
            if text_icon_button(ui, Icon::Close, crate::t!("Verwerfen", "Discard"), false).clicked() {
                if let Some(b) = ui.data(|d| d.get_temp::<[u8; 3]>(bak_id)) {
                    *col = b;
                }
                ui.close();
            }
        });
    });
}
