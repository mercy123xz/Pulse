//! Reusable, custom-drawn UI pieces (buttons, artwork, sliders, track rows...).

use crate::i18n::tr;
use crate::deezer::Track;
use crate::theme::{self, *};
use egui::{
    Align2, Color32, CornerRadius, FontId, Key, Modifiers, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, WidgetInfo, WidgetType, pos2,
    vec2,
};
use egui_phosphor::regular as icon;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Text helpers
// ---------------------------------------------------------------------------

/// Lays out one line of text, cutting it off with "…" if it is wider than `max_w`.
pub fn one_line(ui: &Ui, text: &str, font: FontId, color: Color32, max_w: f32) -> Arc<egui::Galley> {
    #[cfg(windows)]
    theme::ensure_script_font(ui.ctx(), text);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(1.0));
    ui.painter().layout_job(job)
}

/// Draws one truncated line and returns its rect.
pub fn paint_line(ui: &Ui, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> Rect {
    let g = one_line(ui, text, font, color, max_w);
    let rect = Rect::from_min_size(pos, g.size());
    ui.painter().galley(pos, g, color);
    rect
}

pub fn fmt_duration(secs: u32) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

pub fn fmt_count(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}K", n as f64 / 1e3).replace(".0K", "K"),
        _ => format!("{:.1}M", n as f64 / 1e6).replace(".0M", "M"),
    }
}

// ---------------------------------------------------------------------------
// Artwork
// ---------------------------------------------------------------------------

/// Stands in for a picture URL: draws the Liked Songs heart art.
pub const LIKED_ART: &str = "pulse://liked";

/// Playlists without custom artwork can be recognized by more than just their
/// first track. Borrow artwork from the first few songs without composing a bitmap.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PlaylistCover<'a> {
    Single(&'a str),
    Mosaic([&'a str; 4]),
}

impl<'a> PlaylistCover<'a> {
    pub fn choose(custom: Option<&'a str>, tracks: &'a [Track], single: bool) -> Option<Self> {
        if let Some(url) = custom { return Some(Self::Single(url)); }
        if single {
            return tracks.iter().find_map(Track::art_big).map(Self::Single);
        }
        let mut covers = [""; 4];
        let mut count = 0;
        for url in tracks.iter().take(24).filter_map(Track::art_big) {
            if !covers[..count].contains(&url) {
                covers[count] = url;
                count += 1;
                if count == 4 { return Some(Self::Mosaic(covers)); }
            }
        }
        (count > 0).then_some(Self::Single(covers[0]))
    }

    pub fn paint(self, ui: &Ui, rect: Rect, radius: CornerRadius) {
        if !ui.is_rect_visible(rect) { return; }
        match self {
            Self::Single(url) => artwork(ui, rect, Some(url), radius),
            Self::Mosaic(urls) => {
                let size = rect.size() / 2.0;
                for (i, url) in urls.into_iter().enumerate() {
                    let mut corners = CornerRadius::ZERO;
                    match i {
                        0 => corners.nw = radius.nw,
                        1 => corners.ne = radius.ne,
                        2 => corners.sw = radius.sw,
                        _ => corners.se = radius.se,
                    }
                    let min = rect.min + vec2((i % 2) as f32 * size.x, (i / 2) as f32 * size.y);
                    artwork(ui, Rect::from_min_size(min, size), Some(url), corners);
                }
            }
        }
    }
}

/// Draws album art from a URL into `rect` (only if visible, so off-screen
/// images aren't downloaded). Shows a placeholder until it loads.
pub fn artwork(ui: &Ui, rect: Rect, url: Option<&str>, radius: CornerRadius) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    if url == Some(LIKED_ART) {
        liked_art(ui, rect, radius);
        return;
    }
    ui.painter().rect_filled(rect, radius, pal().surface_active);
    paint_icon(ui.painter(), rect.center(), icon::MUSIC_NOTES, regular(rect.height() * 0.38), pal().text_faint);
    if let Some(url) = url {
        let url = &*crate::artcache::sized(url, rect.width().max(rect.height()) * ui.ctx().pixels_per_point());
        crate::artcache::drawn(url);
        let mut img = egui::Image::new(url).corner_radius(radius).show_loading_spinner(false);
        // YouTube video pictures are wide: show their middle square instead of squashing them.
        if url.contains("i.ytimg.com/") {
            let uv = if url.contains("hqdefault") {
                // 4:3 with black bars above and below the 16:9 picture.
                Rect::from_min_max(pos2(0.21875, 0.125), pos2(0.78125, 0.875))
            } else {
                Rect::from_min_max(pos2(0.21875, 0.0), pos2(0.78125, 1.0))
            };
            img = img.uv(uv);
        }
        paint_loaded(ui, img, rect, url);
    }
}

/// Paints a picture once it's there, fading it in over the placeholder the first time
/// (it used to pop in). One that couldn't be downloaded (offline, a dead link) leaves the
/// placeholder underneath, instead of egui's red "failed" mark.
fn paint_loaded(ui: &Ui, img: egui::Image, rect: Rect, url: &str) {
    if img.load_for_size(ui.ctx(), rect.size()).is_ok() {
        let shown = crate::theme::appear(ui.ctx(), egui::Id::new(("art_in", url)), 0.22);
        let img = if shown < 1.0 { img.tint(Color32::from_white_alpha((shown * 255.0) as u8)) } else { img };
        img.paint_at(ui, rect);
    }
}

/// Five bars from the Pulse mark, drawn at the display's resolution.
pub const MARK_HEIGHTS: [f32; 5] = [0.34, 0.68, 1.0, 0.54, 0.26];

pub fn pulse_mark(p: &egui::Painter, center: Pos2, size: f32, ink: Color32) {
    for (i, ratio) in MARK_HEIGHTS.into_iter().enumerate() {
        let c = center + vec2((i as f32 - 2.0) * size * 0.22, 0.0);
        p.rect_filled(Rect::from_center_size(c, vec2(size * 0.135, ratio * size)), CornerRadius::same(3), ink);
    }
}

fn liked_art(ui: &Ui, rect: Rect, radius: CornerRadius) {
    ui.painter().rect_filled(rect, radius, pal().surface_hover);
    paint_icon(ui.painter(), rect.center(), icon::HEART, filled_icon(rect.height() * 0.48), pal().accent_soft);
}

/// Like `artwork`, but fills `rect` without stretching: a square picture is cropped
/// to the rect's shape. `focus_y` (0 = top, 1 = bottom) picks which band to keep.
pub fn artwork_cover(ui: &Ui, rect: Rect, url: Option<&str>, radius: CornerRadius, focus_y: f32) {
    if !ui.is_rect_visible(rect) {
        return;
    }
    ui.painter().rect_filled(rect, radius, pal().surface_active);
    let Some(url) = url else { return };
    let aspect = rect.width() / rect.height().max(1.0);
    // Deezer's artist and cover pictures are square.
    let uv = if aspect >= 1.0 {
        let h = 1.0 / aspect;
        let top = ((1.0 - h) * focus_y).clamp(0.0, 1.0 - h);
        Rect::from_min_max(pos2(0.0, top), pos2(1.0, top + h))
    } else {
        let w = aspect;
        let left = (1.0 - w) / 2.0;
        Rect::from_min_max(pos2(left, 0.0), pos2(left + w, 1.0))
    };
    crate::artcache::drawn(url);
    paint_loaded(ui, egui::Image::new(url).uv(uv).corner_radius(radius).show_loading_spinner(false), rect, url);
}

pub fn vgradient(ui: &Ui, rect: Rect, top: Color32, bottom: Color32) {
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    ui.painter().add(egui::Shape::mesh(mesh));
}

// ---------------------------------------------------------------------------
// Buttons
// ---------------------------------------------------------------------------

/// Gives a custom-drawn widget a screen-reader name and a visible keyboard-focus ring.
/// (egui only gives keyboard focus via Tab, so the ring never shows on mouse clicks.)
/// `label` is a closure so the text is only built when egui actually asks for it
/// (screen reader running, or focus just changed), not on every repaint.
pub fn a11y(ui: &Ui, resp: &Response, kind: WidgetType, label: impl Fn() -> String) {
    resp.widget_info(|| WidgetInfo::labeled(kind, ui.is_enabled(), label()));
    focus_ring(ui, resp);
}

/// Draws the focus ring, and scrolls a widget into view when Tab moves focus to it
/// (egui only does that on its own when a screen reader asks).
pub fn focus_ring(ui: &Ui, resp: &Response) {
    if resp.gained_focus() {
        resp.scroll_to_me(None);
    }
    if resp.has_focus() {
        let r = CornerRadius::same((resp.rect.height() / 2.0).min(10.0) as u8);
        ui.painter().rect_stroke(resp.rect.expand(2.0), r, Stroke::new(2.0, pal().accent_soft), egui::StrokeKind::Outside);
    }
}

/// A small rounded button with an icon and a short label ("Settings", "Light").
pub fn labeled_button(ui: &mut Ui, glyph: &str, label: &str, active: bool) -> Response {
    let font = med(13.0);
    let g = one_line(ui, label, font, pal().text, 180.0);
    let w = 12.0 + 16.0 + 6.0 + g.size().x + 12.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, metrics::CONTROL), Sense::click());
    a11y(ui, &resp, WidgetType::Button, || label.to_owned());
    let hovered = resp.hot();
    let fill = if active { pal().surface_active } else if hovered { pal().surface_hover } else { Color32::TRANSPARENT };
    ui.painter().rect_filled(rect, control_radius(), fill);
    let col = if active { pal().accent_soft } else if hovered { pal().text } else { pal().text_muted };
    let text_col = if active || hovered { pal().text } else { pal().text_muted };
    paint_icon(ui.painter(), pos2(rect.left() + 20.0, rect.center().y), glyph, regular(16.0), col);
    ui.painter().galley(pos2(rect.left() + 34.0, rect.center().y - g.size().y / 2.0), g, text_col);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn icon_button(ui: &mut Ui, glyph: &str, size: f32, color: Color32, tip: &str) -> Response {
    icon_button_impl(ui, glyph, size, color, tip, None)
}

/// An icon button that is switched on or off (shuffle, repeat). `name` is the
/// screen-reader name; the on/off state is announced separately.
pub fn icon_toggle(ui: &mut Ui, glyph: &str, size: f32, color: Color32, tip: &str, name: &str, on: bool) -> Response {
    icon_button_impl(ui, glyph, size, color, tip, Some((name, on)))
}

fn icon_button_impl(ui: &mut Ui, glyph: &str, size: f32, color: Color32, tip: &str, toggle: Option<(&str, bool)>) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat((size + 12.0).max(metrics::ICON_TARGET)), Sense::click());
    match toggle {
        Some((name, on)) => resp_selected(ui, &resp, on, name),
        None => a11y(ui, &resp, WidgetType::Button, || tip.to_owned()),
    }
    let hovered = resp.hot();
    if hovered {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, pal().surface_hover);
    }
    let c = if hovered && color == pal().text_muted { pal().text } else { color };
    paint_icon(ui.painter(), rect.center(), glyph, regular(size), c);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if tip.is_empty() { resp } else { resp.on_hover_text(tip) }
}

/// The hit area stays large when the track itself is compact.
pub fn toggle_switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (hit, mut resp) = ui.allocate_exact_size(vec2(40.0, 32.0), Sense::click());
    let rect = Rect::from_center_size(hit.center(), vec2(36.0, 20.0));
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, label));
    focus_ring(ui, &resp);
    if ui.is_rect_visible(rect) {
        let ctx = ui.ctx();
        let t = ctx.animate_bool_with_time(resp.id, *on, motion(0.12));
        let p = ui.painter();
        let on_color = pal().accent_soft;
        let edge = if resp.hot() { pal().text } else { pal().text_faint };
        let stroke = Stroke::new(1.5, edge.lerp_to_gamma(on_color, t));
        p.rect(rect, CornerRadius::same(10), on_color.gamma_multiply(t), stroke, egui::StrokeKind::Inside);
        let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, t);
        let knob = pos2(x, rect.center().y);
        p.circle_filled(knob, 6.5, edge.lerp_to_gamma(pal().bg, t));
        if *on {
            paint_icon(p, knob, icon::CHECK, regular(10.0), on_color);
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn active_dot(ui: &Ui, resp: &Response) {
    ui.painter().circle_filled(pos2(resp.rect.center().x, resp.rect.bottom() - 1.0), 2.0, pal().accent_soft);
}

/// Liked, search and settings are sections of a single view. A baseline
/// distinguishes these from commands and from independent toggle buttons.
pub fn tab(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let color = if selected { pal().text } else { pal().text_muted };
    let text = one_line(ui, label, semi(metrics::BODY), color, ui.available_width().max(160.0));
    let (rect, resp) = ui.allocate_exact_size(vec2(text.size().x.max(metrics::ICON_TARGET), metrics::CONTROL), Sense::click());
    resp_selected(ui, &resp, selected, label);
    ui.painter().galley(rect.center() - text.size() * 0.5, text, color);
    if selected || resp.hot() {
        let ink = if selected { pal().accent_soft } else { pal().text_muted };
        ui.painter().line_segment([rect.left_bottom(), rect.right_bottom()], Stroke::new(2.0, ink));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Page transport keeps its label and state visible, including while paused.
pub fn play_action(ui: &mut Ui, playing: bool, resume: bool) -> Response {
    let label = tr(if playing { "Pause" } else if resume { "Resume" } else { "Play" });
    let (bg, fg) = play_colors();
    let text = one_line(ui, label, semi(metrics::BODY), fg, 120.0);
    let size = vec2(text.size().x + 52.0, metrics::CONTROL);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    a11y(ui, &resp, WidgetType::Button, || label.to_owned());
    let fill = if resp.hot() { bg.lerp_to_gamma(fg, 0.12) } else { bg };
    let border = parts().play_button.border.unwrap_or(Stroke::NONE);
    ui.painter().rect(rect, control_radius(), fill, border, egui::StrokeKind::Inside);
    let glyph = if playing { icon::PAUSE } else { icon::PLAY };
    paint_icon(ui.painter(), pos2(rect.left() + 21.0, rect.center().y), glyph, filled_icon(16.0), fg);
    ui.painter().galley(pos2(rect.left() + 36.0, rect.center().y - text.size().y / 2.0), text, fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A single choice in a small group (e.g. "This week" / "This month").
pub fn pill(ui: &mut Ui, label: &str, selected: bool) -> Response {
    let label = tr(label);
    let probe = ui.painter().layout_no_wrap(label.to_owned(), med(13.0), pal().text);
    let size = vec2(probe.size().x + 28.0, 32.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Button, true, selected, label));
    focus_ring(ui, &resp);
    let (fill, fg) = if selected {
        (pal().text, pal().bg)
    } else if resp.hot() {
        (pal().surface_active, pal().text)
    } else {
        (pal().surface_hover, pal().text)
    };
    ui.painter().rect_filled(rect, control_radius(), fill);
    paint_icon(ui.painter(), rect.center(), label, med(13.0), fg);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Outline button with icon + label ("Shuffle", "See all", ...).
pub fn ghost_button(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    let label = tr(label);
    let g = ui.painter().layout_no_wrap(label.to_owned(), med(13.0), pal().text);
    let icon_w = if glyph.is_empty() { 0.0 } else { 22.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + icon_w + 28.0, metrics::CONTROL), Sense::click());
    a11y(ui, &resp, WidgetType::Button, || label.to_owned());
    focus_ring(ui, &resp);
    let hovered = resp.hot();
    let stroke = Stroke::new(1.0, if hovered { pal().text_muted } else { control_edge() });
    let fill = if hovered { pal().surface_hover } else { Color32::TRANSPARENT };
    ui.painter().rect(rect, control_radius(), fill, stroke, egui::StrokeKind::Inside);
    // The icon is drawn on its own so it's centered by its drawing, like every other icon.
    let left = rect.left() + 14.0;
    if !glyph.is_empty() {
        paint_icon(ui.painter(), pos2(left + 8.0, rect.center().y), glyph, regular(15.0), pal().text);
    }
    ui.painter().galley(pos2(left + icon_w, rect.center().y - g.size().y / 2.0), g, pal().text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A full-width alternative sign-in method.
pub fn icon_pill(ui: &mut Ui, glyph: &str, label: &str) -> Response {
    let label = tr(label);
    let g = one_line(ui, label, med(metrics::BODY), pal().text, ui.available_width() - 52.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), metrics::CONTROL), Sense::click());
    a11y(ui, &resp, WidgetType::Button, || label.to_owned());
    let fill = if resp.hot() { pal().surface_hover } else { pal().surface };
    ui.painter().rect(rect, control_radius(), fill, Stroke::new(1.0, control_edge()), egui::StrokeKind::Inside);
    let left = rect.center().x - (g.size().x + 28.0) / 2.0;
    paint_icon(ui.painter(), pos2(left + 10.0, rect.center().y), glyph, filled_icon(20.0), pal().text);
    ui.painter().galley(pos2(left + 28.0, rect.center().y - g.size().y / 2.0), g, pal().text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A text "link" (e.g. artist name) that underlines on hover.
/// The song's artists as links: "Main, Featured 1, Featured 2". Returns the main
/// artist's link and, if a featured artist was clicked, that artist's id.
pub fn artist_links(ui: &Ui, id: egui::Id, pos: Pos2, t: &Track, font: FontId, color: Color32, max_w: f32) -> (Response, Option<crate::deezer::ArtistRef>) {
    let main = link_text(ui, id.with("artist"), pos, &t.artist.name, font.clone(), color, max_w);
    let mut x = main.rect.right();
    let mut clicked = None;
    for (k, a) in t.featured.iter().enumerate() {
        let room = pos.x + max_w - x;
        if room < 30.0 {
            break;
        }
        let comma = ui.painter().text(pos2(x, pos.y), Align2::LEFT_TOP, ", ", font.clone(), color);
        x = comma.right();
        let r = link_text(ui, id.with(("feat", k)), pos2(x, pos.y), &a.name, font.clone(), color, pos.x + max_w - x);
        x = r.rect.right();
        if r.clicked() {
            clicked = Some(a.clone());
        }
    }
    (main, clicked)
}

pub fn link_text(ui: &Ui, rect_id: egui::Id, pos: Pos2, text: &str, font: FontId, color: Color32, max_w: f32) -> Response {
    let g = one_line(ui, text, font, color, max_w);
    let rect = Rect::from_min_size(pos, g.size());
    let resp = ui.interact(rect, rect_id, Sense::click());
    a11y(ui, &resp, WidgetType::Link, || text.to_owned());
    let col = if resp.hot() { pal().text } else { color };
    ui.painter().galley_with_override_text_color(pos, g, col);
    if resp.hot() {
        ui.painter().hline(rect.x_range(), rect.bottom() - 1.0, Stroke::new(1.0, col));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// Sliders
// ---------------------------------------------------------------------------

/// A thin, modern slider. `value` and `buffered` are 0..=1.
/// Returns (response, value while dragging / clicked value).
/// When focused with Tab, ←/→ move it by 5% and mark the response as changed.
pub fn slim_slider(ui: &mut Ui, width: f32, value: f32, buffered: Option<f32>, label: &str) -> (Response, Option<f32>) {
    let (_, mut resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    resp.widget_info(|| WidgetInfo::slider(ui.is_enabled(), (value * 100.0).round() as f64, tr(label)));
    focus_ring(ui, &resp);
    let (track, hot) = slider_track(&resp);
    let r = CornerRadius::same(3);

    let mut new_val = None;
    if let Some(p) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked() || resp.drag_stopped())
    {
        new_val = Some(((p.x - track.left()) / track.width()).clamp(0.0, 1.0));
    }
    if resp.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() })
        });
        let step = ui.input(|i| i.key_pressed(Key::ArrowRight) as i32 - i.key_pressed(Key::ArrowLeft) as i32);
        if step != 0 {
            new_val = Some((value + step as f32 * 0.05).clamp(0.0, 1.0));
            resp.mark_changed();
        }
    }
    let shown = new_val.unwrap_or(value).clamp(0.0, 1.0);

    let p = ui.painter();
    p.rect_filled(track, r, control_edge());
    if let Some(b) = buffered {
        let mut br = track;
        br.set_right(track.left() + track.width() * b.clamp(0.0, 1.0));
        p.rect_filled(br, r, pal().text_faint);
    }
    let mut fill = track;
    fill.set_right(track.left() + track.width() * shown);
    let filled = if hot || label == "Seek" { pal().accent_soft } else { pal().text };
    p.rect_filled(fill, r, filled);
    if hot {
        slider_knob(p, track, fill.right());
    }
    (resp.on_hover_cursor(egui::CursorIcon::PointingHand), new_val)
}

/// A `slim_slider`'s bar, and whether it is raised (pointed at, dragged or focused).
pub fn slider_track(resp: &Response) -> (Rect, bool) {
    let hot = resp.hot() || resp.dragged() || resp.has_focus();
    (Rect::from_center_size(resp.rect.center(), vec2(resp.rect.width(), if hot { 5.0 } else { 4.0 })), hot)
}

/// The round handle a raised `slim_slider` shows where its value is.
pub fn slider_knob(p: &egui::Painter, track: Rect, x: f32) {
    p.circle_filled(pos2(x, track.center().y), 6.5, pal().text);
}

// ---------------------------------------------------------------------------
// Cards (playlists, artists)
// ---------------------------------------------------------------------------

pub struct CardInfo<'a> {
    pub id: egui::Id,
    pub art: Option<&'a str>,
    pub title: &'a str,
    pub subtitle: String,
    pub round: bool,
}

pub enum CardClick {
    None,
    Open,
    Play,
    /// The pointer has rested on the card: a good moment to load its page ahead.
    Preview,
}

/// True once when the pointer has rested on something for a quarter second.
pub fn hover_intent(ui: &Ui, id: egui::Id, hovered: bool) -> bool {
    let key = id.with("hover_intent");
    if !hovered {
        ui.data_mut(|d| d.remove::<f64>(key));
        return false;
    }
    let now = ui.input(|i| i.time);
    match ui.data(|d| d.get_temp::<f64>(key)) {
        None => {
            ui.data_mut(|d| d.insert_temp(key, now));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(260));
            false
        }
        // Negative: already reported for this hover.
        Some(start) if start >= 0.0 && now - start >= 0.25 => {
            ui.data_mut(|d| d.insert_temp(key, -1.0));
            true
        }
        _ => false,
    }
}

/// A readable fallback for artists without a picture.
pub fn artist_monogram(ui: &Ui, rect: Rect, name: &str, radius: CornerRadius) {
    ui.painter().rect_filled(rect, radius, pal().surface_active.lerp_to_gamma(pal().accent, 0.18));
    let initial = name.chars().find(|c| c.is_alphanumeric()).unwrap_or('?').to_uppercase().to_string();
    paint_icon(ui.painter(), rect.center(), &initial, heavy(rect.height() * 0.42), pal().text);
}
pub fn card(ui: &mut Ui, w: f32, info: &CardInfo) -> CardClick {
    let h = w + 52.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    // The same album can be on screen twice (Jump back in and Recents, say). Mixing in
    // where this card sits keeps each copy's hover and play button its own: with one id
    // the second copy, not hovered, cancelled the first one's hover every frame.
    let id = ui.id().with(info.id);
    a11y(ui, &resp, WidgetType::Button, || format!("{}, {}", info.title, info.subtitle));
    // Also counts as hovered while the pointer is on the play button: that button sits on
    // top of the card, so egui gives it the hover and `resp.hovered()` turns false. Going by
    // that alone, the button hid itself as soon as it was pointed at, then came back.
    let hovered = resp.hovered() || ui.rect_contains_pointer(rect);
    let style = &parts().card;
    let radius = style.radius.map(CornerRadius::same).unwrap_or(r_md());
    if let Some(fill) = style.fill {
        ui.painter().rect_filled(rect, radius, fill);
    }
    if let Some(b) = style.border {
        ui.painter().rect_stroke(rect, radius, b, egui::StrokeKind::Inside);
    }
    // Artwork, title and section heading share one left edge.
    let pad = style.padding.unwrap_or(0.0).clamp(0.0, w * 0.25);
    let art_rect = Rect::from_min_size(rect.min + vec2(pad, pad), Vec2::splat(w - pad * 2.0));
    let radius = if info.round { CornerRadius::same((art_rect.width() / 2.0).round().min(255.0) as u8) } else { radius };
    if info.round && info.art.is_none_or(|url| url.is_empty()) {
        artist_monogram(ui, art_rect, info.title, radius);
    } else {
        artwork(ui, art_rect, info.art, radius);
    }
    if hovered && hover_fx() {
        ui.painter().rect_filled(art_rect, radius, Color32::from_black_alpha(36));
    }
    let line = one_line(ui, info.title, semi(metrics::BODY), pal().text, art_rect.width());
    let long = line.elided;
    ui.painter().galley(art_rect.left_bottom() + vec2(0.0, 8.0), line, pal().text);
    paint_line(ui, art_rect.left_bottom() + vec2(0.0, 28.0), &info.subtitle, regular(13.0), pal().text_muted, art_rect.width());
    let resp = if long { resp.on_hover_text(info.title) } else { resp };

    let mut out = if resp.clicked() {
        CardClick::Open
    } else if hover_intent(ui, id, hovered) {
        CardClick::Preview
    } else {
        CardClick::None
    };
    // Register the play control even when hidden so Tab can reach it.
    if !info.round {
        let c = art_rect.right_bottom() - vec2(30.0, 30.0);
        let b = ui.interact(Rect::from_center_size(c, Vec2::splat(40.0)), id.with("play"), Sense::click());
        a11y(ui, &b, WidgetType::Button, || format!("{} {}", tr("Play"), info.title));
        if hovered || b.has_focus() || resp.has_focus() {
            let (fill, ink) = play_colors();
            ui.painter().circle_filled(c, if b.hot() { 21.0 } else { 20.0 }, fill);
            paint_icon(ui.painter(), c, icon::PLAY, filled_icon(18.0), ink);
        }
        if b.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            out = CardClick::Play;
        }
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    out
}

/// Lays out a responsive grid of cards. `max_rows` limits how many rows show.
pub fn card_grid<T>(ui: &mut Ui, items: &[T], max_rows: Option<usize>, mut each: impl FnMut(&mut Ui, f32, &T)) {
    if items.is_empty() { return; }
    let avail = ui.available_width();
    let cols = grid_columns(avail, items.len());
    let gap = metrics::GAP;
    // n * width + (n - 1) * gap == available width. Keep the fractional
    // remainder until egui snaps each edge at the display scale.
    let w = (avail - gap * (cols - 1) as f32) / cols as f32;
    for (i, row) in items.chunks(cols).take(max_rows.unwrap_or(usize::MAX)).enumerate() {
        if i != 0 { ui.add_space((gap - ui.spacing().item_spacing.y).max(0.0)); }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for item in row {
                each(ui, w, item);
            }
        });
    }
}

pub fn grid_columns(width: f32, count: usize) -> usize {
    let gap = metrics::GAP;
    let typical = ((width + gap) / (162.0 + gap)).floor().max(1.0) as usize;
    let least = ((width + gap) / (288.0 + gap)).ceil().max(1.0) as usize;
    count.clamp(least.min(typical), typical)
}

// ---------------------------------------------------------------------------
// Track table
// ---------------------------------------------------------------------------

/// Things a user can do to a track from a list.
#[derive(Clone)]
pub enum TrackEvent {
    Play(usize),
    /// Play just the songs in the selection, in their current visual order.
    PlaySelection(Vec<Track>),
    /// The pointer rests on the song's row: find its audio now, so pressing it plays at once.
    Warm(Track),
    /// The pointer rests on a link in the album column.
    Preview(Track),
    /// Move an upcoming song in the queue: (its row in "Next up", rows to move; negative = up).
    MoveInQueue(usize, isize),
    PlayNext(Track),
    AddToQueue(Track),
    ToggleLike(Track),
    AddToPlaylist(usize, Track),
    NewPlaylistWith(Track),
    NewPlaylistWithMany(Vec<Track>),
    /// Add to Liked Songs (never removes, unlike ToggleLike).
    Like(Track),
    /// A row was clicked (Ctrl: add/remove it, Shift: select up to it).
    Select { list: String, index: usize, ctrl: bool, shift: bool },
    SelectAll { list: String, len: usize },
    ClearSelection,
    /// "Go to song": the song's own page.
    OpenSongPage(Track),
    /// A featured artist's name was clicked (Deezer artist id).
    OpenArtistRef(crate::deezer::ArtistRef),
    RemoveFromPlaylist(usize),
    RemoveFromQueue(usize),
    OpenArtist(Track),
    OpenAlbum(String),
    ShowCredits(Track),
    Share(Track, ShareTarget),
    /// The song's title was clicked: open its album with the song highlighted.
    OpenSong(Track),
    Download(Track),
    RemoveDownload(Track),
    /// "Choose version": pick the exact YouTube video this song plays.
    ChooseVersion(Track),
}

/// Where a "Copy link" from the Share menu points.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShareTarget {
    YouTube,
    Spotify,
    Deezer,
}

/// What the song menu needs to know about where it was opened.
pub struct MenuCtx<'a> {
    pub liked: bool,
    pub playlists: &'a [String],
    /// Row number in the list it was opened from (None for the player bar).
    pub index: Option<usize>,
    pub removable: bool,
    pub queue_mode: bool,
    pub downloaded: bool,
}

/// The right-click menu for a song. Used by every song list and the player bar.
pub fn track_menu(ui: &mut Ui, t: &Track, cx: &MenuCtx, ev: &mut Vec<TrackEvent>) {
    menu_begin(ui);
    if let Some(i) = cx.index
        && menu_item(ui, icon::PLAY, "Play")
    {
        ev.push(TrackEvent::Play(i));
    }
    submenu(ui, icon::PLUS, "Add to playlist", |ui| {
        if menu_item(ui, icon::PLUS, "New playlist…") {
            ev.push(TrackEvent::NewPlaylistWith(t.clone()));
        }
        if !cx.playlists.is_empty() {
            menu_separator(ui);
        }
        for (pi, name) in cx.playlists.iter().enumerate() {
            if menu_item(ui, icon::PLAYLIST, name) {
                ev.push(TrackEvent::AddToPlaylist(pi, t.clone()));
            }
        }
    });
    let like_label = if cx.liked { "Remove from Liked Songs" } else { "Save to Liked Songs" };
    if menu_item(ui, icon::HEART, like_label) {
        ev.push(TrackEvent::ToggleLike(t.clone()));
    }
    if !cx.queue_mode {
        if menu_item(ui, icon::QUEUE, "Add to queue") {
            ev.push(TrackEvent::AddToQueue(t.clone()));
        }
        if menu_item(ui, icon::ARROW_BEND_DOWN_RIGHT, "Play next") {
            ev.push(TrackEvent::PlayNext(t.clone()));
        }
    }
    menu_separator(ui);
    if crate::deezer::is_deezer_id(&t.artist.id) && menu_item(ui, icon::USER, "Go to artist") {
        ev.push(TrackEvent::OpenArtist(t.clone()));
    }
    if let Some(al) = t.album.as_ref().filter(|a| crate::deezer::is_deezer_id(&a.id))
        && menu_item(ui, icon::VINYL_RECORD, "Go to album")
    {
        ev.push(TrackEvent::OpenAlbum(al.id.clone()));
    }
    if !crate::local::is_local(&t.id) {
        if cx.downloaded {
            if menu_item(ui, icon::TRASH, tr("Remove download")) {
                ev.push(TrackEvent::RemoveDownload(t.clone()));
            }
        } else if menu_item(ui, icon::DOWNLOAD_SIMPLE, tr("Download")) {
            ev.push(TrackEvent::Download(t.clone()));
        }
    }
    if menu_item(ui, icon::MUSIC_NOTE, "Go to song") {
        ev.push(TrackEvent::OpenSongPage(t.clone()));
    }
    if menu_item(ui, icon::IDENTIFICATION_CARD, "View credits") {
        ev.push(TrackEvent::ShowCredits(t.clone()));
    }
    if menu_item(ui, icon::MAGNIFYING_GLASS, "Choose version…") {
        ev.push(TrackEvent::ChooseVersion(t.clone()));
    }
    menu_separator(ui);
    submenu(ui, icon::SHARE_FAT, "Share", |ui| {
        for (glyph, label, target) in [
            (icon::YOUTUBE_LOGO, "Copy YouTube link", ShareTarget::YouTube),
            (icon::SPOTIFY_LOGO, "Copy Spotify link", ShareTarget::Spotify),
            (icon::LINK, "Copy Deezer link", ShareTarget::Deezer),
        ] {
            if target == ShareTarget::Deezer && t.deezer_number().is_none() {
                continue;
            }
            if menu_item(ui, glyph, label) {
                ev.push(TrackEvent::Share(t.clone(), target));
            }
        }
    });
    if cx.removable {
        menu_separator(ui);
        if menu_item(ui, icon::TRASH, "Remove from this playlist")
            && let Some(i) = cx.index
        {
            ev.push(TrackEvent::RemoveFromPlaylist(i));
        }
    }
    if cx.queue_mode
        && let Some(i) = cx.index
    {
        menu_separator(ui);
        if i > 0 {
            if menu_item(ui, icon::ARROW_LINE_UP, "Move to top") {
                ev.push(TrackEvent::MoveInQueue(i, -(i as isize)));
            }
            if menu_item(ui, icon::ARROW_UP, "Move up") {
                ev.push(TrackEvent::MoveInQueue(i, -1));
            }
        }
        if menu_item(ui, icon::ARROW_DOWN, "Move down") {
            ev.push(TrackEvent::MoveInQueue(i, 1));
        }
        if menu_item(ui, icon::X, "Remove from queue") {
            ev.push(TrackEvent::RemoveFromQueue(i));
        }
    }
}

pub struct TableCtx<'a> {
    pub now_playing: Option<&'a str>,
    pub is_playing: bool,
    pub liked: &'a HashSet<String>,
    /// A filled heart already conveys the save state on a list of liked songs.
    pub all_liked: bool,
    pub playlists: &'a [String],
    /// Set when showing one of your own playlists (enables "Remove from playlist").
    pub removable: bool,
    /// Set when showing the queue (enables "Remove from queue").
    pub queue_mode: bool,
    /// Downloaded songs (shown with a small arrow).
    pub downloads: &'a HashMap<String, std::path::PathBuf>,
    /// When songs were added (shows the "Date added" column).
    pub added: Option<&'a HashMap<String, u64>>,
    /// YouTube views (shows the "Views" column).
    pub views: Option<&'a HashMap<String, (u64, u64)>>,
    /// A song to point out (opened by clicking its title somewhere else).
    pub highlight: Option<(&'a str, f64)>,
    /// Selected rows, and the list they're in.
    pub selection: (&'a str, &'a HashSet<usize>),
    /// A short list beside other things (search's top songs): no header or numbers; the
    /// play button sits on the cover.
    pub compact: bool,
    /// On an album the header already supplies the cover, release and main artist.
    pub album_artist: Option<&'a str>,
}

const ROW_H: f32 = 56.0;
const ALBUM_ROW_H: f32 = 44.0;

struct Cols {
    num: Rect,
    title: Rect,
    album: Option<Rect>,
    views: Option<Rect>,
    date: Option<Rect>,
    like: Rect,
    time: Rect,
}

/// `compact`: a short list beside other things (search's top songs): no number column,
/// header, album, views or date, just the song.
fn columns(row: Rect, with_date: bool, with_views: bool, compact: bool, on_album: bool) -> Cols {
    let w = row.width();
    let x0 = row.left();
    let col = |a: f32, b: f32| Rect::from_x_y_ranges(a..=b, row.y_range());
    let num = col(x0, x0 + if compact { 0.0 } else { 40.0 });
    let more = more_slot(row);
    let time = col(more.left() - 56.0, more.left() - 6.0);
    let like = col(time.left() - 40.0, time.left());
    // Work in from the right. Every optional column reserves its own space,
    // even where there's room for a view count but no album.
    let mixed = !compact && !on_album;
    let date = (mixed && with_date && w >= 900.0).then(|| col(like.left() - 144.0, like.left() - 16.0));
    let end = date.map_or(like.left(), |r| r.left());
    let views = (mixed && with_views && w >= 640.0).then(|| col(end - 124.0, end - 16.0));
    let end = views.map_or(end, |r| r.left()) - metrics::GAP;
    let album_w = (w * if date.is_some() || views.is_some() { 0.23 } else { 0.28 }).min(320.0);
    let album = (mixed && w >= 680.0 && end - album_w - x0 >= 300.0).then(|| col(end - album_w, end));
    let title_right = album.map_or(end, |r| r.left() - metrics::GAP);
    let title = col(num.right() + if compact { 0.0 } else { 8.0 }, title_right);
    Cols { num, title, album, views, date, like, time }
}

/// Where a song row's "more options" button goes: the end of the row.
fn more_slot(row: Rect) -> Rect {
    Rect::from_x_y_ranges(row.right() - 40.0..=row.right() - 4.0, row.y_range())
}

/// 5003515 → "5,003,515".
pub fn fmt_thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// "Date added" like Spotify: "3 days ago" for recent songs, else the date.
pub fn fmt_added(when: u64, now: u64) -> String {
    let age = now.saturating_sub(when);
    let day = 86_400;
    match age {
        a if a < day => "Today".into(),
        a if a < 2 * day => "Yesterday".into(),
        a if a < 7 * day => format!("{} days ago", a / day),
        a if a < 28 * day => {
            let w = a / (7 * day);
            if w == 1 { "1 week ago".into() } else { format!("{w} weeks ago") }
        }
        _ => {
            // Days since 1970 → calendar date (Howard Hinnant's algorithm).
            let z = (when / day) as i64 + 719_468;
            let era = z.div_euclid(146_097);
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let y = yoe + era * 400 + i64::from(m <= 2);
            const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            format!("{} {d}, {y}", MONTHS[(m - 1) as usize])
        }
    }
}

fn track_table_header(ui: &mut Ui, cx: &TableCtx) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::hover());
    let c = columns(rect, cx.added.is_some(), cx.views.is_some(), false, cx.album_artist.is_some());
    let f = med(metrics::META);
    let p = ui.painter();
    paint_icon(p, c.num.center(), "#", f.clone(), pal().text_faint);
    p.text(c.title.left_center(), Align2::LEFT_CENTER, tr("Title"), f.clone(), pal().text_faint);
    if let Some(a) = c.album {
        p.text(a.left_center(), Align2::LEFT_CENTER, tr("Album"), f.clone(), pal().text_faint);
    }
    if let Some(d) = c.date {
        p.text(d.left_center(), Align2::LEFT_CENTER, tr("Date added"), f.clone(), pal().text_faint);
    }
    if let Some(v) = c.views {
        let r = p.text(v.right_center(), Align2::RIGHT_CENTER, tr("Views"), f.clone(), pal().text_faint);
        ui.interact(r, ui.id().with("views_hdr"), Sense::hover()).on_hover_text(tr("Views on YouTube"));
    }
    let clock = p.text(c.time.right_center(), Align2::RIGHT_CENTER, icon::CLOCK, regular(15.0), pal().text_faint);
    ui.interact(clock, ui.id().with("duration_hdr"), Sense::hover()).on_hover_text(tr("Duration"));
    p.hline(rect.x_range(), rect.bottom(), Stroke::new(1.0, pal().border));
    ui.add_space(4.0);
}

pub fn track_table(ui: &mut Ui, id_salt: &str, tracks: &[Track], cx: &TableCtx, events: &mut Vec<TrackEvent>) {
    let prev_spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    let row_h = if cx.album_artist.is_some() { ALBUM_ROW_H } else { ROW_H };
    if !cx.compact {
        track_table_header(ui, cx);
    }
    let base = ui.id().with(id_salt);
    // This list's selected rows (selection belongs to one list at a time).
    let empty = HashSet::new();
    let selected = if cx.selection.0 == id_salt { cx.selection.1 } else { &empty };
    // Only the rows on screen (plus a few either side, so Tab and the arrow keys can step
    // onto the next one) are built. Long playlists stay as quick as short ones.
    let top = ui.cursor().top();
    let clip = ui.clip_rect();
    const MARGIN: usize = 6;
    let first = (((clip.top() - top) / row_h).floor().max(0.0) as usize).saturating_sub(MARGIN).min(tracks.len());
    let last = ((((clip.bottom() - top) / row_h).ceil().max(0.0) as usize) + MARGIN).clamp(first, tracks.len());
    // The song you came here for is scrolled into view once, even from far down the list.
    if let Some((hid, at)) = cx.highlight
        && let Some(i) = tracks.iter().position(|t| t.id == hid)
        && !(first..last).contains(&i)
    {
        let key = egui::Id::new(("highlight_scrolled", hid, at.to_bits()));
        if !ui.ctx().data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
            let y = top + i as f32 * row_h;
            ui.scroll_to_rect(egui::Rect::from_min_size(egui::pos2(ui.max_rect().left(), y), vec2(1.0, row_h)), Some(egui::Align::Center));
            ui.ctx().data_mut(|d| d.insert_temp(key, true));
        }
    }
    if first > 0 {
        ui.allocate_space(vec2(ui.available_width(), first as f32 * row_h));
    }
    for (i, t) in tracks.iter().enumerate().take(last).skip(first) {
        track_row(ui, base.with(i), id_salt, i, t, tracks, selected, cx, events);
    }
    if last < tracks.len() {
        ui.allocate_space(vec2(ui.available_width(), (tracks.len() - last) as f32 * row_h));
    }
    ui.spacing_mut().item_spacing.y = prev_spacing;

    // Keyboard, while this list has a selection (and nothing is being typed).
    if !selected.is_empty() && !ui.ctx().egui_wants_keyboard_input() {
        if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::A)) {
            events.push(TrackEvent::SelectAll { list: id_salt.to_string(), len: tracks.len() });
        }
        if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            events.push(TrackEvent::ClearSelection);
        }
        if cx.removable && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete)) {
            let mut rows: Vec<usize> = selected.iter().copied().collect();
            rows.sort_unstable_by(|a, b| b.cmp(a));
            events.extend(rows.into_iter().map(TrackEvent::RemoveFromPlaylist));
            events.push(TrackEvent::ClearSelection);
        }
        let focused_row = ui.ctx().memory(|m| m.focused()).is_some();
        if !focused_row && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
            && let Some(first) = selected.iter().min()
        {
            events.push(TrackEvent::Play(*first));
        }
    }
}

/// Order by row, because Ctrl-clicks can arrive in any order. Also ignore
/// positions left over after a song has been deleted from a different view.
pub fn selected_rows(selected: &HashSet<usize>, count: usize) -> Vec<usize> {
    let mut rows: Vec<_> = selected.iter().copied().filter(|&i| i < count).collect();
    rows.sort_unstable();
    rows
}

/// Shared between a row's context menu and the selection toolbar.
pub fn group_menu(ui: &mut Ui, selected: &HashSet<usize>, tracks: &[Track], cx: &TableCtx, ev: &mut Vec<TrackEvent>) {
    menu_begin(ui);
    let rows = selected_rows(selected, tracks.len());
    let Some(&first) = rows.first() else { return };
    let picked = || rows.iter().map(|&i| &tracks[i]);
    menu_header(ui, &format!("{} {}", rows.len(), tr("songs selected")));
    menu_separator(ui);
    if menu_item(ui, icon::PLAY, if cx.queue_mode { "Play" } else { "Play selected" }) {
        ev.push(if cx.queue_mode { TrackEvent::Play(first) } else { TrackEvent::PlaySelection(picked().cloned().collect()) });
    }
    submenu(ui, icon::PLUS, "Add to playlist", |ui| {
        if menu_item(ui, icon::PLUS, "New playlist…") {
            ev.push(TrackEvent::NewPlaylistWithMany(picked().cloned().collect()));
        }
        if !cx.playlists.is_empty() {
            menu_separator(ui);
        }
        for (pi, name) in cx.playlists.iter().enumerate() {
            if menu_item(ui, icon::PLAYLIST, name) {
                ev.extend(picked().map(|t| TrackEvent::AddToPlaylist(pi, t.clone())));
            }
        }
    });
    if !cx.all_liked && menu_item(ui, icon::HEART, "Save to Liked Songs") {
        ev.extend(picked().map(|t| TrackEvent::Like(t.clone())));
    }
    if !cx.queue_mode && menu_item(ui, icon::QUEUE, "Add to queue") {
        ev.extend(picked().map(|t| TrackEvent::AddToQueue(t.clone())));
    }
    if picked().any(|t| !crate::local::is_local(&t.id) && !cx.downloads.contains_key(&t.id)) && menu_item(ui, icon::DOWNLOAD_SIMPLE, "Download") {
        ev.extend(picked().map(|t| TrackEvent::Download(t.clone())));
    }
    if cx.removable || cx.queue_mode {
        menu_separator(ui);
        let label = if cx.queue_mode { "Remove from queue" } else { "Remove from this playlist" };
        if menu_item(ui, icon::TRASH, label) {
            for i in rows.into_iter().rev() {
                ev.push(if cx.queue_mode { TrackEvent::RemoveFromQueue(i) } else { TrackEvent::RemoveFromPlaylist(i) });
            }
            ev.push(TrackEvent::ClearSelection);
        }
    }
}

/// How long the pointer rests on a song row before its audio link is looked up (seconds).
/// Was 0.2; lower means more lookups for rows only passed over. See playback-debug.log.
const HOVER_LOOKUP_DELAY: f64 = 0.12;

#[allow(clippy::too_many_arguments)]
fn track_row(ui: &mut Ui, id: egui::Id, list: &str, i: usize, t: &Track, tracks: &[Track], selected: &HashSet<usize>, cx: &TableCtx, ev: &mut Vec<TrackEvent>) {
    let on_album = cx.album_artist.is_some();
    let row_h = if on_album { ALBUM_ROW_H } else { ROW_H };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
    // Rows just off screen are registered too, so Tab can reach them
    // (focusing one then scrolls it into view, see `focus_ring`).
    let resp = ui.interact(rect, id, Sense::click());
    a11y(ui, &resp, WidgetType::Button, || match crate::fixes::shown_length(t) {
        0 => format!("{} by {}", t.title, t.all_artists()),
        n => format!("{} by {}, {}", t.title, t.all_artists(), fmt_duration(n)),
    });
    // The song you came here for is scrolled into view once, even from far down the list.
    if let Some((hid, at)) = cx.highlight
        && hid == t.id
    {
        let key = egui::Id::new(("highlight_scrolled", hid, at.to_bits()));
        if !ui.ctx().data(|d| d.get_temp::<bool>(key).unwrap_or(false)) {
            resp.scroll_to_me(Some(egui::Align::Center));
            ui.ctx().data_mut(|d| d.insert_temp(key, true));
        }
    }
    if !ui.is_rect_visible(rect) {
        return;
    }
    let is_current = cx.now_playing == Some(t.id.as_str());
    // "More options": the same menu as a right-click, for anyone who doesn't right-click.
    let more = ui.interact(Rect::from_center_size(more_slot(rect).center(), Vec2::splat(metrics::ICON_TARGET)), id.with("more"), Sense::click());
    a11y(ui, &more, WidgetType::Button, || format!("{} {}", tr("More options for"), t.title));
    let more_open = egui::Popup::menu(&more).is_open();
    // The heart, artist and album links sit on top of the row, so "the row is hovered"
    // is "the mouse is anywhere over it" (else the heart vanishes when you point at it).
    let hovered = resp.hovered() || resp.context_menu_opened() || more_open || resp.has_focus() || ui.rect_contains_pointer(rect);
    // Resting on a row for a moment: get the song ready (most clicks come right after).
    if hovered && !is_current {
        let key = egui::Id::new("row_hover_since");
        let now = ui.input(|i| i.time);
        let (row, since) = ui.ctx().data(|d| d.get_temp::<(egui::Id, f64)>(key)).unwrap_or((egui::Id::NULL, now));
        if row != id {
            ui.ctx().data_mut(|d| d.insert_temp(key, (id, now)));
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(HOVER_LOOKUP_DELAY + 0.02));
        } else if now - since > HOVER_LOOKUP_DELAY || resp.is_pointer_button_down_on() {
            // Sent while the pointer stays (or the button is pressed, the start of a click
            // or double-click); the app starts it once.
            ev.push(TrackEvent::Warm(t.clone()));
        }
    }
    let style = &parts().track_row;
    let radius = style.radius.map(CornerRadius::same).unwrap_or(r_md());
    let is_selected = selected.contains(&i);
    let current_fill = if cx.removable { pal().accent.gamma_multiply(0.08) } else { pal().surface };
    // The hover highlight fades in and out instead of blinking on and off.
    let fx = hovered && hover_fx();
    let hover_t = ui.ctx().animate_bool_with_time(id.with("hover_fade"), fx, crate::theme::motion(0.12));
    if is_selected {
        ui.painter().rect_filled(rect, radius, pal().surface_active);
        let bar = Rect::from_min_max(rect.min + vec2(0.0, 8.0), rect.left_bottom() + vec2(3.0, -8.0));
        ui.painter().rect_filled(bar, CornerRadius::same(2), pal().accent_soft);
        if fx {
            ui.painter().rect_filled(rect, radius, Color32::from_white_alpha(6));
        }
    } else if hover_t > 0.0 {
        if is_current && hover_t < 1.0 {
            ui.painter().rect_filled(rect, radius, current_fill.gamma_multiply(1.0 - hover_t));
        }
        ui.painter().rect_filled(rect, radius, style.fill.unwrap_or(pal().surface_hover).gamma_multiply(hover_t));
    } else if is_current {
        ui.painter().rect_filled(rect, radius, current_fill);
    }
    if let Some(b) = style.border {
        ui.painter().hline(rect.x_range(), rect.bottom() - 0.5, b);
    }
    if let Some((hid, _)) = cx.highlight
        && hid == t.id
    {
        // The song you came here for stays tinted for a moment.
        ui.painter().rect_filled(rect, radius, pal().accent.gamma_multiply(0.22));
    }
    let c = columns(rect, cx.added.is_some(), cx.views.is_some(), cx.compact, on_album);

    // Number / play icon / "now playing" bars (in a compact list, on the cover instead)
    if cx.compact {
    } else if hovered {
        let glyph = if is_current && cx.is_playing { icon::PAUSE } else { icon::PLAY };
        paint_icon(ui.painter(), c.num.center(), glyph, filled_icon(15.0), pal().text);
    } else if is_current && cx.is_playing {
        equalizer(ui, c.num.center());
    } else {
        let col = if is_current { pal().accent_soft } else { pal().text_muted };
        paint_icon(ui.painter(), c.num.center(), (i + 1).to_string(), med(13.0), col);
    }

    // An album only needs credits on guest tracks. On mixed lists artwork
    // and the artist stay visible as useful landmarks when scrolling.
    let art = Rect::from_center_size(pos2(c.title.left() + 20.0, rect.center().y), Vec2::splat(40.0));
    if !on_album {
        let pic = if crate::perf::on(crate::perf::Extra::ListArtwork) { t.art_small() } else { None };
        artwork(ui, art, pic, r_sm());
        if cx.compact && (hovered || (is_current && cx.is_playing)) {
            ui.painter().rect_filled(art, r_sm(), Color32::from_black_alpha(150));
            if hovered {
                let glyph = if is_current && cx.is_playing { icon::PAUSE } else { icon::PLAY };
                paint_icon(ui.painter(), art.center(), glyph, filled_icon(16.0), Color32::WHITE);
            } else {
                equalizer(ui, art.center());
            }
        }
    }
    let show_artist = cx.album_artist != Some(t.artist.name.as_str()) || !t.featured.is_empty();
    let tx = if on_album { c.title.left() } else { art.right() + 12.0 };
    let center = rect.center().y;
    let mut x = tx;
    let y = if show_artist { center + 10.0 } else { center };
    if cx.downloads.contains_key(&t.id) {
        paint_icon(ui.painter(), pos2(x + 7.0, y), icon::ARROW_CIRCLE_DOWN, filled_icon(14.0), pal().accent_soft);
        x += 20.0;
    }
    if t.explicit {
        let badge = Rect::from_center_size(pos2(x + 7.0, y), Vec2::splat(14.0));
        ui.painter().rect_filled(badge, CornerRadius::same(3), pal().text_muted);
        paint_icon(ui.painter(), badge.center(), "E", semi(10.0), pal().bg);
        x += 20.0;
    }
    let title_x = if show_artist { tx } else { x };
    let title_col = if is_current { pal().accent_soft } else { pal().text };
    let title = one_line(ui, &t.title, med(metrics::BODY), title_col, c.title.right() - title_x);
    let top = center - title.size().y / 2.0 - if show_artist { 9.0 } else { 0.0 };
    if title.elided {
        resp.clone().on_hover_text(&t.title);
    }
    ui.painter().galley(pos2(title_x, top), title, title_col);
    let mut artist_clicked = false;
    if show_artist && c.title.right() - x >= 12.0 {
        let (artist, featured_click) = artist_links(ui, id, pos2(x, y - 8.0), t, regular(13.0), pal().text_muted, c.title.right() - x);
        artist_clicked = artist.clicked();
        if let Some(a) = featured_click {
            ev.push(TrackEvent::OpenArtistRef(a));
        }
    }

    let mut album_link = None;
    if let (Some(a), Some(al)) = (c.album, t.album.as_ref()) {
        album_link = Some(link_text(
            ui,
            id.with("album"),
            pos2(a.left(), a.center().y - 8.0),
            &al.title,
            regular(12.5),
            pal().text_muted,
            a.width(),
        ));
    }

    if let Some(v) = c.views {
        let value = cx.views.and_then(|m| m.get(&t.id)).map_or_else(|| "—".into(), |(n, _)| fmt_thousands(*n));
        ui.painter().text(v.right_center(), Align2::RIGHT_CENTER, value, regular(13.0), pal().text_muted);
    }
    if let Some(d) = c.date {
        let text = cx.added.and_then(|a| a.get(&t.id)).filter(|when| **when > 0)
            .map_or_else(|| "—".into(), |when| fmt_added(*when, crate::app::now_unix()));
        paint_line(ui, pos2(d.left(), d.center().y - 8.0), tr(&text), regular(13.0), pal().text_muted, d.width());
    }

    // Heart
    let liked = cx.liked.contains(&t.id);
    let heart = ui.interact(Rect::from_center_size(c.like.center(), Vec2::splat(metrics::ICON_TARGET)), id.with("like"), Sense::click());
    resp_selected(ui, &heart, liked, tr("Like"));
    if liked || hovered || heart.has_focus() {
        let size = 16.0 * heart_pop(ui, id.with("like_pop"), liked);
        let (font, col) = if liked {
            let ink = if cx.all_liked && !heart.hot() { pal().text_muted } else { pal().accent_soft };
            (filled_icon(size), ink)
        } else {
            (regular(size), if heart.hot() { pal().text } else { pal().text_muted })
        };
        paint_icon(ui.painter(), c.like.center(), icon::HEART, font, col);
    }
    let length = crate::fixes::shown_length(t);
    let time = if length > 0 { fmt_duration(length) } else { "—".into() };
    ui.painter().text(c.time.right_center(), Align2::RIGHT_CENTER, time, regular(13.0), pal().text_muted);
    if hovered || more.has_focus() {
        let hot = more.hot() || more_open;
        if hot {
            ui.painter().circle_filled(more.rect.center(), 15.0, pal().surface_hover);
        }
        paint_more_dots(ui.painter(), more.rect.center(), 22.0, if hot { pal().text } else { pal().text_muted });
    }
    let more = more.on_hover_text(tr("More options")).on_hover_cursor(egui::CursorIcon::PointingHand);

    // Interactions
    // Only links navigate. A double-click on the title plays the row.
    if let Some(link) = &album_link && hover_intent(ui, link.id, link.hovered()) {
        ev.push(TrackEvent::Preview(t.clone()));
    }
    if heart.clicked() {
        ev.push(TrackEvent::ToggleLike(t.clone()));
    } else if artist_clicked {
        ev.push(TrackEvent::OpenArtist(t.clone()));
    } else if album_link.as_ref().is_some_and(|r| r.clicked()) {
        ev.push(TrackEvent::OpenAlbum(t.album.as_ref().map(|a| a.id.clone()).unwrap_or_default()));
    } else if resp.double_clicked() {
        ev.push(TrackEvent::Play(i));
    } else if resp.clicked() {
        let (enter, mods) = ui.input(|inp| (inp.key_pressed(Key::Enter), inp.modifiers));
        if enter || pointer_in(ui, c.num) || (cx.compact && pointer_in(ui, art)) {
            // Enter on a focused row, or the play icon in the number column.
            ev.push(TrackEvent::Play(i));
        } else {
            // A click selects, like Spotify (Ctrl: add/remove, Shift: a range).
            ev.push(TrackEvent::Select { list: list.to_string(), index: i, ctrl: mods.command, shift: mods.shift });
        }
    }
    if resp.secondary_clicked() && !is_selected {
        // Right-clicking a song outside the selection selects just that song.
        ev.push(TrackEvent::Select { list: list.to_string(), index: i, ctrl: false, shift: false });
    }
    // In the queue, Alt+↑/↓ moves the focused song and Delete removes it.
    if resp.has_focus() && cx.queue_mode {
        if ui.input_mut(|inp| inp.consume_key(Modifiers::ALT, Key::ArrowUp)) && i > 0 {
            ev.push(TrackEvent::MoveInQueue(i, -1));
        }
        if ui.input_mut(|inp| inp.consume_key(Modifiers::ALT, Key::ArrowDown)) {
            ev.push(TrackEvent::MoveInQueue(i, 1));
        }
        if ui.input_mut(|inp| inp.consume_key(Modifiers::NONE, Key::Delete)) {
            ev.push(TrackEvent::RemoveFromQueue(i));
        }
    }
    // Keyboard equivalents of the right-click menu for the focused row.
    if resp.has_focus() && !cx.queue_mode {
        let plain = |key| ui.input_mut(|i| i.modifiers.is_none() && i.consume_key(Modifiers::NONE, key));
        if plain(Key::Q) {
            ev.push(TrackEvent::AddToQueue(t.clone()));
        }
        if plain(Key::N) {
            ev.push(TrackEvent::PlayNext(t.clone()));
        }
    }

    // Sorting a large selection for every visible row makes Ctrl+A very expensive.
    // Only build the list of indices while the user is actually looking at a menu.
    let mut menu = |ui: &mut Ui| {
        if is_selected && selected.len() > 1 {
            group_menu(ui, selected, tracks, cx, ev);
            return;
        }
        let mcx = MenuCtx {
            liked,
            playlists: cx.playlists,
            index: Some(i),
            removable: cx.removable,
            queue_mode: cx.queue_mode,
            downloaded: cx.downloads.contains_key(&t.id),
        };
        track_menu(ui, t, &mcx, ev);
    };
    resp.context_menu(|ui| menu(ui));
    egui::Popup::menu(&more).align(egui::RectAlign::BOTTOM_END).show(|ui| menu(ui));
}

/// How big a heart is drawn (1 = normal): it pops up and settles back when you like
/// something. Already-liked hearts on a page you open don't pop.
pub fn heart_pop(ui: &Ui, id: egui::Id, liked: bool) -> f32 {
    let t = ui.ctx().animate_bool_with_time(id, liked, crate::theme::motion(0.32));
    if liked && t < 1.0 { 1.0 + 0.4 * (t * std::f32::consts::PI).sin() } else { 1.0 }
}

fn pointer_in(ui: &Ui, r: Rect) -> bool {
    ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| r.contains(p))
}

/// Screen-reader name + on/off state for a toggle (like, shuffle, repeat...).
pub fn resp_selected(ui: &Ui, resp: &Response, on: bool, label: &str) {
    resp.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, true, on, label));
    focus_ring(ui, resp);
}

// ---------------------------------------------------------------------------
// Menus: rounded rows with a fixed icon column, soft hover, and a quick fade-in.
// ---------------------------------------------------------------------------

/// Call first inside every menu: tightens the spacing and fades the menu in.
pub fn menu_begin(ui: &mut Ui) {
    ui.spacing_mut().item_spacing.y = 0.0;
    // Compact: as wide as its longest item, within reason.
    ui.set_min_width(170.0);
    ui.set_max_width(250.0);
    let id = ui.id().with("menu_fade");
    let now = ui.input(|i| i.time);
    let frame = ui.ctx().cumulative_frame_nr();
    // A menu that wasn't drawn last frame has just opened.
    let (start, last) = ui.data(|d| d.get_temp::<(f64, u64)>(id)).unwrap_or((now, 0));
    let start = if last + 1 < frame { now } else { start };
    ui.data_mut(|d| d.insert_temp(id, (start, frame)));
    let t = ((now - start) / 0.12).clamp(0.0, 1.0) as f32;
    if t < 1.0 && !crate::theme::reduce_motion() {
        ui.multiply_opacity(1.0 - (1.0 - t).powi(3));
        ui.ctx().request_repaint();
    }
}

/// Words that mark an item as destructive (shown in red).
fn is_danger(label: &str) -> bool {
    ["Delete", "Remove"].iter().any(|w| label.starts_with(w))
}

/// One menu row. `trailing` is drawn at the right (a caret for submenus).
fn menu_row(ui: &mut Ui, glyph: &str, label: &str, trailing: Option<&str>, open: bool) -> Response {
    let danger = is_danger(label);
    let label = tr(label);
    let font = med(12.5);
    let g = one_line(ui, label, font, pal().text, 190.0);
    let min_w = 36.0 + g.size().x + if trailing.is_some() { 30.0 } else { 14.0 };
    // In menus (justified), this fills the menu's width.
    let resp = ui.allocate_response(vec2(min_w, metrics::ICON_TARGET), Sense::click());
    let rect = resp.rect;
    a11y(ui, &resp, WidgetType::Button, || label.to_owned());
    let hot = resp.hot() || resp.has_focus() || open;
    let t = ui.ctx().animate_bool_with_time(resp.id.with("hover"), hot, motion(0.08));
    if t > 0.0 {
        let fill = if danger { danger_color().gamma_multiply(0.12) } else { pal().surface_hover.lerp_to_gamma(pal().accent, 0.10) };
        ui.painter().rect_filled(rect, r_sm(), fill.gamma_multiply(t));
    }
    let base = if danger { danger_color() } else { pal().text };
    let icon_col = if danger { base } else if hot { pal().accent_soft } else { pal().text_muted };
    // Icons sit in a fixed column, centered by their box, so they line up row to row.
    paint_icon(ui.painter(), pos2(rect.left() + 16.0, rect.center().y), glyph, regular(14.5), icon_col);
    let text_col = if hot || danger { base } else { pal().text.gamma_multiply(0.92) };
    ui.painter().galley(pos2(rect.left() + 33.0, rect.center().y - g.size().y / 2.0), g, text_col);
    if let Some(tr_glyph) = trailing {
        paint_icon(ui.painter(), pos2(rect.right() - 12.0, rect.center().y), tr_glyph, regular(11.0), pal().text_muted);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn menu_item(ui: &mut Ui, glyph: &str, label: &str) -> bool {
    let clicked = menu_row(ui, glyph, label, None, false).clicked();
    if clicked {
        ui.close();
    }
    clicked
}

/// A row that opens a submenu to the right.
pub fn submenu(ui: &mut Ui, glyph: &str, label: &str, add: impl FnOnce(&mut Ui)) {
    let id = egui::containers::menu::SubMenu::id_from_widget_id(ui.next_auto_id());
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let resp = menu_row(ui, glyph, label, Some(icon::CARET_RIGHT), open);
    egui::containers::menu::SubMenu::new().show(ui, &resp, |ui| {
        menu_begin(ui);
        add(ui);
    });
}

/// A thin divider between groups of menu items.
pub fn menu_separator(ui: &mut Ui) {
    // Takes no width of its own (taking "all there is" made menus as wide as the screen
    // allowed); the line spans the menu as wide as its items make it.
    let (rect, _) = ui.allocate_exact_size(vec2(1.0, 7.0), Sense::hover());
    let x = ui.max_rect().x_range();
    ui.painter().hline(x.min + 6.0..=x.max - 6.0, rect.center().y, Stroke::new(1.0, pal().border));
}

/// A small heading at the top of a menu.
pub fn menu_header(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.add_space(10.0);
        ui.label(egui::RichText::new(tr(text)).font(semi(11.0)).color(pal().text_faint));
    });
    ui.add_space(2.0);
}

/// The "more options" icon (Material's "more_horiz"): three round dots in a row, drawn
/// rather than taken from a font so they stay crisp and evenly spaced at any size.
/// `size` is the icon's box; Material draws it on 24.
pub fn paint_more_dots(p: &egui::Painter, center: egui::Pos2, size: f32, color: Color32) {
    let s = size / 24.0;
    for dx in [-6.0, 0.0, 6.0] {
        p.circle_filled(center + vec2(dx * s, 0.0), 2.0 * s, color);
    }
}

/// A round "more options" button; `tip` is its tooltip and screen-reader name.
pub fn more_button(ui: &mut Ui, size: f32, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat((size + 12.0).max(metrics::ICON_TARGET)), Sense::click());
    a11y(ui, &resp, WidgetType::Button, || tip.to_owned());
    let hot = resp.hot();
    if hot {
        ui.painter().circle_filled(rect.center(), rect.width() / 2.0, pal().surface_hover);
    }
    paint_more_dots(ui.painter(), rect.center(), size, if hot { pal().text } else { pal().text_muted });
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The "more options" button that opens a menu below it.
pub fn dots_menu(ui: &mut Ui, size: f32, tip: &str, add: impl FnOnce(&mut Ui)) {
    let resp = more_button(ui, size, tip);
    egui::Popup::menu(&resp).show(|ui| {
        menu_begin(ui);
        add(ui);
    });
}

/// Animated "now playing" bars.
pub fn equalizer(ui: &Ui, center: Pos2) {
    // With animations off (Gaming Mode, Reduce motion), or behind another window (a
    // game), the bars stand still.
    let moving = !crate::theme::reduce_motion() && ui.input(|i| i.focused);
    if !moving {
        pulse_mark(ui.painter(), center, 16.0, pal().accent_soft);
        return;
    }
    let t = ui.input(|i| i.time) as f32;
    for k in 0..5 {
        let phase = t * (5.0 + k as f32 * 1.7) + k as f32 * 1.3;
        let c = center + vec2((k as f32 - 2.0) * 3.5, 0.0);
        let bar = Rect::from_center_size(c, vec2(2.0, 10.0 + 5.0 * phase.sin()));
        ui.painter().rect_filled(bar, CornerRadius::same(1), pal().accent_soft);
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(83));
}

// ---------------------------------------------------------------------------
// Loading skeletons & messages
// ---------------------------------------------------------------------------

pub fn skeleton_rows(ui: &mut Ui, n: usize) {
    let col = pal().surface_hover;
    for k in 0..n {
        let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), Sense::hover());
        let c = columns(rect, false, false, false, false);
        let art = Rect::from_min_size(pos2(c.title.left(), rect.center().y - 20.0), Vec2::splat(40.0));
        ui.painter().rect_filled(art, CornerRadius::same(5), col);
        let w1 = 140.0 + ((k * 37) % 90) as f32;
        ui.painter().rect_filled(Rect::from_min_size(pos2(art.right() + 12.0, rect.center().y - 13.0), vec2(w1, 10.0)), CornerRadius::same(4), col);
        ui.painter().rect_filled(Rect::from_min_size(pos2(art.right() + 12.0, rect.center().y + 5.0), vec2(w1 * 0.55, 8.0)), CornerRadius::same(4), col);
    }
}

/// Centered message with an icon, optional button. Returns true if the button was clicked.
pub fn empty_state(ui: &mut Ui, glyph: &str, title: &str, body: &str, button: Option<&str>) -> bool {
    let (title, body, button) = (tr(title), tr(body), button.map(tr));
    let mut clicked = false;
    ui.add_space(metrics::SECTION);
    ui.vertical_centered(|ui| {
        ui.label(egui::RichText::new(glyph).font(regular(44.0)).color(pal().text_faint));
        ui.add_space(8.0);
        ui.label(egui::RichText::new(title).font(semi(17.0)));
        ui.add_space(2.0);
        ui.label(egui::RichText::new(body).color(pal().text_muted));
        if let Some(b) = button {
            ui.add_space(12.0);
            let icon = if button == Some(tr("Search")) { icon::MAGNIFYING_GLASS } else { icon::ARROW_CLOCKWISE };
            clicked = ghost_button(ui, icon, b).clicked();
        }
    });
    clicked
}

pub fn section_title(ui: &mut Ui, title: &str, action: Option<&str>) -> bool {
    let (title, action) = (tr(title), action.map(tr));
    let mut clicked = false;
    ui.add_space(metrics::SECTION - ui.spacing().item_spacing.y);
    ui.horizontal(|ui| {
        ui.add(egui::Label::new(egui::RichText::new(title).font(theme::semi(metrics::HEADING))).truncate());
        if let Some(a) = action {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let r = ui.add(egui::Label::new(egui::RichText::new(a).font(semi(12.5)).color(pal().text_muted)).sense(Sense::click()));
                if r.hot() {
                    ui.painter().hline(r.rect.x_range(), r.rect.bottom(), Stroke::new(1.0, pal().text_muted));
                }
                clicked = r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            });
        }
    });
    ui.add_space(8.0);
    clicked
}

#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn optional_columns_never_share_space_with_a_song_title() {
        for width in [300.0, 480.0, 620.0, 639.0, 640.0, 676.0, 680.0, 720.0, 768.0, 900.0, 1280.0] {
            let rect = Rect::from_min_size(pos2(24.0, 4.0), vec2(width, 56.0));
            for (compact, album) in [(false, false), (true, false), (false, true)] {
                for (dates, views) in [(true, true), (false, true), (true, false), (false, false)] {
                    let c = columns(rect, dates, views, compact, album);
                    let mut edge = c.num.right();
                    for col in [Some(c.title), c.album, c.views, c.date, Some(c.like), Some(c.time), Some(more_slot(rect))].into_iter().flatten() {
                        assert!(col.width() > 0.0 && col.left() >= edge && col.right() <= rect.right(), "{width}: {col:?}");
                        edge = col.right();
                    }
                    if compact || album {
                        assert!(c.album.is_none() && c.views.is_none() && c.date.is_none());
                    }
                }
            }
        }
    }

    #[test]
    fn playlist_cover_prefers_custom_image_then_four_distinct_sleeves() {
        let tracks = ["a", "a", "b", "c", "d"].map(|url| Track { cover_big: Some(url.to_owned()), ..Track::default() });
        assert_eq!(PlaylistCover::choose(None, &[], false), None);
        assert_eq!(PlaylistCover::choose(Some("custom"), &tracks, false), Some(PlaylistCover::Single("custom")));
        assert_eq!(PlaylistCover::choose(None, &tracks[..4], false), Some(PlaylistCover::Single("a")));
        assert_eq!(PlaylistCover::choose(None, &tracks, false), Some(PlaylistCover::Mosaic(["a", "b", "c", "d"])));
        assert_eq!(PlaylistCover::choose(None, &tracks, true), Some(PlaylistCover::Single("a")));
        assert_eq!(PlaylistCover::choose(Some("custom"), &tracks, true), Some(PlaylistCover::Single("custom")));
    }

    #[test]
    fn selected_songs_keep_view_order_and_ignore_removed_rows() {
        let selection = HashSet::from([4, 1, 42, 0, 6]);
        assert_eq!(selected_rows(&selection, 6), vec![0, 1, 4]);
        assert!(selected_rows(&selection, 0).is_empty());
    }

    #[test]
    fn grids_fit_every_width_and_page_a_shelf_without_overflow() {
        for width in [320.0, 664.0, 676.0, 936.0, 1072.0, 1584.0, 2200.0] {
            for count in 0..=24 {
                let cols = grid_columns(width, count);
                let size = (width - metrics::GAP * (cols - 1) as f32) / cols as f32;
                assert!((144.0..=320.0).contains(&size), "{count} covers at {width}: {size}");
            }
        }
    }
}

#[cfg(test)]
mod added_tests {
    #[test]
    fn date_added_reads_like_spotify() {
        let now = 1_794_200_000; // Nov 2026
        assert_eq!(super::fmt_added(now - 60, now), "Today");
        assert_eq!(super::fmt_added(now - 3 * 86_400, now), "3 days ago");
        assert_eq!(super::fmt_added(now - 15 * 86_400, now), "2 weeks ago");
        assert_eq!(super::fmt_added(1_700_000_000, now), "Nov 14, 2023");
        assert_eq!(super::fmt_thousands(5_003_515), "5,003,515");
        assert_eq!(super::fmt_thousands(739), "739");
    }
}
