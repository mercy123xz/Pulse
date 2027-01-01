//! The side player keeps playback, history and the user's playlists available
//! while leaving the full height of the window to the current page.

use super::*;

pub(super) fn width(window: f32) -> f32 {
    ((window * 0.23 / 4.0).round() * 4.0).clamp(metrics::DECK_MIN, metrics::DECK_MAX)
}

/// Short windows reserve another playlist row and expose the cover toggle
/// next to the mini player, so it can be reached without hovering the sleeve.
pub(super) fn short(ui: &Ui) -> bool {
    ui.ctx().content_rect().height() < 700.0
}

pub(super) fn panel(app: &mut App, ui: &mut Ui) {
    let style = parts();
    let fill = style.sidebar.fill.or(style.player_bar.fill).unwrap_or(pal().player);
    let panel = egui::Panel::left("side_player")
        .exact_size(width(ui.available_width()))
        .resizable(false)
        .frame(Frame::new().fill(fill))
        .show_separator_line(false)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), metrics::HEADER), Sense::hover());
            let mark = head.left_center() + vec2(metrics::DECK_INSET as f32 + 13.0, 0.0);
            pulse_mark(ui.painter(), mark, 26.0, pal().accent_soft);
            ui.painter().text(mark + vec2(22.0, 0.0), Align2::LEFT_CENTER, "Pulse", heavy(22.0), pal().text);
            let arrows = Rect::from_min_size(head.right_top() + vec2(-88.0, 16.0), vec2(76.0, 32.0));
            let mut history = ui.new_child(egui::UiBuilder::new().max_rect(arrows).layout(Layout::left_to_right(Align::Center)));
            history_buttons(app, &mut history);
            ui.painter().hline(head.x_range(), head.bottom() - 0.5, Stroke::new(1.0, pal().border));

            Frame::new().inner_margin(Margin::symmetric(metrics::DECK_INSET, 0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if app.current.is_some() {
                    player(app, ui);
                } else {
                    empty_player(app, ui);
                }
            });
            let (rule, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
            ui.painter().hline(rule.x_range(), rule.center().y, Stroke::new(1.0, pal().border));
            Frame::new().inner_margin(Margin { left: 8, right: 8, top: 0, bottom: 8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 2.0;
                playlist_navigation(app, ui, false, true);
            });
        });
    let stroke = style.sidebar.border.unwrap_or(Stroke::new(1.0, pal().border));
    ui.painter().vline(panel.response.rect.right() - 0.5, panel.response.rect.y_range(), stroke);
}

fn player(app: &mut App, ui: &mut Ui) {
    let w = ui.available_width();
    let compact = app.saved.settings.compact_cover;
    let short = short(ui);
    let reserve = if short { 364.0 } else { 340.0 };
    let side = w.min((ui.available_height() - reserve).max(112.0));
    ui.add_space(20.0);
    let cover = if compact {
        Rect::from_min_size(ui.next_widget_position(), Vec2::splat(56.0))
    } else {
        let (sleeve, _) = ui.allocate_exact_size(vec2(w, side), Sense::hover());
        ui.add_space(12.0);
        Rect::from_center_size(sleeve.center(), Vec2::splat(side))
    };
    let (info, _) = ui.allocate_exact_size(vec2(w, if compact { 56.0 } else { 48.0 }), Sense::hover());
    now_playing(app, ui, info, Some(cover), true);
    ui.add_space(4.0);
    let (seek, _) = ui.allocate_exact_size(vec2(w, 40.0), Sense::hover());
    playback_progress(app, ui, seek, true);
    ui.add_space(4.0);
    let (buttons, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
    playback_buttons(app, ui, if short { buttons } else { buttons.expand2(vec2(8.0, 0.0)) });
    ui.add_space(12.0);
    let (tools, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
    let tools = if short { tools } else { tools.expand2(vec2(4.0, 0.0)).translate(vec2(-4.0, 0.0)) };
    playback_tools(app, ui, tools, true);
    ui.add_space(16.0);
}

/// Before the first song, give the user a working way in instead of dead controls.
fn empty_player(app: &mut App, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(24.0);
        let size = (ui.available_width() * 0.7).min(168.0);
        let (disc, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
        let p = ui.painter();
        let radius = size * 0.5;
        let center = disc.center();
        p.circle_filled(center, radius, Color32::from_gray(8));
        for r in [0.995, 0.93, 0.89, 0.85, 0.80, 0.76, 0.70, 0.66, 0.62, 0.55, 0.51] {
            p.circle_stroke(center, r * radius, Stroke::new(1.0, Color32::from_gray(44)));
        }
        p.circle_filled(center, radius * 0.36, pal().accent_soft);
        p.circle_filled(center, 4.0, Color32::from_gray(8));
        ui.add_space(16.0);
        ui.label(RichText::new(tr("Pick something to play")).font(semi(16.0)));
        ui.add_space(6.0);
        if labeled_button(ui, icon::MAGNIFYING_GLASS, tr("Find music"), false).clicked() {
            app.focus_search = true;
        }
        ui.add_space(20.0);
    });
}

/// Measure the translations before reserving space for search and window actions.
pub(super) fn destinations(app: &mut App, ui: &mut Ui) {
    let items = [
        (Route::Home, "Home", icon::HOUSE),
        (Route::Charts, "Charts", icon::FIRE),
        (Route::Liked, "Liked", icon::HEART),
        (Route::Recent, "Recent", icon::CLOCK_COUNTER_CLOCKWISE),
        (Route::Queue, "Queue", icon::QUEUE),
    ];
    let budget = ui.available_width() - 330.0;
    let labels: f32 = items.iter().map(|(_, name, _)| {
        ui.painter().layout_no_wrap(tr(name).to_owned(), semi(metrics::BODY), pal().text).size().x.max(metrics::ICON_TARGET)
    }).sum();
    let gap = ((budget - labels) / (items.len() - 1) as f32).clamp(12.0, metrics::SECTION);
    let icons = labels + gap * (items.len() - 1) as f32 > budget;
    let ctx = ui.ctx().clone();
    let old_gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = gap;
    for (route, name, glyph) in items {
        let selected = app.route == route || (route == Route::Liked && LIKED_TABS.iter().any(|(r, _)| *r == app.route));
        let response = if icons {
            let color = if selected { pal().accent_soft } else { pal().text_muted };
            let r = icon_toggle(ui, glyph, 19.0, color, tr(name), tr(name), selected);
            if selected { active_dot(ui, &r); }
            r
        } else {
            tab(ui, tr(name), selected)
        };
        if response.clicked() && !selected {
            app.navigate(route, &ctx);
        }
    }
    ui.spacing_mut().item_spacing.x = old_gap;
    // The last tab already leaves a gap. Keep the extra space for search
    // when the header is narrow enough to shorten the placeholder.
    if ui.available_width() >= 400.0 {
        ui.add_space(metrics::GAP);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_player_leaves_room_for_the_toolbar_and_volume() {
        for x in [980.0, 1024.0, 1200.0, 1280.0, 1440.0, 1920.0, 3840.0] {
            let controls = width(x) - 2.0 * metrics::DECK_INSET as f32;
            assert!(x - width(x) - 2.0 * metrics::GUTTER as f32 >= 660.0);
            assert!(controls - 3.0 * (metrics::ICON_TARGET + 6.0) >= 102.0);
            assert!(controls - 4.0 * (metrics::ICON_TARGET + 6.0) >= 64.0);
            assert!((controls - metrics::ICON_TARGET) * 0.25 >= 40.0);
        }
    }
}
