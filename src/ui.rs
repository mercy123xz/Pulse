//! Everything you see: sidebar, top bar, pages, the player bar and pop-ups.

use crate::app::{App, Page, Remote, Repeat, Route};
use crate::audio::LoadState;
use crate::deezer::{AlbumInfo, ArtistInfo, PlaylistInfo, Track};
use crate::i18n::tr;
use crate::theme::*;
use crate::widgets::*;

pub mod crop;
mod deck;
mod diag_page;
pub mod intro;
mod lyrics_page;
pub mod mini;
mod online;
mod personal;
pub mod pick_artists;
pub mod setup;
mod settings_page;
mod song_page;

use egui::{Align, Align2, Color32, CornerRadius, Frame, Key, Layout, Margin, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;
pub use personal::ProfileForm;

pub fn draw(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if app.setup.is_some() {
        ui.painter().rect_filled(ui.max_rect(), CornerRadius::ZERO, pal().bg);
        setup::show(app, &ctx);
        return;
    }
    if app.intro.is_none() { shortcuts(app, &ctx); }
    let lay = *layout();
    let pt = parts();

    let sidebar_fill = pt.sidebar.fill.unwrap_or(pal().sidebar);
    if lay.lights {
        egui::Panel::top("lights").exact_size(LIGHTS_HEIGHT).frame(Frame::new().fill(sidebar_fill)).show_separator_line(false).show(ui, lights_strip);
    }
    let side_player = !app.saved.settings.bottom_player;
    let header_margin = Margin::symmetric(metrics::GUTTER, 0);
    if side_player {
        deck::panel(app, ui);
    } else {
        let player_fill = pt.player_bar.fill.unwrap_or(pal().player);
        let compact = compact_sidebar();
        let player = egui::Panel::bottom("player")
            .exact_size(metrics::PLAYER)
            .frame(Frame::new().fill(player_fill).inner_margin(Margin::symmetric(pt.player_bar.padding.map_or(metrics::GUTTER, |v| v as i8), 0)))
            .show_separator_line(false)
            .show(ui, |ui| player_bar(app, ui));
        let top_line = pt.player_bar.border.unwrap_or(Stroke::new(1.0, pal().border));
        ui.painter().hline(player.response.rect.x_range(), player.response.rect.top(), top_line);

        let pad = pt.sidebar.padding.unwrap_or(12.0) as i8;
        let side = egui::Panel::left("sidebar")
            .exact_size(if compact { 80.0 } else { metrics::NAV_WIDTH })
            .resizable(false)
            .frame(Frame::new().fill(sidebar_fill).inner_margin(Margin { left: pad, right: pad, top: 0, bottom: 12 }))
            .show_separator_line(false)
            .show(ui, |ui| sidebar(app, ui));
        if !lay.inset || pt.sidebar.border.is_some() {
            let edge = pt.sidebar.border.unwrap_or(Stroke::new(1.0, pal().border));
            ui.painter().vline(side.response.rect.right() - 0.5, side.response.rect.y_range(), edge);
        }
    }
    // The header spans the lyrics pane too. This keeps search and the destinations
    // at their usual positions as the panel opens and closes.
    if side_player || !lay.inset {
        let header_fill = pt.header.fill.unwrap_or(pal().bg);
        let top = egui::Panel::top("topbar")
            .exact_size(metrics::HEADER)
            .frame(Frame::new().fill(header_fill).inner_margin(header_margin))
            .show_separator_line(false)
            .show(ui, |ui| top_bar(app, ui));
        let edge = pt.header.border.unwrap_or(Stroke::new(1.0, pal().border));
        ui.painter().hline(top.response.rect.x_range(), top.response.rect.bottom() - 0.5, edge);
    }
    // Lyrics beside whatever page is open.
    if lyrics_page::panel_open(app, ui.ctx()) {
        let panel = egui::Panel::right("lyrics_panel")
            .exact_size(lyrics_page::PANEL_WIDTH)
            .resizable(false)
            .frame(Frame::new().fill(sidebar_fill).inner_margin(Margin { left: 16, right: 14, top: 16, bottom: 0 }))
            .show_separator_line(false)
            .show(ui, |ui| lyrics_page::lyrics_panel(app, ui));
        if !lay.inset {
            ui.painter().vline(panel.response.rect.left(), panel.response.rect.y_range(), Stroke::new(1.0, pal().border));
        }
    }

    if lay.inset {
        // The main area floats as a rounded panel; the window behind it uses the sidebar color.
        egui::CentralPanel::default().frame(Frame::new().fill(sidebar_fill).inner_margin(Margin { left: 0, right: 8, top: 8, bottom: 8 })).show(ui, |ui| {
            Frame::new().fill(pal().bg).corner_radius(r_lg()).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                paint_backdrop(app, ui, ui.max_rect(), r_lg(), Some(sidebar_fill));
                if !side_player {
                    Frame::new().fill(pt.header.fill.unwrap_or(Color32::TRANSPARENT)).corner_radius(r_lg()).inner_margin(header_margin).show(ui, |ui| {
                        ui.set_height(metrics::HEADER);
                        ui.set_width(ui.available_width());
                        top_bar(app, ui);
                    });
                }
                main_scroll(app, ui);
            });
        });
    } else {
        egui::CentralPanel::default().frame(Frame::new().fill(pal().bg)).show(ui, |ui| {
            paint_backdrop(app, ui, ui.max_rect(), CornerRadius::ZERO, None);
            main_scroll(app, ui);
        });
    }

    dialogs(app, &ctx);
    toast(app, &ctx);
    intro::show(app, &ctx);
}

/// What the player bar says while a song loads.
fn loading_text(msg: &str) -> String {
    match msg.rsplit_once(' ').filter(|(_, pct)| pct.ends_with('%')) {
        Some((_, pct)) => format!("{} {pct}", tr("Loading…")),
        None => tr("Loading…").to_string(),
    }
}

/// The song-colored glows behind the main area, for themes that ask for them.
fn paint_backdrop(app: &mut App, ui: &Ui, rect: Rect, radius: CornerRadius, outside: Option<Color32>) {
    if !layout().backdrop || !crate::perf::on(crate::perf::Extra::ListArtwork) || crate::perf::software() {
        return;
    }
    let cover = app.current.as_ref().and_then(|t| t.art_small()).map(str::to_owned);
    app.backdrop.set_cover(cover.as_deref(), ui.ctx());
    let playing = app.is_playing();
    let moving = playing && app.saved.settings.moving_background && !reduce_motion();
    app.backdrop.paint(ui, rect, radius, outside, moving);
}

/// A strip above the page while an update is ready, downloading or installing.
fn update_banner(app: &mut App, ui: &mut Ui) {
    use crate::update::Status;
    let ctx = ui.ctx().clone();
    let (text, progress, actions) = match &app.updater.status {
        Status::Available(r) if !app.updater.banner_closed => (format!("{} {} {}", tr("Pulse"), r.version, tr("is available.")), None, true),
        Status::Downloading(r, p) => {
            let p = p.lock().map(|v| *v).unwrap_or(0.0);
            (format!("{} {}… {:.0}%", tr("Downloading Pulse"), r.version, p * 100.0), Some(p), false)
        }
        Status::Installing => (tr("Installing the update. Pulse restarts in a moment.").to_string(), None, false),
        Status::InstallFailed(_, e) if !app.updater.banner_closed => (e.clone(), None, true),
        _ => return,
    };
    let failed = matches!(app.updater.status, Status::InstallFailed(..));
    let frame = Frame::new()
        .fill(pal().surface)
        .stroke(Stroke::new(1.0, pal().accent.gamma_multiply(0.6)))
        .corner_radius(r_md())
        .inner_margin(Margin::symmetric(14, 8))
        .outer_margin(Margin { left: metrics::GUTTER, right: metrics::GUTTER, top: 4, bottom: 6 });
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.allocate_ui_with_layout(vec2(ui.available_width(), 30.0), Layout::left_to_right(Align::Center), |ui| {
            let glyph = if failed { egui_phosphor::regular::WARNING } else { egui_phosphor::regular::ARROW_CIRCLE_UP };
            ui.label(RichText::new(glyph).size(18.0).color(pal().accent));
            ui.label(RichText::new(text).font(med(13.5)).color(pal().text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if actions {
                    if icon_button(ui, egui_phosphor::regular::X, 16.0, pal().text_muted, "Not now").clicked() {
                        app.updater.banner_closed = true;
                    }
                    let label = if failed { tr("Try again") } else { tr("Update now") };
                    if dialog_button(ui, label, true, true).clicked() {
                        app.start_update(&ctx);
                    }
                    let page = match &app.updater.status {
                        Status::Available(r) | Status::InstallFailed(r, _) => r.page.clone(),
                        _ => String::new(),
                    };
                    if dialog_button(ui, "What's new", false, true).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(page));
                    }
                } else if let Some(p) = progress {
                    ui.add(egui::ProgressBar::new(p).desired_width(160.0).desired_height(6.0).fill(pal().accent));
                } else {
                    ui.add(egui::Spinner::new().size(16.0).color(pal().accent));
                }
            });
        });
    });
}

fn main_scroll(app: &mut App, ui: &mut Ui) {
    update_banner(app, ui);
    let mut settings = None;
    let library = LIKED_TABS.iter().any(|(r, _)| *r == app.route);
    let sticky = library || app.route == Route::Settings;
    let pad = metrics::GUTTER;
    if sticky {
        Frame::new().inner_margin(Margin { left: pad, right: pad, top: 20, bottom: 8 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if library { liked_tabs(app, ui); } else { settings = Some(settings_page::tabs(ui)); }
        });
    }
    // Route identity preserves scroll position without allocating a string each frame.
    let page_key = egui::Id::new(("page", &app.route, settings));
    egui::ScrollArea::vertical().id_salt(page_key).auto_shrink(false).show(ui, |ui| {
        let top = if sticky { 4 } else { 20 };
        Frame::new().inner_margin(Margin { left: pad, right: pad, top, bottom: 32 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            page(app, ui, settings);
        });
    });
}

fn shortcuts(app: &mut App, ctx: &egui::Context) {
    use egui::Modifiers;
    let typing = ctx.egui_wants_keyboard_input();
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
        app.focus_search = true;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::G)) {
        app.toggle_gaming(ctx);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::M)) {
        app.saved.settings.mini_open = !app.saved.settings.mini_open;
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::ArrowRight)) {
        app.next(ctx);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::ArrowLeft)) {
        app.previous(ctx);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowLeft)) {
        app.go_back(ctx);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowRight)) {
        app.go_forward(ctx);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::ArrowUp)) {
        app.set_volume(app.saved.volume + 0.1);
    }
    if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::ArrowDown)) {
        app.set_volume(app.saved.volume - 0.1);
    }
    if !typing {
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Space)) {
            app.toggle_play(ctx);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::S)) {
            app.toggle_shuffle();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::R)) {
            app.cycle_repeat();
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::L)) {
            lyrics_page::toggle(app, ctx);
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::M)) {
            app.toggle_mute();
        }
    }
    // Mouse "back" / "forward" side buttons
    if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra1)) {
        app.go_back(ctx);
    }
    if ctx.input(|i| i.pointer.button_pressed(egui::PointerButton::Extra2)) {
        app.go_forward(ctx);
    }
}

// ---------------------------------------------------------------------------
// Sidebar
// ---------------------------------------------------------------------------

fn sidebar(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let compact = compact_sidebar();

    ui.spacing_mut().item_spacing.y = 2.0;
    let (brand, _) = ui.allocate_exact_size(vec2(ui.available_width(), metrics::HEADER), Sense::hover());
    let mark = if compact { brand.center() } else { brand.left_center() + vec2(24.0, 0.0) };
    pulse_mark(ui.painter(), mark, 26.0, pal().accent_soft);
    if !compact {
        ui.painter().text(mark + vec2(22.0, 0.0), Align2::LEFT_CENTER, "Pulse", heavy(22.0), pal().text);
    }
    ui.add_space(12.0);
    if nav_item(ui, icon::HOUSE, "Home", app.route == Route::Home, None).clicked() {
        app.navigate(Route::Home, &ctx);
    }
    if nav_item(ui, icon::FIRE, "Charts", app.route == Route::Charts, None).clicked() {
        app.navigate(Route::Charts, &ctx);
    }

    ui.add_space(14.0);
    nav_heading(ui, "Library");
    // One row for everything you've liked; songs, albums, playlists and artists are tabs on its page.
    let in_liked = LIKED_TABS.iter().any(|(r, _)| *r == app.route);
    if nav_item(ui, icon::HEART, "Liked", in_liked, None).clicked() && !in_liked {
        app.navigate(Route::Liked, &ctx);
    }
    if nav_item(ui, icon::CLOCK_COUNTER_CLOCKWISE, "Recently Played", app.route == Route::Recent, None).clicked() {
        app.navigate(Route::Recent, &ctx);
    }
    let upcoming = app.queue.len().saturating_sub(app.queue_pos + 1);
    if nav_item(ui, icon::QUEUE, "Queue", app.route == Route::Queue, Some(upcoming)).clicked() {
        app.navigate(Route::Queue, &ctx);
    }
    if app.saved.settings.show_local_files
        && nav_item(ui, icon::FOLDER_SIMPLE, "Local Files", app.route == Route::LocalFiles, None).clicked()
    {
        app.navigate(Route::LocalFiles, &ctx);
    }
    playlist_navigation(app, ui, compact, false);
}

/// Available space belongs to the playlists. The playing track stays outside the scroll area.
fn playlist_navigation(app: &mut App, ui: &mut Ui, compact: bool, side_player: bool) {
    let ctx = ui.ctx().clone();
    // Download progress
    if let Some((t, _)) = app.downloading.first()
        && !compact
    {
        // One line for everything downloading now: the first song's name and how far along they are together.
        let p = app.downloading.iter().map(|(_, p)| *p.lock().unwrap()).sum::<f32>() / app.downloading.len() as f32;
        let left = app.download_queue.len() + app.downloading.len() - 1;
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            ui.spinner();
            let more = if left > 0 { format!(" (+{left})") } else { String::new() };
            ui.add(egui::Label::new(RichText::new(format!("{} {:.0}% · {}{more}", tr("Downloading…"), p * 100.0, t.title)).font(regular(metrics::META)).color(pal().text_muted)).truncate());
        });
    }

    ui.add_space(if side_player { 8.0 } else { 14.0 });
    if compact {
        nav_heading(ui, "Playlists");
        if nav_item(ui, icon::PLUS, "Create playlist", false, None).clicked() {
            app.new_playlist = Some((String::new(), vec![]));
        }
        if nav_item(ui, icon::ARROW_SQUARE_IN, "Import playlist", false, None).clicked() {
            app.import_open = true;
        }
    } else {
        ui.horizontal(|ui| {
            ui.set_height(metrics::ICON_TARGET);
            ui.add_space(12.0);
            let (size, color) = if side_player { (metrics::BODY, pal().text) } else { (metrics::META, pal().text_faint) };
            ui.label(RichText::new(tr("Playlists")).font(semi(size)).color(color));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_button(ui, icon::PLUS, 14.0, pal().text_muted, tr("Create playlist")).clicked() {
                    app.new_playlist = Some((String::new(), vec![]));
                }
                if icon_button(ui, icon::ARROW_SQUARE_IN, 14.0, pal().text_muted, tr("Import playlist")).clicked() {
                    app.import_open = true;
                }
            });
        });
    }
    // Blossom-style themes: a big cover of the current song at the bottom of the sidebar. In a
    // short window it shrinks so the playlists keep most of the room, and goes when it'd be tiny.
    let footer = if side_player { 0.0 } else if compact { 60.0 } else { 52.0 };
    let art_side = ui.available_width().min((ui.available_height() - footer) * 0.4);
    let big_art = !side_player && !compact && layout().now_playing_art == crate::theme::NowPlayingArt::SidebarLarge && app.current.is_some() && art_side >= 96.0;
    let art_h = if big_art { art_side + 12.0 } else { 0.0 };

    egui::ScrollArea::vertical().id_salt("sidebar_playlists").auto_shrink([false, true]).max_height((ui.available_height() - art_h - footer).max(24.0)).show(ui, |ui| {
        if side_player && app.saved.settings.show_local_files
            && nav_item_art(ui, None, icon::FOLDER_SIMPLE, "Local Files", app.route == Route::LocalFiles, None, false).clicked()
        {
            app.navigate(Route::LocalFiles, &ctx);
        }
        if app.saved.playlists.is_empty() && !compact
            && nav_item_art(ui, None, icon::PLUS, "Create playlist", false, None, false).clicked()
        {
            app.new_playlist = Some((String::new(), vec![]));
        }
        for i in 0..app.saved.playlists.len() {
            let list = &app.saved.playlists[i];
            let name = list.name.clone();
            let custom = list.cover.as_deref().map(crate::settings::file_uri);
            let art = PlaylistCover::choose(custom.as_deref(), &list.tracks, side_player && deck::short(ui));
            let resp = nav_item_art(ui, art, icon::PLAYLIST, &name, app.route == Route::Local(i), None, compact);
            if resp.clicked() {
                app.navigate(Route::Local(i), &ctx);
            }
            resp.context_menu(|ui| {
                menu_begin(ui);
                if menu_item(ui, icon::PENCIL_SIMPLE, "Rename") {
                    app.rename_playlist = Some((i, name.clone()));
                }
                if menu_item(ui, icon::SHARE_FAT, "Copy share code") {
                    app.share_playlist(i, &ctx);
                }
                menu_separator(ui);
                if menu_item(ui, icon::TRASH, "Delete") {
                    app.confirm_delete = Some(i);
                }
            });
        }
    });
    if side_player { return; }
    ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
        if nav_item(ui, icon::GEAR_SIX, "Settings", app.route == Route::Settings, None).clicked() {
            app.navigate(Route::Settings, &ctx);
        }
        if big_art && let Some(t) = app.current.clone() {
            ui.add_space(8.0);
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(art_side), Sense::click());
            artwork(ui, r, t.art_big(), r_lg());
            a11y(ui, &resp, egui::WidgetType::Button, || format!("{}: {} by {}", tr("Now playing"), t.title, t.all_artists()));
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.navigate(Route::Queue, &ctx);
            }
        }
    });
}

/// The pages behind the sidebar's one "Liked" row, as tabs.
const LIKED_TABS: [(Route, &str); 4] = [(Route::Liked, "Songs"), (Route::LikedAlbums, "Albums"), (Route::LikedPlaylists, "Playlists"), (Route::FollowedArtists, "Artists")];

fn liked_tabs(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let s = &app.saved;
    let counts = [s.liked.len(), s.liked_albums.len(), s.liked_playlists.len(), s.followed_artists.len()];
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = metrics::SECTION;
        ui.label(RichText::new(tr("Liked")).font(heavy(metrics::TITLE)));
        for ((route, label), n) in LIKED_TABS.into_iter().zip(counts) {
            if tab(ui, &format!("{} {n}", tr(label)), app.route == route).clicked() && app.route != route {
                app.navigate(route, &ctx);
            }
        }
    });
}

/// True when the theme wants an icon-only sidebar.
fn compact_sidebar() -> bool {
    layout().sidebar == crate::theme::SidebarStyle::Icons
}

fn nav_heading(ui: &mut Ui, text: &str) {
    if compact_sidebar() {
        ui.add_space(4.0);
        ui.separator();
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(12.0);
        ui.label(RichText::new(tr(text)).font(semi(metrics::META)).color(pal().text_faint));
    });
    ui.add_space(4.0);
}

fn nav_item(ui: &mut Ui, glyph: &str, label: &str, selected: bool, badge: Option<usize>) -> egui::Response {
    nav_item_art(ui, None, glyph, label, selected, badge, compact_sidebar())
}

/// A sidebar row. With `art` (a playlist's cover, the Liked Songs heart) the picture
/// takes the icon's place.
fn nav_item_art(ui: &mut Ui, art: Option<PlaylistCover<'_>>, glyph: &str, label: &str, selected: bool, badge: Option<usize>, compact: bool) -> egui::Response {
    if compact {
        // Shorter words fit under the icons; the full name is in the tooltip.
        let full = tr(label);
        let short = tr(match label {
            "Recently Played" => "Recent",
            "Local Files" => "Files",
            "Create playlist" => "New",
            "Import playlist" => "Import",
            other => other,
        });
        // Icon over a small label, so the narrow sidebar still says what each button is.
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, full));
        focus_ring(ui, &resp);
        let fill = if selected {
            pal().surface_active
        } else if resp.hot() {
            pal().surface_hover
        } else {
            Color32::TRANSPARENT
        };
        ui.painter().rect_filled(rect, r_md(), fill);
        let top = pos2(rect.center().x, rect.top() + 14.0);
        if let Some(cover) = art {
            cover.paint(ui, Rect::from_center_size(top, Vec2::splat(24.0)), CornerRadius::same(5));
        } else {
            let (font, col) = if selected { (filled_icon(19.0), pal().accent_soft) } else { (regular(19.0), pal().text_muted) };
            paint_icon(ui.painter(), top, glyph, font, col);
        }
        let text_col = if selected || resp.hot() { pal().text } else { pal().text_muted };
        let g = one_line(ui, short, med(11.0), text_col, rect.width() - 2.0);
        ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - 3.0 - g.size().y), g, text_col);
        return resp.on_hover_text(full).on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    let label = tr(label);
    let h = if art.is_some() { 42.0 } else { metrics::CONTROL };
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, label));
    if resp.hot() || (selected && is_light(pal())) || (art.is_some() && selected) {
        ui.painter().rect_filled(rect, r_md(), if selected { pal().surface_active } else { pal().surface_hover });
    }
    focus_ring(ui, &resp);
    let inset_art = art.is_some() && !deck::short(ui);
    let icon_c = pos2(rect.left() + if inset_art { 26.0 } else { 22.0 }, rect.center().y);
    let text_col = if selected || resp.hot() { pal().text } else { pal().text_muted };
    if let Some(cover) = art {
        cover.paint(ui, Rect::from_center_size(icon_c, Vec2::splat(28.0)), r_sm());
    } else {
        let font = if selected { filled_icon(19.0) } else { regular(19.0) };
        paint_icon(ui.painter(), icon_c, glyph, font, text_col);
    }
    let tx = rect.left() + if inset_art { 52.0 } else { 46.0 };
    let max_w = rect.right() - tx - if badge.is_some_and(|n| n > 0) { 44.0 } else { 8.0 };
    let font = if selected { semi(metrics::BODY) } else { med(metrics::BODY) };
    let g = one_line(ui, label, font, text_col, max_w);
    let truncated = g.elided;
    ui.painter().galley(pos2(tx, rect.center().y - g.size().y / 2.0), g, text_col);
    let resp = if truncated { resp.on_hover_text(label) } else { resp };
    if let Some(n) = badge.filter(|n| *n > 0) {
        // Hovered/selected rows have a lighter background, where faint text would be too dim.
        let badge_col = if selected || resp.hot() { pal().text_muted } else { pal().text_faint };
        ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, n.to_string(), regular(metrics::META), badge_col);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// Top bar: back/forward + search
// ---------------------------------------------------------------------------

/// One line in the search dropdown.
enum Suggestion {
    Recent(String),
    /// A search to finish what you're typing.
    Query(String),
    Pick(Box<crate::suggest::Pick>),
}

/// Under the search box while it's in use. Empty: your recent searches. While typing:
/// searches that finish what you typed (yours, then what other people search for), then
/// the artist you most likely mean and a mix of their music, with what's in your library
/// first (see `suggest`). ↑/↓ choose, Enter opens. True if Enter picked a suggestion.
fn search_dropdown(app: &mut App, ui: &mut Ui, pill: Rect, edit: &egui::Response) -> bool {
    use crate::suggest::Pick;
    let ctx = ui.ctx().clone();
    let area_id = egui::Id::new("search_dropdown");
    let last_rect: Option<Rect> = ui.data(|d| d.get_temp(area_id.with("rect")));
    let over = last_rect.is_some_and(|r| ui.rect_contains_pointer(r) || ctx.pointer_hover_pos().is_some_and(|p| r.contains(p)));
    // Developer check: PULSE_DEBUG_DROPDOWN keeps it open for screenshots.
    if !edit.has_focus() && !over && std::env::var_os("PULSE_DEBUG_DROPDOWN").is_none() {
        ui.data_mut(|d| {
            d.remove::<Rect>(area_id.with("rect"));
            d.remove::<f64>(area_id.with("opened")); // so it drops in again next time
        });
        return false;
    }
    let q = app.search_text.trim().to_string();
    if !q.is_empty() {
        app.want_popular_searches(&q, &ctx);
    }
    let lib = app.taste(&ctx);
    let mut items: Vec<Suggestion> = vec![];
    if q.is_empty() {
        for r in &app.saved.recent_searches {
            items.push(Suggestion::Recent(r.clone()));
        }
    } else {
        let results = app.search_results_for(&q);
        let popular = app.popular_searches.get(&q.to_lowercase()).map(Vec::as_slice).unwrap_or(&[]);
        for c in crate::suggest::completions(&q, &app.saved.recent_searches, popular, results, 4) {
            items.push(Suggestion::Query(c));
        }
        if let Some(r) = results {
            for p in crate::suggest::picks(&q, r, &lib, 6) {
                items.push(Suggestion::Pick(Box::new(p)));
            }
        }
    }
    let saved: Vec<bool> = items.iter().map(|s| matches!(s, Suggestion::Pick(p) if p.saved(&lib))).collect();
    drop(lib);
    let searching = !q.is_empty()
        && !items.iter().any(|s| matches!(s, Suggestion::Pick(_)))
        && (app.search_edited_at.is_some() || matches!(app.cache.get(&format!("search:{q}")), Some(Remote::Loading)));
    if items.is_empty() && !searching {
        return false;
    }
    // Keyboard choice.
    let sel_id = area_id.with("sel");
    let mut sel: Option<usize> = ui.data(|d| d.get_temp(sel_id)).flatten();
    if edit.has_focus() {
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowDown)) {
            sel = Some(sel.map_or(0, |s| (s + 1).min(items.len().saturating_sub(1))));
        }
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)) {
            sel = sel.and_then(|s| s.checked_sub(1));
        }
    }
    sel = sel.filter(|s| *s < items.len());
    let mut chosen: Option<usize> = None;
    // The Follow / save button on a row (pressed without opening the row).
    let mut toggled: Option<usize> = None;
    let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if enter {
        chosen = sel;
    }
    let mut clear_history = false;
    // The × on a recent search: forget just that one.
    let mut forget: Option<usize> = None;
    // It drops into place below the search box as it fades in (at once with Reduce motion,
    // in Gaming Mode and in Ultra-low).
    let now = ui.input(|i| i.time);
    let opened = ui.data_mut(|d| *d.get_temp_mut_or(area_id.with("opened"), now));
    let t = if crate::theme::reduce_motion() { 1.0 } else { ((now - opened) / 0.14).clamp(0.0, 1.0) as f32 };
    let shown = 1.0 - (1.0 - t).powi(3);
    if shown < 1.0 {
        ctx.request_repaint();
    }
    let width = pill.width().max(416.0).min(ctx.content_rect().width() - 32.0);
    let at = pos2(pill.right() - width, pill.bottom() + 8.0 - (1.0 - shown) * 6.0);
    let area = egui::Area::new(area_id).order(egui::Order::Foreground).fixed_pos(at).show(&ctx, |ui| {
        if shown < 1.0 {
            ui.multiply_opacity(shown);
        }
        // Keep suggestion text and the clear-history action readable on narrow windows.
        let panel = Frame::menu(ui.style())
            .inner_margin(8)
            .corner_radius(CornerRadius::same(14))
            .stroke(Stroke::new(1.0, pal().border))
            .shadow(egui::Shadow { offset: [0, 12], blur: 32, spread: 0, color: Color32::from_black_alpha(110) });
        panel.show(ui, |ui| {
            ui.set_width(width - 16.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            if q.is_empty() {
                // "Recent searches", and a quiet "Clear history" button across from it.
                let (head, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
                ui.painter().text(pos2(head.left() + 10.0, head.center().y), Align2::LEFT_CENTER, tr("Recent searches"), semi(13.5), pal().text);
                let label = ui.painter().layout_no_wrap(tr("Clear history").to_owned(), med(12.0), pal().text_muted);
                let b = Rect::from_min_size(pos2(head.right() - label.size().x - 20.0 - 4.0, head.center().y - 13.0), vec2(label.size().x + 20.0, 26.0));
                let br = ui.interact(b, area_id.with("clear"), Sense::click());
                a11y(ui, &br, egui::WidgetType::Button, || tr("Clear history").to_owned());
                if br.hot() {
                    ui.painter().rect_filled(b, CornerRadius::same(13), pal().surface_hover);
                }
                ui.painter().galley(b.center() - label.size() / 2.0, label, if br.hot() { pal().text } else { pal().text_muted });
                if br.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    clear_history = true;
                }
                ui.add_space(2.0);
            }
            for (k, s) in items.iter().enumerate() {
                // A thin line between the searches and the results.
                if k > 0 && matches!(s, Suggestion::Pick(_)) && matches!(items[k - 1], Suggestion::Query(_)) {
                    ui.add_space(4.0);
                    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().hline(line.x_range().shrink(8.0), line.center().y, Stroke::new(1.0, pal().border));
                    ui.add_space(4.0);
                }
                let height = match s {
                    Suggestion::Pick(_) => 52.0,
                    Suggestion::Recent(_) => 44.0,
                    Suggestion::Query(_) => 36.0,
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
                // The whole row counts as pointed at, the × on it included.
                let hot = (hover_fx() && ui.rect_contains_pointer(rect)) || sel == Some(k);
                let fade = ui.ctx().animate_bool(area_id.with(("hot", k)), hot);
                if fade > 0.0 {
                    ui.painter().rect_filled(rect, r_md(), pal().surface_hover.gamma_multiply(fade));
                }
                let mut x = rect.left() + 8.0;
                let mut right = rect.right() - 8.0;
                match s {
                    Suggestion::Recent(text) => {
                        // The clock in a rounded tile, the search itself at full strength, and
                        // an × (while pointed at) to forget it.
                        let tile = Rect::from_min_size(pos2(x, rect.center().y - 16.0), Vec2::splat(32.0));
                        ui.painter().rect_filled(tile, CornerRadius::same(8), pal().surface_active);
                        paint_icon(ui.painter(), tile.center(), icon::CLOCK_COUNTER_CLOCKWISE, regular(16.0), if hot { pal().text } else { pal().text_muted });
                        x = tile.right() + 12.0;
                        if hot {
                            let b = Rect::from_center_size(pos2(right - 13.0, rect.center().y), Vec2::splat(28.0));
                            let br = ui.interact(b, area_id.with(("forget", k)), Sense::click());
                            a11y(ui, &br, egui::WidgetType::Button, || format!("{} {text}", tr("Remove")));
                            if br.hot() {
                                ui.painter().circle_filled(b.center(), 14.0, pal().surface_active);
                            }
                            paint_icon(ui.painter(), b.center(), icon::X, regular(14.0), if br.hot() { pal().text } else { pal().text_muted });
                            if br.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                forget = Some(k);
                            }
                            right = b.left() - 6.0;
                        }
                        paint_line(ui, pos2(x, rect.center().y - 9.0), text, med(14.0), pal().text, right - x);
                    }
                    Suggestion::Query(text) => {
                        paint_icon(ui.painter(), pos2(x + 9.0, rect.center().y), icon::MAGNIFYING_GLASS, regular(15.0), pal().text_muted);
                        x += 30.0;
                        // What you typed in bold, the rest plain, like music apps.
                        let typed = text.len().min(q.len());
                        let bold = text.get(..typed).filter(|p| crate::app::fold(p) == crate::app::fold(&q)).map(|_| typed).unwrap_or(0);
                        let mut job = egui::text::LayoutJob::default();
                        job.append(&text[..bold], 0.0, egui::TextFormat::simple(semi(13.5), pal().text));
                        job.append(&text[bold..], 0.0, egui::TextFormat::simple(regular(13.5), pal().text_muted));
                        let g = ui.painter().layout_job(job);
                        ui.painter().galley(pos2(x, rect.center().y - g.size().y / 2.0), g, pal().text);
                    }
                    Suggestion::Pick(p) => {
                        let (title, sub, art, round) = match p.as_ref() {
                            Pick::Artist(a) => (a.name.clone(), tr("Artist").to_string(), a.picture.clone(), true),
                            Pick::Album(a) => {
                                (a.title.clone(), format!("{} • {}", tr(a.kind()), a.artist.name), a.cover_small.clone().or(a.cover.clone()), false)
                            }
                            Pick::Playlist(p) => (p.title.clone(), format!("{} • {}", tr("Playlist"), p.creator), p.picture.clone(), false),
                            Pick::Song(t) => (t.title.clone(), format!("{} • {}", tr("Song"), t.all_artists()), t.art_small().map(str::to_owned), false),
                        };
                        let r = Rect::from_min_size(pos2(x, rect.center().y - 20.0), Vec2::splat(40.0));
                        artwork(ui, r, art.as_deref(), if round { CornerRadius::same(20) } else { r_sm() });
                        x += 52.0;
                        // Right side: Follow for artists, add / saved for the rest.
                        let on = saved[k];
                        if let Pick::Artist(_) = p.as_ref() {
                            let b = Rect::from_center_size(pos2(right - 42.0, rect.center().y), vec2(84.0, 30.0));
                            let br = ui.interact(b, area_id.with(("follow", k)), Sense::click());
                            ui.painter().rect_stroke(
                                b,
                                CornerRadius::same(15),
                                Stroke::new(1.0, if br.hot() { pal().text } else { pal().text_faint }),
                                egui::StrokeKind::Inside,
                            );
                            ui.painter().text(b.center(), Align2::CENTER_CENTER, tr(if on { "Following" } else { "Follow" }), semi(12.0), pal().text);
                            if br.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                toggled = Some(k);
                            }
                            right = b.left() - 10.0;
                        } else {
                            let b = Rect::from_center_size(pos2(right - 12.0, rect.center().y), Vec2::splat(26.0));
                            let br = ui.interact(b, area_id.with(("save", k)), Sense::click());
                            let (glyph, font, col) = if on {
                                (icon::CHECK_CIRCLE, filled_icon(20.0), pal().accent_soft)
                            } else {
                                (icon::PLUS_CIRCLE, regular(20.0), if br.hot() { pal().text } else { pal().text_muted })
                            };
                            paint_icon(ui.painter(), b.center(), glyph, font, col);
                            let tip = tr(if on { "Remove from your library" } else { "Save to your library" });
                            if br.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                toggled = Some(k);
                            }
                            right = b.left() - 8.0;
                        }
                        let w = right - x;
                        paint_line(ui, pos2(x, rect.center().y - 16.0), &title, med(13.5), pal().text, w);
                        paint_line(ui, pos2(x, rect.center().y + 2.0), &sub, regular(12.0), pal().text_muted, w);
                    }
                }
                if toggled != Some(k) && forget != Some(k) && resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    chosen = Some(k);
                }
            }
            if searching {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.add_space(10.0);
                    ui.spinner();
                    ui.label(RichText::new(tr("Searching…")).font(regular(12.5)).color(pal().text_muted));
                });
            }
        });
    });
    ui.data_mut(|d| {
        d.insert_temp(area_id.with("rect"), area.response.rect);
        d.insert_temp(sel_id, sel);
    });
    if clear_history {
        app.saved.recent_searches.clear();
    }
    if let Some(k) = forget
        && let Suggestion::Recent(r) = &items[k]
    {
        app.saved.recent_searches.retain(|s| s != r);
        return false;
    }
    if let Some(k) = toggled
        && let Suggestion::Pick(p) = &items[k]
    {
        match p.as_ref() {
            Pick::Artist(a) => app.toggle_follow(a, &ctx),
            Pick::Album(a) => app.toggle_album(a, &ctx),
            Pick::Playlist(pl) => app.toggle_playlist(pl, &ctx),
            Pick::Song(t) => app.toggle_like(t, &ctx),
        }
        return false;
    }
    let Some(k) = chosen else { return false };
    ui.data_mut(|d| d.insert_temp(sel_id, None::<usize>));
    ui.data_mut(|d| d.remove::<Rect>(area_id.with("rect")));
    ui.memory_mut(|m| m.surrender_focus(edit.id));
    match &items[k] {
        Suggestion::Recent(r) | Suggestion::Query(r) => {
            app.search_text = r.clone();
            app.search_edited_at = None;
            app.remember_search(r);
            app.submit_search(&ctx);
        }
        Suggestion::Pick(p) => {
            app.remember_search(&q);
            match p.as_ref() {
                Pick::Artist(a) => app.navigate(Route::Artist(a.id.clone()), &ctx),
                Pick::Album(a) => app.navigate(Route::Album(a.id.clone()), &ctx),
                Pick::Playlist(pl) => app.navigate(Route::Playlist(pl.id.clone()), &ctx),
                Pick::Song(t) => app.open_song(t, &ctx),
            }
        }
    }
    true
}

fn history_buttons(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    for (back, enabled, glyph, tip) in [
        (true, app.can_go_back(), icon::CARET_LEFT, "Back"),
        (false, app.can_go_forward(), icon::CARET_RIGHT, "Forward"),
    ] {
        let color = if enabled { pal().text } else { pal().text_faint };
        if ui.add_enabled_ui(enabled, |ui| icon_button(ui, glyph, 17.0, color, tr(tip))).inner.clicked() {
            if back { app.go_back(&ctx); } else { app.go_forward(&ctx); }
        }
    }
}

fn top_bar(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.horizontal_centered(|ui| {
        let side_player = !app.saved.settings.bottom_player;
        if side_player {
            deck::destinations(app, ui);
        } else {
            history_buttons(app, ui);
            ui.add_space(10.0);
        }

        // One consistent focus edge, with the full field including padding clickable.
        let show_scheme = app.theme_has_light_and_dark() && (!side_player || ui.available_width() >= 320.0);
        let reserve = (if side_player { 192.0 } else { 144.0 }) - if show_scheme { 0.0 } else { 46.0 };
        let available = ui.available_width() - reserve;
        let w = available.clamp(128.0, 476.0);
        if side_player && available > w { ui.add_space(available - w); }
        let (rect, pill) = ui.allocate_exact_size(vec2(w, 38.0), Sense::click().difference(Sense::focusable_noninteractive()));
        let id = egui::Id::new("search_box");
        let focused = ui.memory(|m| m.has_focus(id));
        let hot = focused || (hover_fx() && ui.rect_contains_pointer(rect));
        let stroke = if focused { Stroke::new(1.5, pal().accent_soft) } else { Stroke::new(1.0, if hot { pal().text_faint } else { control_edge() }) };
        ui.painter().rect(rect, control_radius(), if hot { pal().surface_hover } else { pal().surface }, stroke, egui::StrokeKind::Inside);
        paint_icon(ui.painter(), pos2(rect.left() + 21.0, rect.center().y), icon::MAGNIFYING_GLASS, regular(17.0), if focused { pal().text } else { pal().text_muted });
        // A click anywhere on the pill (the icon, the padding) starts typing.
        if pill.on_hover_cursor(egui::CursorIcon::Text).clicked() {
            ui.memory_mut(|m| m.request_focus(id));
        }

        let show_key = !focused && app.search_text.is_empty() && w >= 340.0;
        let trailing = if show_key { 64.0 } else if app.search_text.is_empty() { 12.0 } else { 40.0 };
        let edit_rect = Rect::from_min_max(pos2(rect.left() + 40.0, rect.top()), pos2(rect.right() - trailing, rect.bottom()));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(edit_rect).layout(Layout::left_to_right(Align::Center)));
        let resp = child.add(
            egui::TextEdit::singleline(&mut app.search_text)
                .id(id)
                .frame(Frame::NONE)
                .hint_text(RichText::new(tr(if w < 330.0 { "Search" } else { "Search songs, artists, albums" })).color(pal().text_faint))
                .font(regular(14.0))
                .desired_width(edit_rect.width())
                .vertical_align(Align::Center),
        );
        if app.focus_search {
            resp.request_focus();
            app.focus_search = false;
        }
        if resp.changed() {
            app.search_edited_at = Some(ui.input(|i| i.time));
        }
        let picked = search_dropdown(app, ui, rect, &resp);
        if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !picked {
            app.search_edited_at = None;
            let q = app.search_text.trim().to_string();
            app.remember_search(&q);
            app.submit_search(&ctx);
        }
        // Clear button, or the Ctrl K shortcut as a little key cap.
        let right = pos2(rect.right() - 14.0, rect.center().y);
        if !app.search_text.is_empty() {
            let r = Rect::from_center_size(right - vec2(10.0, 0.0), Vec2::splat(26.0));
            let c = ui.interact(r, id.with("clear"), Sense::click());
            a11y(ui, &c, egui::WidgetType::Button, || tr("Clear search").to_owned());
            if c.hot() {
                ui.painter().circle_filled(r.center(), 13.0, pal().surface_active);
            }
            paint_icon(ui.painter(), r.center(), icon::X, regular(14.0), if c.hot() { pal().text } else { pal().text_muted });
            if c.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                app.search_text.clear();
                ui.memory_mut(|m| m.request_focus(id));
            }
        } else if show_key {
            let keycap = Rect::from_min_max(pos2(right.x - 44.0, right.y - 11.0), pos2(right.x, right.y + 11.0));
            ui.painter().rect(keycap, CornerRadius::same(6), pal().surface_active, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
            paint_icon(ui.painter(), keycap.center(), "Ctrl K", med(11.5), pal().text_muted);
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            // Your profile picture: opens your profile.
            let (r, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
            personal::avatar(ui, r, app);
            if app.route == Route::Profile || resp.hot() {
                ui.painter().circle_stroke(r.center(), 18.0, Stroke::new(2.0, pal().accent_soft));
            }
            let who = if app.saved.profile.name.is_empty() { tr("Profile").to_string() } else { app.saved.profile.name.clone() };
            a11y(ui, &resp, egui::WidgetType::Button, || who.clone());
            focus_ring(ui, &resp);
            if resp.on_hover_text(&who).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                if app.saved.profile.created == 0 {
                    app.profile_editing = Some(ProfileForm { welcome: true, ..Default::default() });
                } else {
                    app.navigate(Route::Profile, &ctx);
                }
            }
            ui.add_space(6.0);
            if side_player && top_icon(ui, icon::GEAR_SIX, app.route == Route::Settings, tr("Settings")).clicked() {
                app.navigate(Route::Settings, &ctx);
            }
            // Gaming Mode: one click on or off; the tooltip says what's paused.
            let mode = crate::perf::mode();
            let gaming = mode != crate::perf::Mode::Normal;
            let tip = if gaming {
                let off: Vec<&str> = crate::perf::switched_off().into_iter().map(|e| tr(e.label())).collect();
                format!("{} (Ctrl+G)\n{}\n• {}", tr(mode.label()), tr("Paused while it's on (music plays the same):"), off.join("\n• "))
            } else {
                format!("{} (Ctrl+G)", tr("Gaming Mode: pause the extras while you play"))
            };
            if top_icon(ui, icon::GAME_CONTROLLER, gaming, &tip).clicked() {
                app.toggle_gaming(&ctx);
            }
            if show_scheme {
                let (glyph, tip) = if app.saved.light_mode { (icon::MOON, "Switch to dark mode") } else { (icon::SUN, "Switch to light mode") };
                if top_icon(ui, glyph, false, tr(tip)).clicked() {
                    app.toggle_theme(&ctx);
                }
            }
        });
    });
}

/// A round icon button for the top bar. It stays lit while its mode is on; the tooltip (its
/// screen-reader name too) says what it does.
fn top_icon(ui: &mut Ui, glyph: &str, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::click());
    a11y(ui, &resp, egui::WidgetType::Button, || tip.lines().next().unwrap_or(tip).to_owned());
    let hovered = resp.hot();
    let h = ui.ctx().animate_bool_with_time(resp.id.with("hover_fade"), hovered && hover_fx(), motion(0.12));
    if on && glyph == icon::GAME_CONTROLLER && !deck::short(ui) {
        active_dot(ui, &resp);
    } else if on {
        ui.painter().circle_filled(rect.center(), 19.0, pal().surface_active);
    } else if h > 0.0 {
        ui.painter().circle_filled(rect.center(), 15.0 + 4.0 * h, pal().surface_hover.gamma_multiply(h));
    }
    let col = if on { pal().accent_soft } else { pal().text_muted.lerp_to_gamma(pal().text, h) };
    paint_icon(ui.painter(), rect.center(), glyph, regular(19.0), col);
    resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand)
}

// ---------------------------------------------------------------------------
// Pages
// ---------------------------------------------------------------------------

fn page(app: &mut App, ui: &mut Ui, settings: Option<settings_page::SettingsTab>) {
    match app.route.clone() {
        Route::Home => home(app, ui),
        Route::Charts => charts(app, ui),
        Route::Search(q) => search(app, ui, &q),
        Route::Playlist(_) => remote_playlist(app, ui),
        Route::Album(_) => album_page(app, ui),
        Route::Artist(_) => artist(app, ui),
        Route::Settings => settings_page::settings_page(app, ui, settings.unwrap_or_default()),
        Route::Diagnostics => diag_page::diagnostics_page(app, ui),
        Route::Mix(id) => personal::mix_page(app, ui, &id),
        Route::Song(id) => song_page::song_page(app, ui, &id),
        Route::Profile => personal::profile_page(app, ui),
        Route::Public(_) => online::public_page(app, ui),
        Route::User(_) => online::user_page(app, ui),
        Route::LocalFiles => {
            if app.local_scanning && app.local_files.is_empty() {
                page_title(ui, "Local Files", None);
                skeleton_rows(ui, 8);
            } else {
                let tracks = app.local_files.clone();
                let dir = crate::settings::music_dir().map(|d| d.display().to_string()).unwrap_or_default();
                local_collection(app, ui, "Local Files", &dir, icon::FOLDER_SIMPLE, &tracks, None);
            }
        }
        Route::Liked => {
            let tracks = app.liked_snapshot();
            let sub = song_count(tracks.len());
            local_collection(app, ui, "Liked Songs", &sub, icon::HEART, &tracks, None);
        }
        Route::LikedAlbums => {
            let list = app.saved.liked_albums.clone();
            if list.is_empty() {
                empty_state(ui, icon::VINYL_RECORD, "No liked albums yet", "Tap the heart on an album's page to save it here.", None);
            } else {
                album_grid(app, ui, &list, None);
            }
        }
        Route::FollowedArtists => {
            let list = app.saved.followed_artists.clone();
            if list.is_empty() {
                empty_state(ui, icon::USER, "You're not following anyone yet", "Press Follow on an artist's page or in search to see them here.", None);
            } else {
                artist_grid(app, ui, &list, None);
            }
        }
        Route::LikedPlaylists => {
            let list = app.saved.liked_playlists.clone();
            if list.is_empty() {
                empty_state(ui, icon::PLAYLIST, "No liked playlists yet", "Tap the heart on a playlist's page to save it here.", None);
            } else {
                playlist_grid(app, ui, &list, None);
            }
        }
        Route::Recent => {
            let tracks = app.saved.recent.clone();
            local_collection(app, ui, "Recently Played", "Your last 50 songs, stored only on this computer", icon::CLOCK_COUNTER_CLOCKWISE, &tracks, None);
            if !tracks.is_empty() {
                ui.add_space(12.0);
                if ghost_button(ui, icon::TRASH, "Clear history").clicked() {
                    app.saved.recent.clear();
                }
            }
        }
        Route::Local(i) => {
            if let Some(p) = app.saved.playlists.get(i) {
                let name = p.name.clone();
                let tracks = p.tracks.clone();
                let sub = format!("{} · {}", song_count(tracks.len()), total_time(&tracks));
                local_collection(app, ui, &name, &sub, icon::PLAYLIST, &tracks, Some(i));
            }
        }
        Route::Queue => queue_page(app, ui),
        Route::Lyrics => lyrics_page::lyrics_page(app, ui),
    }
}

/// Helper that draws a loading / error state, and returns the page when ready.
fn with_remote(app: &mut App, ui: &mut Ui, f: impl FnOnce(&mut App, &mut Ui, &Page)) {
    let Some(key) = app.route_key() else { return };
    if !app.cache.contains_key(&key) {
        let ctx = ui.ctx().clone();
        app.ensure_loaded(&ctx);
    }
    // Temporarily take the page out of the cache so `f` can mutate `app`.
    match app.cache.remove(&key) {
        Some(Remote::Ready(page)) => {
            f(app, ui, &page);
            app.cache.entry(key).or_insert(Remote::Ready(page));
        }
        Some(Remote::Failed(e)) => {
            if empty_state(ui, icon::WARNING_CIRCLE, "Something went wrong", &e, Some("Try again")) {
                let ctx = ui.ctx().clone();
                app.retry(&ctx);
            } else {
                app.cache.insert(key, Remote::Failed(e));
            }
        }
        Some(Remote::Loading) | None => {
            app.cache.insert(key, Remote::Loading);
            ui.add_space(24.0);
            skeleton_rows(ui, 10);
        }
    }
}

fn table_ctx<'a>(app: &'a App, names: &'a [String]) -> TableCtx<'a> {
    TableCtx {
        now_playing: app.current.as_ref().map(|t| t.id.as_str()),
        is_playing: app.is_playing(),
        liked: &app.liked_ids,
        all_liked: app.route == Route::Liked,
        playlists: names,
        removable: false,
        queue_mode: false,
        downloads: &app.saved.downloads,
        added: None,
        views: None,
        highlight: app.highlight.as_ref().map(|(id, at)| (id.as_str(), *at)),
        selection: (app.selection.0.as_str(), &app.selection.1),
        compact: false,
        album_artist: None,
    }
}

fn album_tracks(app: &mut App, ui: &mut Ui, salt: &str, tracks: &[Track], artist: &str) {
    app.ensure_featured(tracks);
    let names = app.playlist_names();
    let mut cx = table_ctx(app, &names);
    cx.album_artist = Some(artist);
    let mut events = Vec::new();
    track_table(ui, salt, tracks, &cx, &mut events);
    app.handle_events(events, tracks, ui.ctx());
}

/// Draws a track table and applies whatever the user clicked.
fn tracks_block(app: &mut App, ui: &mut Ui, salt: &str, tracks: &[Track]) {
    tracks_block_ex(app, ui, salt, tracks, false);
}

/// Compact previews have no header, extra metadata or row numbers.
fn tracks_block_ex(app: &mut App, ui: &mut Ui, salt: &str, tracks: &[Track], compact: bool) {
    let show_views = !compact && app.route != Route::Home && ui.available_width() >= 640.0;
    if show_views { app.ensure_views(tracks); }
    app.ensure_featured(tracks);
    let names = app.playlist_names();
    let mut ev = vec![];
    let mut cx = table_ctx(app, &names);
    if show_views && tracks.iter().any(|t| app.saved.views.contains_key(&t.id)) {
        cx.views = Some(&app.saved.views);
    }
    cx.compact = compact;
    cx.all_liked |= salt == "home_liked";
    track_table(ui, salt, tracks, &cx, &mut ev);
    let ctx = ui.ctx().clone();
    app.handle_events(ev, tracks, &ctx);
}

fn page_title(ui: &mut Ui, title: &str, subtitle: Option<&str>) {
    let (title, subtitle) = (tr(title), subtitle.map(tr));
    ui.label(RichText::new(title).font(heavy(metrics::TITLE)));
    if let Some(s) = subtitle {
        ui.add_space(2.0);
        ui.label(RichText::new(s).color(pal().text_muted));
    }
    ui.add_space(8.0);
}

fn home(app: &mut App, ui: &mut Ui) {
    let personal = personal::home(app, ui);
    with_remote(app, ui, |app, ui, page| {
        let Page::Home(chart) = page else { return };
        let album_first = !personal && !chart.albums.is_empty();
        if album_first {
            page_title(ui, "Popular albums", None);
            album_grid(app, ui, &chart.albums, Some(1));
        }
        for (k, row) in chart.for_you.iter().enumerate() {
            suggestion_row(app, ui, &format!("home_for_you_{k}"), row);
        }
        if section_title(ui, "Top songs right now", Some("See all")) {
            app.chart_genre = (0, "All genres".into());
            let ctx = ui.ctx().clone();
            app.navigate(Route::Charts, &ctx);
        }
        tracks_block(app, ui, "home_top", &chart.tracks[..chart.tracks.len().min(6)]);
        if !chart.for_you.is_empty() {
            return;
        }
        if !album_first && !chart.albums.is_empty() {
            section_title(ui, "Popular albums", None);
            album_grid(app, ui, &chart.albums, Some(2));
        }
        if !chart.artists.is_empty() {
            section_title(ui, "Popular artists", None);
            artist_grid(app, ui, &chart.artists, Some(1));
        }
        if !chart.playlists.is_empty() {
            section_title(ui, "Popular playlists", None);
            playlist_grid(app, ui, &chart.playlists, Some(1));
        }
    });
}

/// One row of suggestions: artists that listeners of X also play, or songs like Y.
fn suggestion_row(app: &mut App, ui: &mut Ui, salt: &str, row: &crate::deezer::Suggestion) {
    match row {
        crate::deezer::Suggestion::AlsoListen(name, artists) => {
            section_title(ui, &tr("Listeners of {} also listen to").replace("{}", name), None);
            artist_grid(app, ui, artists, Some(1));
        }
        crate::deezer::Suggestion::SongsLike(name, tracks) => {
            section_title(ui, &tr("Songs like {}").replace("{}", name), None);
            tracks_block(app, ui, salt, &tracks[..tracks.len().min(10)]);
        }
    }
}

/// "Play" pressed on a card: open the page and start playing once its songs load.
fn open_and_play(app: &mut App, route: Route, ctx: &egui::Context) {
    app.navigate(route, ctx);
    app.play_when_ready = Some(app.route.clone());
}

/// Consume exactly one request after the destination's tracks have loaded.
fn autoplay_page(app: &mut App, ctx: &egui::Context, tracks: &[Track]) {
    if app.play_when_ready.as_ref() != Some(&app.route) { return; }
    app.play_when_ready = None;
    if tracks.is_empty() { return; }
    if app.current_from_here(tracks) {
        if !app.is_playing() { app.toggle_play(ctx); }
    } else {
        app.play_list(tracks, 0, ctx);
    }
}

fn album_grid(app: &mut App, ui: &mut Ui, albums: &[AlbumInfo], rows: Option<usize>) {
    let ctx = ui.ctx().clone();
    let mut action = None;
    let mut preview = None;
    card_grid(ui, albums, rows, |ui, w, a| {
        let on_artist = matches!(app.route, Route::Artist(_));
        let sub = if on_artist {
            release_line(a)
        } else if app.route == Route::Home && !a.artist.name.is_empty() {
            a.artist.name.clone()
        } else {
            let kind = tr(a.kind());
            let mut sub = a.year().map_or_else(|| kind.to_owned(), |y| format!("{y} · {kind}"));
            if !a.artist.name.is_empty() { sub = format!("{sub} · {}", a.artist.name); }
            sub
        };
        let info = CardInfo { id: egui::Id::new(("album", &a.id)), art: a.cover.as_deref(), title: &a.title, subtitle: sub, round: false };
        match card(ui, w, &info) {
            CardClick::Open => action = Some((a.id.clone(), false)),
            CardClick::Play => action = Some((a.id.clone(), true)),
            CardClick::Preview => preview = Some(a.id.clone()),
            CardClick::None => {}
        }
    });
    if let Some(id) = preview {
        app.preload(Route::Album(id), &ctx);
    }
    match action {
        Some((id, false)) => app.navigate(Route::Album(id), &ctx),
        Some((id, true)) => open_and_play(app, Route::Album(id), &ctx),
        None => {}
    }
}

fn playlist_grid(app: &mut App, ui: &mut Ui, playlists: &[PlaylistInfo], rows: Option<usize>) {
    let ctx = ui.ctx().clone();
    let mut action = None;
    let mut preview = None;
    card_grid(ui, playlists, rows, |ui, w, p| {
        let sub = if !p.creator.is_empty() {
            format!("Playlist · {}", p.creator)
        } else if p.nb_tracks > 0 {
            song_count(p.nb_tracks as usize)
        } else {
            "Playlist".to_string()
        };
        let info = CardInfo { id: egui::Id::new(("pl", &p.id)), art: p.picture.as_deref(), title: &p.title, subtitle: sub, round: false };
        match card(ui, w, &info) {
            CardClick::Open => action = Some((p.id.clone(), false)),
            CardClick::Play => action = Some((p.id.clone(), true)),
            CardClick::Preview => preview = Some(p.id.clone()),
            CardClick::None => {}
        }
    });
    // Pulse playlists (public ones) and Deezer's.
    let route = |id: String| match id.strip_prefix(crate::account::PREFIX) {
        Some(p) => Route::Public(p.to_string()),
        None => Route::Playlist(id),
    };
    if let Some(id) = preview {
        app.preload(route(id), &ctx);
    }
    match action {
        Some((id, false)) => app.navigate(route(id), &ctx),
        Some((id, true)) => open_and_play(app, route(id), &ctx),
        None => {}
    }
}

/// Cards for remembered places (home page, profile).
fn album_grid_visits(app: &mut App, ui: &mut Ui, items: &[crate::app::Visit], rows: Option<usize>) {
    let ctx = ui.ctx().clone();
    let mut action = None;
    let mut preview = None;
    card_grid(ui, items, rows, |ui, w, v| {
        let current = match &v.place {
            crate::app::Place::Yours(name) => app.saved.playlists.iter().position(|p| p.name == *name).and_then(|i| app.playlist_art(i)),
            _ => None,
        };
        let art = if v.place == crate::app::Place::Liked { Some(LIKED_ART) } else { current.as_deref().or(v.image.as_deref()) };
        // Normalize stored artist mixes created by older versions.
        let title = match &v.place {
            crate::app::Place::Mix(id) => app
                .saved
                .played_artists
                .iter()
                .find(|a| a.place == crate::app::Place::Artist(id.clone()))
                .map(|a| personal::mix_title(&a.title))
                .unwrap_or_else(|| v.title.clone()),
            _ => v.title.clone(),
        };
        let info = CardInfo {
            id: egui::Id::new(("visit", &v.place)),
            art,
            title: &title,
            subtitle: tr(&v.subtitle).to_string(),
            round: v.round,
        };
        match card(ui, w, &info) {
            CardClick::Open => action = Some((v.place.clone(), false)),
            CardClick::Play => action = Some((v.place.clone(), true)),
            CardClick::Preview => preview = Some(v.place.clone()),
            CardClick::None => {}
        }
    });
    if let Some(route) = preview.and_then(|p| app.route_for(&p)) {
        app.preload(route, &ctx);
    }
    if let Some((place, play)) = action
        && let Some(route) = app.route_for(&place)
    {
        if play { open_and_play(app, route, &ctx) } else { app.navigate(route, &ctx) }
    }
}

fn artist_grid(app: &mut App, ui: &mut Ui, artists: &[ArtistInfo], rows: Option<usize>) {
    let ctx = ui.ctx().clone();
    // Small copies of an artist's page (Deezer lists some artists twice) aren't shown once
    // Pulse knows about them: opening one opens the main page anyway.
    let kept: Vec<ArtistInfo>;
    let artists = if artists.iter().any(|a| app.artist_alias.contains_key(&a.id)) {
        kept = artists.iter().filter(|a| !app.artist_alias.contains_key(&a.id)).cloned().collect();
        &kept[..]
    } else {
        artists
    };
    let mut open = None;
    let mut radio = None;
    let mut preview = None;
    card_grid(ui, artists, rows, |ui, w, a| {
        let sub = if a.fans > 0 { tr("{} fans").replace("{}", &fmt_count(a.fans)) } else { tr("Artist").into() };
        let info = CardInfo { id: egui::Id::new(("artist", &a.id)), art: a.picture.as_deref(), title: &a.name, subtitle: sub, round: true };
        match card(ui, w, &info) {
            CardClick::Open => open = Some(a.id.clone()),
            // The play button on an artist starts their radio.
            CardClick::Play => radio = Some(a.id.clone()),
            CardClick::Preview => preview = Some(a.id.clone()),
            CardClick::None => {}
        }
    });
    if let Some(id) = preview {
        app.preload(Route::Artist(id), &ctx);
    }
    if let Some(id) = open {
        app.navigate(Route::Artist(id), &ctx);
    }
    if let Some(id) = radio {
        open_and_play(app, Route::Mix(id), &ctx);
    }
}

fn charts(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Charts")).font(heavy(metrics::TITLE)));
        ui.add_space(8.0);
        ui.spacing_mut().interact_size.y = metrics::ICON_TARGET;
        egui::ComboBox::from_id_salt("genre")
            .selected_text(RichText::new(tr(&app.chart_genre.1)).font(med(13.0)))
            .width(200.0)
            .height(420.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(app.chart_genre.0 == 0, tr("All genres")).clicked() {
                    app.chart_genre = (0, "All genres".into());
                }
                for (id, name) in crate::deezer::GENRES {
                    if ui.selectable_label(app.chart_genre.0 == *id, tr(name)).clicked() {
                        app.chart_genre = (*id, name.to_string());
                    }
                }
            });
    });
    app.ensure_loaded(&ctx);
    ui.add_space(12.0);

    with_remote(app, ui, |app, ui, page| {
        let Page::Tracks(tracks) = page else { return };
        if tracks.is_empty() {
            empty_state(ui, icon::MUSIC_NOTES, "Nothing here yet", "No chart for this genre right now.", None);
            return;
        }
        action_row(app, ui, tracks);
        tracks_block(app, ui, "charts", tracks);
    });
}

fn shuffle_play(app: &mut App, tracks: &[Track], ctx: &egui::Context) {
    if !app.saved.shuffle {
        app.saved.shuffle = true;
    }
    let mut start = rand::random_range(0..tracks.len().max(1));
    // Not the song already playing: that would only pause it.
    if tracks.len() > 1 && app.current.as_ref().is_some_and(|c| c.id == tracks[start].id) {
        start = (start + 1) % tracks.len();
    }
    app.play_list(tracks, start, ctx);
}

/// A compact leading result with an explicit play action.
fn search_top_card(app: &mut App, ui: &mut Ui, artist: Option<&ArtistInfo>, tracks: &[Track]) {
    let Some((name, kind, art)) = artist.map(|a| (a.name.as_str(), "Artist", a.picture.as_deref()))
        .or_else(|| tracks.first().map(|t| (t.title.as_str(), "Song", t.art_big()))) else { return };
    // The same height as the four songs beside it, so the two sit level.
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 4.0 * 56.0), Sense::click());
    let hot = hover_fx() && (response.hovered() || ui.rect_contains_pointer(rect));
    ui.painter().rect_filled(rect, r_lg(), if hot { pal().surface_hover } else { pal().surface });
    let size = 104.0;
    let art_rect = Rect::from_min_size(rect.min + vec2(20.0, 20.0), Vec2::splat(size));
    let radius = if artist.is_some() { CornerRadius::same(52) } else { r_md() };
    if artist.is_some() && art.is_none_or(|url| url.is_empty()) {
        artist_monogram(ui, art_rect, name, radius);
    } else {
        artwork(ui, art_rect, art, radius);
    }
    let text_w = rect.width() - 88.0;
    let title = one_line(ui, name, heavy(if rect.width() < 300.0 { metrics::HEADING } else { metrics::TITLE }), pal().text, text_w);
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if title.elided { response.clone().on_hover_text(name); }
    ui.painter().galley(pos2(rect.left() + 20.0, art_rect.bottom() + 16.0), title, pal().text);
    paint_line(ui, pos2(rect.left() + 20.0, art_rect.bottom() + 54.0), tr(kind), regular(13.0), pal().text_muted, text_w);
    // Play: in the corner, a little bigger when you point at the card.
    let grow = ui.ctx().animate_bool_with_time(response.id.with("grow"), hot, motion(0.12));
    let button = Rect::from_center_size(pos2(rect.right() - 44.0, rect.bottom() - 44.0), Vec2::splat(48.0));
    let play = ui.interact(button, response.id.with("play"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let (fill, ink) = play_colors();
    ui.painter().circle_filled(button.center(), 22.0 + 2.0 * grow, fill);
    paint_icon(ui.painter(), button.center(), icon::PLAY, filled_icon(20.0), ink);
    a11y(ui, &response, egui::WidgetType::Button, || format!("{}, {}", name, tr(kind)));
    a11y(ui, &play, egui::WidgetType::Button, || format!("{} {}", tr("Play"), name));
    let ctx = ui.ctx().clone();
    if play.clicked() {
        if let Some(a) = artist { open_and_play(app, Route::Mix(a.id.clone()), &ctx); }
        else { app.play_list(tracks, 0, &ctx); }
    } else if response.clicked() {
        if let Some(a) = artist { app.navigate(Route::Artist(a.id.clone()), &ctx); }
        else if let Some(t) = tracks.first() { app.navigate(Route::Song(t.id.clone()), &ctx); }
    }
}
fn search(app: &mut App, ui: &mut Ui, q: &str) {
    let query = q;
    with_remote(app, ui, |app, ui, page| {
        let Page::Search(r) = page else { return };
        if r.is_empty() {
            empty_state(ui, icon::MAGNIFYING_GLASS, "No results", "Try different words or check the spelling.", None);
            return;
        }
        let ctx = ui.ctx().clone();
        // Local tabs filter the same result set without issuing a new search.
        let id = egui::Id::new(("search_filter", &query));
        let mut filter: u8 = ui.data(|d| d.get_temp(id).unwrap_or(0));
        let kind = |a: &AlbumInfo| a.kind();
        let albums: Vec<AlbumInfo> = r.albums.iter().filter(|a| matches!(kind(a), "Album" | "Compilation")).cloned().collect();
        let eps: Vec<AlbumInfo> = r.albums.iter().filter(|a| kind(a) == "EP").cloned().collect();
        let singles: Vec<AlbumInfo> = r.albums.iter().filter(|a| kind(a) == "Single").cloned().collect();
        let chips: [(u8, &str, bool); 7] = [
            (0, "All", true),
            (1, "Songs", !r.tracks.is_empty()),
            (2, "Artists", !r.artists.is_empty()),
            (3, "Albums", !albums.is_empty()),
            (4, "EPs", !eps.is_empty()),
            (5, "Singles", !singles.is_empty()),
            (6, "Playlists", !r.playlists.is_empty()),
        ];
        if !chips.iter().any(|&(i, _, any)| i == filter && any) { filter = 0; }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = metrics::SECTION;
            let heading = if app.search_text.trim() == q { tr("Results") } else { q };
            ui.add(egui::Label::new(RichText::new(heading).font(heavy(metrics::TITLE))).truncate());
            for (n, label, any) in chips {
                if any && tab(ui, tr(label), filter == n).clicked() {
                    filter = n;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(id, filter));
        let all = filter == 0;

        // Chosen with your taste when the search ran (`Taste::finish`).
        let top_artist = r.around.as_ref().map(|a| &a.artist);
        let top_fans = top_artist.map_or(0, |a| a.fans);
        let artists: Vec<ArtistInfo> = r.artists.iter().filter(|a| {
            if crate::deezer::cover_act(&a.name) { return false; }
            if let Some(top) = top_artist {
                if a.id != top.id && a.name.contains(',') && a.name.to_lowercase().contains(&top.name.to_lowercase()) { return false; }
                if a.id != top.id && top_fans >= 100 && a.fans < top_fans / 100 { return false; }
            }
            true
        }).cloned().collect();
        if all && (top_artist.is_some() || !r.tracks.is_empty()) {
            let total = ui.available_width();
            let left = (total * 0.36).max(220.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = metrics::GAP;
                ui.allocate_ui_with_layout(vec2(left, 0.0), Layout::top_down(Align::Min), |ui| {
                    section_title(ui, "Top result", None);
                    search_top_card(app, ui, top_artist, &r.tracks);
                });
                ui.allocate_ui_with_layout(vec2((total - left - metrics::GAP).max(0.0), 0.0), Layout::top_down(Align::Min), |ui| {
                    if !r.tracks.is_empty() {
                        if section_title(ui, "Songs", (r.tracks.len() > 4).then_some("See all")) {
                            ui.data_mut(|d| d.insert_temp(id, 1u8));
                        }
                        tracks_block_ex(app, ui, "search_top_tracks", &r.tracks[..r.tracks.len().min(4)], true);
                    }
                });
            });
        }
        if (all || filter == 2) && !artists.is_empty() {
            let rest: Vec<ArtistInfo> = artists.iter().filter(|a| !all || top_artist.is_none_or(|top| top.id != a.id)).cloned().collect();
            if !rest.is_empty() {
                if all {
                    if section_title(ui, "Artists", (rest.len() > grid_columns(ui.available_width(), rest.len())).then_some("See all")) {
                        ui.data_mut(|d| d.insert_temp(id, 2u8));
                    }
                } else {
                    ui.add_space(metrics::GAP);
                }
                artist_grid(app, ui, &rest, if all { Some(1) } else { None });
            }
        }
        // The top songs start loading once the results have stayed up for a moment
        // (not for every letter while you type), so the one you press plays at once.
        if !r.tracks.is_empty() {
            let key = egui::Id::new(("search_warm", &query));
            let now = ui.input(|i| i.time);
            let since: f64 = ui.data_mut(|d| *d.get_temp_mut_or(key, now));
            if now - since >= 0.3 {
                app.warm_list(&r.tracks);
            } else {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
            }
        }
        if filter == 1 && !r.tracks.is_empty() {
            ui.add_space(metrics::GAP);
            tracks_block(app, ui, "search_tracks", &r.tracks);
        }
        // Searched for an artist (who their listeners play is in the artists row): songs by
        // others that sound like theirs.
        if let Some(a) = &r.around
            && (all || filter == 1)
            && a.songs_like.len() >= 3
        {
            section_title(ui, &tr("Songs like {}").replace("{}", &a.artist.name), None);
            tracks_block(app, ui, "search_like", &a.songs_like[..a.songs_like.len().min(10)]);
        }
        for (n, title, list) in [(3, "Albums", &albums), (4, "EPs", &eps), (5, "Singles", &singles)] {
            if (all || filter == n) && !list.is_empty() {
                if all {
                    if section_title(ui, title, (list.len() > grid_columns(ui.available_width(), list.len())).then_some("See all")) {
                        ui.data_mut(|d| d.insert_temp(id, n));
                    }
                } else {
                    ui.add_space(metrics::GAP);
                }
                album_grid(app, ui, list, if all { Some(1) } else { None });
            }
        }
        // Searched for a song by name and artist: songs by others like it.
        if let Some((title, songs)) = &r.like_song
            && (all || filter == 1)
        {
            section_title(ui, &tr("Songs like {}").replace("{}", title), None);
            tracks_block(app, ui, "search_like_song", &songs[..songs.len().min(10)]);
        }
        if all && !r.users.is_empty() {
            section_title(ui, "Profiles", None);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                for u in r.users.iter().take(8) {
                    if ghost_button(ui, icon::USER, &format!("@{}", u.username)).clicked() {
                        app.navigate(Route::User(u.username.clone()), &ctx);
                    }
                }
            });
        }
        if (all || filter == 6) && !r.playlists.is_empty() {
            if all {
                if section_title(ui, "Playlists", (r.playlists.len() > grid_columns(ui.available_width(), r.playlists.len())).then_some("See all")) {
                    ui.data_mut(|d| d.insert_temp(id, 6u8));
                }
            } else {
                ui.add_space(metrics::GAP);
            }
            playlist_grid(app, ui, &r.playlists, if all { Some(1) } else { None });
        }
    });
}

/// Artwork and metadata for playlists, artists, albums and songs.
struct Hero<'a> {
    /// Your own playlist: the title and cover can be clicked to change them.
    editable: bool,
    kind: &'a str,
    title: &'a str,
    subtitle: &'a str,
    art: Option<&'a str>,
    glyph: &'a str,
    round: bool,
    banner: Option<&'a str>,
    /// Clickable names shown before the subtitle (the artists of an album or song).
    links: &'a [&'a str],
}

/// What was clicked in an editable hero.
#[derive(Default)]
struct HeroClicks {
    title: bool,
    art: Option<egui::Response>,
    /// Which of `links` was clicked.
    link: Option<usize>,
}

fn hero(ui: &mut Ui, h: &Hero) -> HeroClicks {
    hero_with_cover(ui, h, h.art.map(PlaylistCover::Single))
}

fn hero_with_cover(ui: &mut Ui, h: &Hero, cover: Option<PlaylistCover<'_>>) -> HeroClicks {
    let mut clicks = HeroClicks::default();
    let style = &parts().hero;
    let hero_r = style.radius.map(CornerRadius::same).unwrap_or(r_lg());
    // Full-bleed themes show an artist's photo across the whole header.
    let full_bleed = layout().hero == crate::theme::HeroStyle::FullBleed && h.round && h.art.is_some();
    if full_bleed {
        return hero_full_bleed(ui, h, hero_r);
    }
    let inset = if h.banner.is_some() || style.fill.is_some() || style.border.is_some() { metrics::GAP } else { 0.0 };
    let art_size = if ui.available_width() < 760.0 { 96.0 } else { 112.0 };
    let height = art_size + inset * 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let (on, muted) = match (style.color, h.banner) {
        (Some(c), _) => (c, c.gamma_multiply(0.8)),
        (None, Some(_)) => (ON_DARK, ON_DARK_MUTED),
        (None, None) => (pal().text, pal().text_muted),
    };
    if h.banner.is_some() {
        artwork_cover(ui, rect, h.banner, hero_r, 0.4);
        ui.painter().rect_filled(rect, hero_r, Color32::from_black_alpha(175));
    } else if let Some(fill) = style.fill {
        ui.painter().rect_filled(rect, hero_r, fill);
    }
    if let Some(b) = style.border {
        ui.painter().rect_stroke(rect, hero_r, b, egui::StrokeKind::Inside);
    }
    let rect = rect.shrink(inset);
    let art_rect = Rect::from_min_size(rect.min, Vec2::splat(art_size));
    let radius = if h.round { CornerRadius::same((art_size / 2.0) as u8) } else { r_md() };
    if let Some(art) = cover {
        art.paint(ui, art_rect, radius);
    } else {
        ui.painter().rect_filled(art_rect, radius, pal().surface_hover);
        paint_icon(ui.painter(), art_rect.center(), h.glyph, regular(36.0), pal().text_muted);
    }
    if h.editable {
        let r = ui.interact(art_rect, ui.id().with("hero_art"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        a11y(ui, &r, egui::WidgetType::Button, || tr("Change cover").to_owned());
        if r.hot() {
            ui.painter().rect_filled(art_rect, radius, Color32::from_black_alpha(155));
            paint_icon(ui.painter(), art_rect.center(), icon::PENCIL_SIMPLE, regular(28.0), Color32::WHITE);
        }
        clicks.art = Some(r.on_hover_text(tr("Change cover")));
    }
    let tx = art_rect.right() + metrics::GAP;
    let tw = (rect.right() - tx).max(1.0);
    let title = if style.uppercase == Some(true) { h.title.to_uppercase() } else { h.title.to_string() };
    let size = style.font_size.unwrap_or(metrics::TITLE);
    let font = if style.bold == Some(false) { semi(size) } else { heavy(size) };
    let tg = one_line(ui, &title, font, on, tw);
    let title_rect = Rect::from_min_size(pos2(tx, rect.center().y - tg.size().y / 2.0), tg.size());
    paint_line(ui, pos2(tx, title_rect.top() - 22.0), tr(h.kind), med(metrics::META), muted, tw);
    let clipped = tg.elided;
    ui.painter().galley(title_rect.min, tg, on);
    let id = ui.id().with("hero_title");
    if h.editable {
        let r = ui.interact(title_rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        a11y(ui, &r, egui::WidgetType::Button, || format!("{}: {}", tr("Rename"), h.title));
        if r.hot() {
            ui.painter().hline(title_rect.x_range(), title_rect.bottom(), Stroke::new(1.0, on));
        }
        clicks.title = r.on_hover_text(format!("{} · {}", h.title, tr("Rename"))).clicked();
    } else if clipped {
        ui.interact(title_rect, id, Sense::hover()).on_hover_text(h.title);
    }
    let y = title_rect.bottom() + 4.0;
    let mut sx = tx;
    for (i, name) in h.links.iter().enumerate() {
        if rect.right() - sx < 32.0 { break; }
        if i > 0 {
            sx = paint_line(ui, pos2(sx, y), ", ", regular(metrics::BODY), muted, tw).right();
        }
        let r = link_text(ui, ui.id().with(("hero_link", i)), pos2(sx, y), name, semi(metrics::BODY), on, rect.right() - sx);
        if r.clicked() { clicks.link = Some(i); }
        sx = r.rect.right();
    }
    if rect.right() - sx > 16.0 {
        paint_line(ui, pos2(sx, y), h.subtitle, regular(metrics::BODY), muted, rect.right() - sx);
    }
    ui.add_space(metrics::GAP - ui.spacing().item_spacing.y);
    clicks
}

/// Header with a full-width photo (themes with `hero = "fullbleed"`, artist pages).
fn hero_full_bleed(ui: &mut Ui, h: &Hero, radius: CornerRadius) -> HeroClicks {
    ui.add_space(8.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 260.0), Sense::hover());
    // Deezer's biggest artist photo is 1000 px square. Stretching it across a wide banner
    // made it blurry, so it's never drawn wider than its own pixels: on wide windows it sits
    // on the right and fades into a dark fill on the left.
    let base = Color32::from_rgb(14, 13, 20).lerp_to_gamma(pal().accent, 0.10);
    ui.painter().rect_filled(rect, radius, base);
    let ppp = ui.ctx().pixels_per_point();
    let photo_w = rect.width().min((1000.0 / ppp).max(rect.height()));
    let photo = Rect::from_min_max(pos2(rect.right() - photo_w, rect.top()), rect.max);
    let covers_all = photo_w >= rect.width() - 0.5;
    let pr = if covers_all { radius } else { CornerRadius { nw: 0, sw: 0, ne: radius.ne, se: radius.se } };
    // Crop to the banner's shape, keeping a little more of the top, where faces usually are.
    artwork_cover(ui, photo, h.art, pr, 0.35);
    if !covers_all {
        let fade = Rect::from_min_size(photo.min, vec2(photo_w * 0.45, photo.height()));
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(fade.left_top(), base);
        mesh.colored_vertex(fade.right_top(), Color32::TRANSPARENT);
        mesh.colored_vertex(fade.left_bottom(), base);
        mesh.colored_vertex(fade.right_bottom(), Color32::TRANSPARENT);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(1, 3, 2);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    // Darken towards the bottom so the name stays readable.
    vgradient(ui, rect, Color32::from_black_alpha(20), Color32::from_black_alpha(200));
    let style = &parts().hero;
    let tw = rect.width() - 56.0;
    let title = if style.uppercase == Some(true) { h.title.to_uppercase() } else { h.title.to_string() };
    // Bottom up: subtitle, then the name, then "ARTIST" above the name's actual height.
    let tg = one_line(ui, &title, heavy(style.font_size.unwrap_or(64.0)), ON_DARK, tw);
    let title_top = rect.bottom() - 46.0 - tg.size().y;
    paint_line(ui, pos2(rect.left() + 28.0, title_top - 20.0), &h.kind.to_uppercase(), semi(11.5), ON_DARK_MUTED, tw);
    ui.painter().galley(pos2(rect.left() + 28.0, title_top), tg, ON_DARK);
    paint_line(ui, rect.left_bottom() + vec2(28.0, -36.0), h.subtitle, regular(14.0), ON_DARK_MUTED, tw);
    ui.add_space(18.0);
    HeroClicks::default()
}

fn remote_playlist(app: &mut App, ui: &mut Ui) {
    with_remote(app, ui, |app, ui, page| {
        let Page::Playlist { info, tracks } = page else {
            return;
        };
        let mut sub = format!("{} · {}", song_count(tracks.len()), total_time(tracks));
        if !info.creator.is_empty() {
            sub = format!("{} · {sub}", info.creator);
        }
        hero(
            ui,
            &Hero {
                editable: false,
                kind: "Playlist",
                title: &info.title,
                subtitle: &sub,
                art: info.picture.as_deref(),
                glyph: icon::PLAYLIST,
                round: false,
                banner: None,
                links: &[],
            },
        );
        app.note_visit(crate::app::Place::Playlist(info.id.clone()), &info.title, &format!("Playlist · {}", info.creator), info.picture.as_deref(), false);
        let ctx = ui.ctx().clone();
        autoplay_page(app, &ctx, tracks);
        ui.horizontal(|ui| {
            action_row(app, ui, tracks);
            let liked = app.saved.liked_playlists.iter().any(|p| p.id == info.id);
            if save_heart(ui, liked).clicked() {
                // The page knows the real number of songs; lists sometimes don't.
                let mut info = info.clone();
                info.nb_tracks = info.nb_tracks.max(tracks.len() as u64);
                app.toggle_playlist(&info, &ctx);
            }
        });
        tracks_block(app, ui, "playlist", tracks);
    });
}

fn album_page(app: &mut App, ui: &mut Ui) {
    with_remote(app, ui, |app, ui, page| {
        let Page::Album { info, tracks } = page else {
            return;
        };
        let linked = crate::deezer::is_deezer_id(&info.artist.id);
        let mut sub = if linked { String::new() } else { info.artist.name.clone() };
        if let Some(y) = info.year() {
            sub.push_str(&format!(" · {y}"));
        }
        sub.push_str(&format!(" · {}, {}", song_count(tracks.len()), total_time(tracks)));
        let sub = if linked { sub } else { sub.trim_start_matches(" · ").to_string() };
        let names = [info.artist.name.as_str()];
        let links: &[&str] = if linked { &names } else { &[] };
        let clicks = hero(
            ui,
            &Hero {
                editable: false,
                kind: info.kind(),
                title: &info.title,
                subtitle: &sub,
                art: info.cover.as_deref(),
                glyph: icon::VINYL_RECORD,
                round: false,
                banner: None,
                links,
            },
        );
        app.note_visit(
            crate::app::Place::Album(info.id.clone()),
            &info.title,
            &format!("{} · {}", info.kind(), info.artist.name),
            info.cover.as_deref(),
            false,
        );
        let ctx = ui.ctx().clone();
        if clicks.link.is_some() {
            app.navigate(Route::Artist(info.artist.id.clone()), &ctx);
        }
        autoplay_page(app, &ctx, tracks);
        ui.horizontal(|ui| {
            action_row(app, ui, tracks);
            let liked = app.saved.liked_albums.iter().any(|a| a.id == info.id);
            if save_heart(ui, liked).clicked() {
                app.toggle_album(info, &ctx);
            }
        });
        album_tracks(app, ui, "album", tracks, &info.artist.name);
        if let Some(label) = info.label.as_deref().filter(|l| !l.is_empty()) {
            ui.add_space(10.0);
            let date = info.release_date.clone().unwrap_or_default();
            ui.label(RichText::new(format!("{date}  ·  {label}")).font(regular(12.0)).color(pal().text_muted));
        }
    });
}

/// "Follow" / "Following": an outlined pill, like music apps use.
fn follow_button(ui: &mut Ui, following: bool) -> egui::Response {
    let glyph = if following { icon::CHECK } else { icon::PLUS };
    ghost_button(ui, glyph, if following { "Following" } else { "Follow" })
}

/// The heart beside Play on an album or playlist page: saves it to your library.
fn save_heart(ui: &mut Ui, liked: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::click());
    resp_selected(ui, &resp, liked, tr("Save to your library"));
    let size = 24.0 * heart_pop(ui, resp.id.with("pop"), liked);
    let (font, col) = if liked { (filled_icon(size), pal().accent_soft) } else { (regular(size), if resp.hot() { pal().text } else { pal().text_muted }) };
    paint_icon(ui.painter(), rect.center(), icon::HEART, font, col);
    resp.on_hover_text(tr(if liked { "Remove from your library" } else { "Save to your library" })).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn action_row(app: &mut App, ui: &mut Ui, tracks: &[Track]) {
    app.warm_list(tracks);
    ui.horizontal(|ui| transport(app, ui, tracks));
}

/// A list always resumes its own paused queue. Shuffle starts a new shuffled
/// list, or toggles the current queue in place without skipping the song.
fn transport(app: &mut App, ui: &mut Ui, tracks: &[Track]) {
    let ctx = ui.ctx().clone();
    let here = app.current_from_here(tracks);
    let playing = here && app.is_playing();
    if tracks.is_empty() { ui.disable(); }
    if play_action(ui, playing, here).clicked() {
        if here { app.toggle_play(&ctx); } else { app.play_list(tracks, 0, &ctx); }
    }
    let on = here && app.saved.shuffle;
    let tip = if on { "Turn off shuffle" } else { "Shuffle" };
    let color = if on { pal().accent_soft } else { pal().text_muted };
    let shuffle = if here {
        icon_toggle(ui, icon::SHUFFLE, 20.0, color, tr(tip), tr("Shuffle"), on)
    } else {
        icon_button(ui, icon::SHUFFLE, 20.0, color, tr(tip))
    };
    if on { active_dot(ui, &shuffle); }
    if shuffle.clicked() && !tracks.is_empty() {
        if here { app.toggle_shuffle(); } else { shuffle_play(app, tracks, &ctx); }
    }
}

fn artist(app: &mut App, ui: &mut Ui) {
    with_remote(app, ui, |app, ui, page| {
        let Page::Artist(p) = page else { return };
        let fans = tr("{} fans").replace("{}", &fmt_count(p.artist.fans));
        let releases = tr("{} releases").replace("{}", &p.artist.albums.to_string());
        let sub = match (p.artist.fans, p.artist.albums) {
            (0, 0) => String::new(),
            (_, 0) => fans,
            (0, _) => releases,
            _ => format!("{fans} · {releases}"),
        };
        hero(
            ui,
            &Hero {
                editable: false,
                kind: "Artist",
                title: &p.artist.name,
                subtitle: &sub,
                art: p.artist.picture_xl.as_deref(),
                glyph: icon::USER,
                round: true,
                banner: None,
                links: &[],
            },
        );
        app.note_visit(
            crate::app::Place::Artist(p.artist.id.clone()),
            &p.artist.name,
            "Artist",
            p.artist.picture.as_deref().or(p.artist.picture_xl.as_deref()),
            true,
        );
        let ctx = ui.ctx().clone();
        autoplay_page(app, &ctx, &p.top);
        ui.horizontal(|ui| {
            action_row(app, ui, &p.top);
            let following = app.follows(&p.artist.id);
            if follow_button(ui, following).clicked() {
                app.toggle_follow(&p.artist, &ctx);
            }
            let mix = ghost_button(ui, icon::VINYL_RECORD, "Artist mix");
            if mix.on_hover_text(tr("Play a mix of this artist and similar artists")).clicked() {
                open_and_play(app, Route::Mix(p.artist.id.clone()), &ctx);
            }
        });

        section_title(ui, "Popular", None);
        if p.top.is_empty() {
            ui.label(RichText::new(tr("No popular songs listed for this artist.")).color(pal().text_muted));
        } else {
            // Deezer's ten most popular, already sorted by popularity.
            tracks_block(app, ui, "artist_top", &p.top);
        }

        if !p.releases.is_empty() {
            // Keep the latest release one click away without repeating its artwork.
            if section_title(ui, "Discography", Some("Latest release")) {
                app.navigate(Route::Album(p.releases[0].id.clone()), &ctx);
            }
            album_grid(app, ui, &p.releases, None);
        }
        // Deezer files other artists with the same name here; keep them out of the way.
        if !p.namesakes.is_empty() {
            let open_id = egui::Id::new(("namesakes", &p.artist.id));
            let open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
            let title = tr("Other artists named {}").replace("{}", &p.artist.name);
            if section_title(ui, &title, Some(if open { "Hide" } else { "Show" })) {
                ui.data_mut(|d| d.insert_temp(open_id, !open));
            }
            ui.label(
                RichText::new(tr("Deezer lists these under the same name, but they're probably different artists."))
                    .font(regular(12.5))
                    .color(pal().text_muted),
            );
            if open {
                ui.add_space(6.0);
                album_grid(app, ui, &p.namesakes, None);
            }
        }
        if p.songs_like.len() >= 3 {
            section_title(ui, &tr("Songs like {}").replace("{}", &p.artist.name), None);
            tracks_block(app, ui, "artist_like", &p.songs_like[..p.songs_like.len().min(10)]);
        }
        if !p.related.is_empty() {
            section_title(ui, &tr("Listeners of {} also listen to").replace("{}", &p.artist.name), None);
            artist_grid(app, ui, &p.related, Some(1));
        }
    });
}

/// "2026-11-06" → "Nov 6, 2026".
fn pretty_date(d: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let parts: Vec<&str> = d.split('-').collect();
    match parts.as_slice() {
        [y, m, day] => match (m.parse::<usize>(), day.parse::<u32>()) {
            (Ok(m), Ok(day)) if (1..=12).contains(&m) => format!("{} {day}, {y}", MONTHS[m - 1]),
            _ => d.to_string(),
        },
        _ => d.to_string(),
    }
}

/// The salt Liked Songs, Recently Played, Local Files and every playlist share: they are
/// all drawn by `local_collection`, and only one of them is on screen at a time.
const LOCAL_TABLE: &str = "local";

fn clear_changed_list_selection(before: &crate::app::ListView, after: &crate::app::ListView, selection: &mut (String, std::collections::HashSet<usize>, Option<usize>)) {
    if selection.0 == LOCAL_TABLE && (before.sort != after.sort || before.search != after.search || before.genre != after.genre) {
        selection.1.clear();
        selection.2 = None;
    }
}

fn local_collection(app: &mut App, ui: &mut Ui, title: &str, sub: &str, glyph: &str, tracks: &[Track], playlist: Option<usize>) {
    let ctx = ui.ctx().clone();
    // How the list was sorted and filtered before this pass (see `clear_changed_list_selection`).
    let previous_view = app.list_view.clone();
    if let Some(i) = playlist {
        let p = app.saved.playlists.get(i);
        let custom = p.and_then(|p| p.cover.as_deref()).map(crate::settings::file_uri);
        let art = custom.as_deref().or_else(|| tracks.iter().find_map(|t| t.art_big()));
        let kind = if p.is_some_and(|p| p.public_id.is_some()) { "Public playlist" } else { "Playlist" };
        let cover = PlaylistCover::choose(custom.as_deref(), tracks, !app.saved.settings.bottom_player && deck::short(ui));
        let clicks = hero_with_cover(ui, &Hero {
            editable: true, kind, title, subtitle: sub, art, glyph,
            round: false, banner: None, links: &[],
        }, cover);
        app.note_visit(crate::app::Place::Yours(title.to_string()), title, tr("Playlist"), art, false);
        if clicks.title {
            app.rename_playlist = Some((i, title.to_string()));
        }
        if let Some(r) = &clicks.art {
            if r.clicked() {
                pick_cover(app, i, &ctx);
            }
            r.context_menu(|ui| {
                menu_begin(ui);
                if menu_item(ui, icon::IMAGE, "Change cover") {
                    pick_cover(app, i, &ctx);
                }
                if custom.is_some() && menu_item(ui, icon::TRASH, "Remove cover") {
                    app.remove_playlist_cover(i);
                }
            });
        }
    } else if app.route == Route::Liked {
        app.note_visit(crate::app::Place::Liked, tr("Liked Songs"), tr("Playlist"), Some(LIKED_ART), false);
    } else {
        page_title(ui, title, Some(sub));
    }
    if tracks.is_empty() {
        app.play_when_ready = None;
        let body = match (&app.route, playlist) {
            (Route::Liked, _) => "Tap the heart on any song to save it here.",
            (Route::LocalFiles, _) => "Put music files in your Music folder and they'll show up here.",
            (_, Some(_)) => "Use the song menu to add songs to this playlist.",
            _ => "Songs you play will show up here.",
        };
        if playlist.is_some() || app.route == Route::Liked {
            ui.horizontal(|ui| {
                if ghost_button(ui, icon::LINK, "Add custom song").clicked() {
                    use crate::app::CustomTarget;
                    app.open_add_custom(playlist.map_or(CustomTarget::Liked, CustomTarget::Playlist));
                }
                if let Some(i) = playlist { playlist_options(app, ui, i, title); }
            });
        }
        let action = (app.route != Route::LocalFiles).then_some("Search");
        if empty_state(ui, glyph, "It's quiet in here", body, action) {
            app.focus_search = true;
        }
        return;
    }

    app.ensure_genres(tracks, &ctx);
    app.ensure_featured(tracks);
    // Imported songs: look again on Deezer, and give coverless songs their video's picture.
    app.rematch_imports(tracks, &ctx);
    // ensure_views only considers the first 60 candidates.
    let coverless: Vec<Track> = tracks.iter().filter(|t| t.cover_small.is_none() && !crate::local::is_local(&t.id)).take(60).cloned().collect();
    app.ensure_views(&coverless);
    // The ordinary view borrows the snapshot. Recompute only on a filter change,
    // and borrow the date index in place instead of copying it for every frame.
    let filtered = |app: &App| crate::app::view_tracks(tracks, &app.list_view, added_dates(app, playlist), &app.saved.album_genres);
    let mut view = filtered(app);
    autoplay_page(app, &ctx, &view);
    let mut ev = vec![];
    if app.selection.0 == LOCAL_TABLE && app.selection.1.len() > 1 && !view.is_empty() {
        selection_toolbar(app, ui, &view, playlist.is_some(), &mut ev);
    } else {
        list_toolbar(app, ui, tracks, &view, playlist, title);
    }
    if app.list_view != previous_view {
        clear_changed_list_selection(&previous_view, &app.list_view, &mut app.selection);
        view = filtered(app);
    }
    if view.is_empty() {
        ui.add_space(20.0);
        ui.label(RichText::new(tr("No songs match.")).color(pal().text_muted));
        return;
    }
    app.warm_list(&view);
    let names = app.playlist_names();
    let mut cx = table_ctx(app, &names);
    cx.removable = playlist.is_some();
    cx.added = added_dates(app, playlist).filter(|d| !d.is_empty());
    track_table(ui, LOCAL_TABLE, &view, &cx, &mut ev);
    // Rows are numbered by what's on screen; removing goes by the song itself.
    let mut rest = vec![];
    for e in ev {
        match (e, playlist) {
            (TrackEvent::RemoveFromPlaylist(row), Some(i)) => {
                if let Some(t) = view.get(row) {
                    app.remove_from_playlist(i, &t.id);
                }
            }
            (other, _) => rest.push(other),
        }
    }
    app.handle_events(rest, &view, &ctx);
}

fn added_dates(app: &App, playlist: Option<usize>) -> Option<&std::collections::HashMap<String, u64>> {
    match (&app.route, playlist) {
        (_, Some(i)) => app.saved.playlists.get(i).map(|p| &p.added),
        (Route::Liked, _) => Some(&app.saved.liked_added),
        _ => None,
    }
}

/// Keep actions next to the selected songs. Nothing is copied for an idle
/// selection, even when Ctrl+A has selected thousands of rows.
fn selection_toolbar(app: &App, ui: &mut Ui, view: &[Track], removable: bool, events: &mut Vec<TrackEvent>) {
    let selected = &app.selection.1;
    let picked = || selected_rows(selected, view.len()).into_iter().map(|i| view[i].clone());
    ui.horizontal_wrapped(|ui| {
        ui.set_min_height(metrics::CONTROL);
        if icon_button(ui, icon::X, 18.0, pal().text_muted, tr("Clear selection")).clicked() {
            events.push(TrackEvent::ClearSelection);
        }
        ui.label(RichText::new(format!("{} {}", selected.len(), tr("songs selected"))).font(semi(metrics::BODY)));
        ui.add_space(8.0);
        if play_action(ui, false, false).clicked() {
            events.push(TrackEvent::PlaySelection(picked().collect()));
        }
        if ghost_button(ui, icon::QUEUE, "Add to queue").clicked() {
            events.extend(picked().map(TrackEvent::AddToQueue));
            events.push(TrackEvent::ClearSelection);
        }
        let more = more_button(ui, 20.0, tr("More options"));
        egui::Popup::menu(&more).show(|ui| {
            let names = app.playlist_names();
            let mut cx = table_ctx(app, &names);
            cx.removable = removable;
            group_menu(ui, selected, view, &cx, events);
        });
    });
    ui.add_space(4.0);
}

fn playlist_options(app: &mut App, ui: &mut Ui, i: usize, title: &str) {
    let ctx = ui.ctx().clone();
    dots_menu(ui, 20.0, tr("More options"), |ui| {
        if menu_item(ui, icon::PENCIL_SIMPLE, "Rename") {
            app.rename_playlist = Some((i, title.to_string()));
        }
        if menu_item(ui, icon::IMAGE, "Change cover") { pick_cover(app, i, &ctx); }
        if app.saved.playlists.get(i).is_some_and(|p| p.cover.is_some())
            && menu_item(ui, icon::TRASH, "Remove cover")
        {
            app.remove_playlist_cover(i);
        }
        menu_separator(ui);
        if menu_item(ui, icon::SHARE_FAT, "Copy share code") { app.share_playlist(i, &ctx); }
        online::publish_menu(app, ui, i);
        menu_separator(ui);
        if menu_item(ui, icon::TRASH, "Delete playlist") { app.confirm_delete = Some(i); }
    });
}

/// What "Create playlist" starts with: the rows you picked, or everything the page shows.
fn chosen_tracks(app: &App, view: &[Track]) -> Vec<Track> {
    let (list, rows, _) = &app.selection;
    if list == LOCAL_TABLE {
        let mut picked: Vec<usize> = rows.iter().copied().filter(|i| *i < view.len()).collect();
        picked.sort_unstable();
        if !picked.is_empty() {
            return picked.into_iter().filter_map(|i| view.get(i).cloned()).collect();
        }
    }
    view.to_vec()
}

/// Asks for a picture (Windows file dialog) and makes it the playlist cover.
fn pick_cover(app: &mut App, i: usize, ctx: &egui::Context) {
    // Cropped first (a square); the crop window then sets the cover.
    #[cfg(windows)]
    if let Some(file) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "webp"]).pick_file() {
        app.crop = Some(crop::CropJob::open(file, crop::CropFor::Playlist(i)));
    }
    let _ = ctx;
    #[cfg(not(windows))]
    let _ = (app, i);
}

fn download_control(app: &mut App, ui: &mut Ui, tracks: &[Track]) {
    let online = || tracks.iter().filter(|t| !crate::local::is_local(&t.id));
    if online().next().is_none() { return; }
    let all = online().all(|t| app.is_downloaded(&t.id));
    let busy = !all && online().any(|t| app.download_queue.iter().any(|q| q.id == t.id) || app.downloading.iter().any(|(d, _)| d.id == t.id));
    if busy || all {
        let (slot, r) = ui.allocate_exact_size(Vec2::splat(metrics::ICON_TARGET), Sense::hover());
        let label = tr(if busy { "Downloading…" } else { "Downloaded" });
        if busy {
            ui.put(slot, egui::Spinner::new().size(18.0));
        } else {
            paint_icon(ui.painter(), slot.center(), icon::CHECK_CIRCLE, filled_icon(20.0), pal().accent_soft);
        }
        a11y(ui, &r, egui::WidgetType::Label, || label.to_owned());
        r.on_hover_text(label);
    } else if icon_button(ui, icon::ARROW_CIRCLE_DOWN, 20.0, pal().text_muted, tr("Download")).clicked() {
        app.download(&online().cloned().collect::<Vec<_>>(), ui.ctx());
    }
}

/// Keep the first song in view. Search expands in place, and long menus
/// only build their options while open.
fn list_toolbar(app: &mut App, ui: &mut Ui, tracks: &[Track], view: &[Track], playlist: Option<usize>, title: &str) {
    let searching = app.list_view.search_open || !app.list_view.search.is_empty();
    let w = ui.available_width();
    ui.horizontal(|ui| {
        ui.set_min_height(metrics::CONTROL);
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.scope(|ui| transport(app, ui, view));
        if let Some(i) = playlist
            && icon_button(ui, icon::PLUS, 20.0, pal().text_muted, tr("Add custom song")).clicked()
        {
            app.open_add_custom(crate::app::CustomTarget::Playlist(i));
        }
        download_control(app, ui, tracks);
        if let Some(i) = playlist {
            playlist_options(app, ui, i, title);
        } else if app.route == Route::Liked {
            dots_menu(ui, 20.0, tr("More options"), |ui| {
                if menu_item(ui, icon::LINK, "Add custom song") {
                    app.open_add_custom(crate::app::CustomTarget::Liked);
                }
                if !view.is_empty() && menu_item(ui, icon::PLAYLIST, "Create playlist") {
                    app.new_playlist = Some((String::new(), chosen_tracks(app, view)));
                }
            });
        } else if app.route == Route::LocalFiles && !view.is_empty() {
            let add = if w < 900.0 || searching {
                icon_button(ui, icon::PLAYLIST, 20.0, pal().text_muted, tr("Create playlist"))
            } else {
                ghost_button(ui, icon::PLAYLIST, "Create playlist")
            };
            if add.clicked() { app.new_playlist = Some((String::new(), chosen_tracks(app, view))); }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let sort = app.list_view.sort;
            let sort_btn = if ui.available_width() < 360.0 || searching {
                let color = if sort.is_custom() { pal().text_muted } else { pal().accent_soft };
                icon_button(ui, icon::SORT_ASCENDING, 19.0, color, &format!("{} · {}", tr("Sort by"), tr(sort.label())))
            } else {
                labeled_button(ui, icon::SORT_ASCENDING, tr(sort.label()), !sort.is_custom())
            };
            egui::Popup::menu(&sort_btn).show(|ui| {
                menu_begin(ui);
                menu_header(ui, "Sort by");
                for s in crate::app::SortBy::ALL {
                    if s == crate::app::SortBy::RecentlyAdded && added_dates(app, playlist).is_none() { continue; }
                    if menu_item(ui, if s == sort { icon::CHECK } else { "" }, s.label()) {
                        app.set_sort(s);
                    }
                }
            });
            let genres = &app.saved.album_genres;
            if app.list_view.genre.is_some() || tracks.iter().any(|t| !crate::app::track_genres(t, genres).is_empty()) {
                let active = app.list_view.genre.is_some();
                let label = app.list_view.genre.as_deref().unwrap_or(tr("Genre"));
                let filter = if ui.available_width() < 272.0 || searching {
                    let color = if active { pal().accent_soft } else { pal().text_muted };
                    icon_button(ui, icon::FUNNEL, 18.0, color, label)
                } else {
                    labeled_button(ui, icon::FUNNEL, label, active)
                };
                egui::Popup::menu(&filter).show(|ui| {
                    menu_begin(ui);
                    if menu_item(ui, if active { "" } else { icon::CHECK }, "All genres") { app.list_view.genre = None; }
                    menu_separator(ui);
                    egui::ScrollArea::vertical().max_height(256.0).show(ui, |ui| {
                        for g in crate::app::genre_chips(tracks, genres) {
                            let on = app.list_view.genre.as_ref() == Some(&g);
                            if menu_item(ui, if on { icon::CHECK } else { "" }, &g) {
                                app.list_view.genre = (!on).then_some(g);
                            }
                        }
                    });
                });
            }
            let id = ui.id().with("list_search");
            let hint = tr(if playlist.is_some() { "Search in playlist" } else { "Search in list" });
            if searching {
                if icon_button(ui, icon::X, 18.0, pal().text_muted, tr("Clear")).clicked() {
                    app.list_view.search.clear();
                    app.list_view.search_open = false;
                    ui.memory_mut(|m| m.surrender_focus(id));
                }
                let width = (ui.available_width() - 20.0).clamp(60.0, 224.0);
                let r = ui.add(egui::TextEdit::singleline(&mut app.list_view.search).id(id).hint_text(hint)
                    .desired_width(width).margin(Margin::symmetric(8, 6)));
                // AccessKit only accepts focus on a field present in this frame.
                if ui.data_mut(|data| data.remove_temp::<bool>(id.with("focus"))).unwrap_or(false) {
                    r.request_focus();
                }
                if r.lost_focus() && app.list_view.search.is_empty() {
                    app.list_view.search_open = false;
                }
            } else if icon_button(ui, icon::MAGNIFYING_GLASS, 19.0, pal().text_muted, hint).clicked() {
                app.list_view.search_open = true;
                ui.data_mut(|data| data.insert_temp(id.with("focus"), true));
                ui.ctx().request_repaint();
            }
        });
    });
    ui.add_space(4.0);
}

fn queue_page(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr("Queue")).font(heavy(metrics::TITLE)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let mut on = app.saved.autoplay;
            let tip = tr("When your queue ends, keep playing similar songs.");
            if settings_page::switch(ui, &mut on, tr("Autoplay")).on_hover_text(tip).changed() {
                app.toggle_autoplay();
            }
            ui.label(RichText::new(tr("Autoplay")).font(med(metrics::BODY))).on_hover_text(tip);
        });
    });
    if app.current.is_none() {
        if empty_state(ui, icon::QUEUE, "Nothing playing", "Pick a song and your queue will appear here.", Some("Search")) {
            app.focus_search = true;
        }
        return;
    }
    let names = app.playlist_names();
    if app.saved.settings.bottom_player && let Some(cur) = app.current.clone() {
        ui.add_space(metrics::GAP);
        ui.label(RichText::new(tr("Now playing")).font(semi(metrics::BODY)).color(pal().text_muted));
        let mut ev = vec![];
        let now = [cur];
        let mut cx = table_ctx(app, &names);
        cx.compact = true;
        track_table(ui, "q_now", &now, &cx, &mut ev);
        // "Play" on the now-playing row toggles pause.
        for e in ev {
            match e {
                TrackEvent::Play(_) => app.toggle_play(&ctx),
                other => app.handle_events(vec![other], &now, &ctx),
            }
        }
    }

    // What you queued plays first. The songs autoplay added follow, under their own heading,
    // like Spotify: they're always the run at the end of the queue.
    let start = (app.queue_pos + 1).min(app.queue.len());
    let first_auto = if app.saved.autoplay {
        (start..app.queue.len()).rev().take_while(|&i| app.autoplay_ids.contains(&app.queue[i].id)).last().unwrap_or(app.queue.len())
    } else {
        app.queue.len()
    };
    let yours = first_auto - start;
    if yours > 0 {
        if section_title(ui, "Next up", Some("Clear")) {
            app.queue.drain(start..first_auto);
            app.selection = Default::default();
            ctx.request_repaint();
            return;
        }
        let mut cx = table_ctx(app, &names);
        cx.queue_mode = true;
        let mut ev = vec![];
        // Drawn straight from the queue (no copy each frame, which adds up for long queues).
        track_table(ui, "q_next", &app.queue[start..first_auto], &cx, &mut ev);
        if !ev.is_empty() {
            let upcoming: Vec<Track> = app.queue[start..].to_vec();
            app.handle_events(ev, &upcoming, &ctx);
            return;
        }
    } else if first_auto == app.queue.len() {
        let tip = if app.saved.autoplay {
            "Similar songs will play when your queue ends."
        } else {
            "Choose Add to queue from a song’s menu."
        };
        let title = if app.autoplay_loading() { "Finding songs like this one…" } else { "Your queue is empty." };
        if empty_state(ui, icon::QUEUE, title, tip, Some("Search")) { app.focus_search = true; }
    }

    if app.saved.autoplay && first_auto < app.queue.len() {
        let title = if let Some(seed) = &app.radio_seed {
            tr("Songs like {}").replace("{}", &format!("“{}”", seed.title))
        } else {
            tr("Next up").to_owned()
        };
        section_title(ui, &title, None);
        let mut cx = table_ctx(app, &names);
        cx.queue_mode = true;
        let mut ev = vec![];
        track_table(ui, "q_auto", &app.queue[first_auto..], &cx, &mut ev);
        if !ev.is_empty() {
            // The table counts from its own first song; the queue's events count from the song after the one playing.
            let ev = ev.into_iter().map(|e| shift_queue_event(e, yours)).collect();
            let upcoming: Vec<Track> = app.queue[start..].to_vec();
            app.handle_events(ev, &upcoming, &ctx);
        }
    }
}

/// A queue event from a table that starts `by` songs into "next up".
fn shift_queue_event(e: TrackEvent, by: usize) -> TrackEvent {
    match e {
        TrackEvent::Play(i) => TrackEvent::Play(i + by),
        TrackEvent::MoveInQueue(i, d) => TrackEvent::MoveInQueue(i + by, d),
        TrackEvent::RemoveFromQueue(i) => TrackEvent::RemoveFromQueue(i + by),
        other => other,
    }
}

fn total_time(tracks: &[Track]) -> String {
    let s: u32 = tracks.iter().map(crate::fixes::shown_length).sum();
    let (h, m) = (s / 3600, (s % 3600) / 60);
    if h > 0 { format!("{h} hr {m} min") } else { format!("{m} min") }
}

// ---------------------------------------------------------------------------
// Player bar
// ---------------------------------------------------------------------------

/// Leave the same clearance on both sides of a centred seek bar. At the
/// minimum window width all four right-hand icon targets still fit.
fn player_regions(full: Rect, controls_left: bool) -> (Rect, Rect, Rect) {
    let w = full.width();
    let right_w = 4.0 * (metrics::ICON_TARGET + 6.0) + 104.0;
    let left_w = (w * 0.28).clamp(220.0, 336.0);
    let center_w = if controls_left {
        (w * 0.34).clamp(280.0, 520.0)
    } else {
        (w - 2.0 * (left_w.max(right_w) + metrics::GAP)).min(616.0)
    };
    let center_x = if controls_left { full.left() + center_w / 2.0 } else { full.center().x };
    let center = Rect::from_center_size(pos2(center_x, full.center().y), vec2(center_w, full.height()));
    let left_x = if controls_left { center.right() + metrics::SECTION } else { full.left() };
    let left = Rect::from_min_size(pos2(left_x, full.top()), vec2(left_w, full.height()));
    let right = Rect::from_min_max(pos2(full.right() - right_w, full.top()), full.max);
    (left, center, right)
}

fn player_bar(app: &mut App, ui: &mut Ui) {
    let full = ui.max_rect();
    // The Tung Tung theme: the player bar is a dark wooden shelf (faint grain).
    if tung_theme(app) {
        let shelf = full.expand2(vec2(24.0, 0.0)).intersect(ui.clip_rect());
        let c = pal().text;
        wood_grain(ui, shelf, Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), 22), 1.0, 0.0);
    }
    let (left, center, right) = player_regions(full, layout().player == crate::theme::PlayerStyle::ControlsLeft);
    let small_art = layout().now_playing_art != crate::theme::NowPlayingArt::SidebarLarge || compact_sidebar();
    let art = small_art.then(|| Rect::from_center_size(left.left_center() + vec2(28.0, 0.0), Vec2::splat(56.0)));
    now_playing(app, ui, left, art, false);
    let buttons = Rect::from_min_size(center.min + vec2(0.0, 10.0), vec2(center.width(), 40.0));
    playback_buttons(app, ui, buttons);
    let seek = Rect::from_min_size(center.min + vec2(0.0, 54.0), vec2(center.width(), 24.0));
    playback_progress(app, ui, seek, false);
    playback_tools(app, ui, right, false);
}

/// The control belongs to the cover and stays reachable by Tab even while hidden.
fn cover_toggle(app: &mut App, ui: &mut Ui, art: Rect) {
    let rect = Rect::from_min_size(art.right_top() + vec2(-40.0, 8.0), Vec2::splat(metrics::ICON_TARGET));
    let response = ui.interact(rect, ui.id().with("collapse_art"), Sense::click());
    a11y(ui, &response, egui::WidgetType::Button, || tr("Collapse cover").to_owned());
    if ui.rect_contains_pointer(art) || response.has_focus() {
        let p = ui.painter();
        p.circle_filled(rect.center(), 16.0, Color32::from_black_alpha(if response.hot() { 230 } else { 170 }));
        paint_icon(p, rect.center(), icon::ARROWS_IN_SIMPLE, regular(18.0), Color32::WHITE);
    }
    if response.on_hover_text(tr("Collapse cover")).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        app.saved.settings.compact_cover = true;
    }
}

/// Both player positions share hit targets, track actions and playback state.
fn now_playing(app: &mut App, ui: &mut Ui, left: Rect, art: Option<Rect>, side: bool) {
    let ctx = ui.ctx().clone();
    if let Some(t) = app.current.clone() {
        let large = art.is_some_and(|r| r.width() > 56.0);
        let art_resp = art.map(|r| {
            let src = if large { t.art_big().or_else(|| t.art_small()) } else { t.art_small().or_else(|| t.art_big()) };
            artwork(ui, r, src, if large { r_md() } else { r_sm() });
            let response = ui.interact(r, egui::Id::new("np_art"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            let expand = side && !large;
            let tip = tr(if expand { "Expand cover" } else { "Open queue" });
            a11y(ui, &response, egui::WidgetType::Button, || tip.to_owned());
            if side && large && !deck::short(ui) {
                cover_toggle(app, ui, r);
            }
            if response.clicked() {
                if expand { app.saved.settings.compact_cover = false; }
                else { app.navigate(Route::Queue, &ctx); }
            }
            response.on_hover_text(tip)
        });
        let tx = art.filter(|_| !large).map_or(left.left(), |r| r.right() + 12.0);
        let tw = left.right() - tx - 40.0;
        let font = if side && large { semi(18.0) } else { semi(metrics::BODY) };
        let y = left.center().y - if side && large { 23.0 } else { 19.0 };
        let title_rect = paint_line(ui, pos2(tx, y), &t.title, font, pal().text, tw);
        let title_resp = ui.interact(title_rect, egui::Id::new("np_title"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(&t.title);
        a11y(ui, &title_resp, egui::WidgetType::Link, || t.title.clone());
        if title_resp.hot() {
            ui.painter().hline(title_rect.x_range(), title_rect.bottom() - 1.0, Stroke::new(1.0, pal().text));
        }
        if title_resp.clicked() {
            app.handle_events(vec![TrackEvent::OpenSong(t.clone())], std::slice::from_ref(&t), &ctx);
        }
        let mut np_events = vec![];
        for source in std::iter::once(&title_resp).chain(art_resp.iter()) {
            source.context_menu(|ui| {
                let names = app.playlist_names();
                let mcx = MenuCtx {
                    liked: app.liked_ids.contains(&t.id), playlists: &names, index: None,
                    removable: false, queue_mode: false, downloaded: app.is_downloaded(&t.id),
                };
                track_menu(ui, &t, &mcx, &mut np_events);
            });
        }
        if !np_events.is_empty() {
            app.handle_events(np_events, std::slice::from_ref(&t), &ctx);
        }
        if let LoadState::Resolving(msg) = app.audio.load_state() {
            // Just "Loading…" while it loads (with the percentage during first-time setup).
            paint_line(ui, pos2(tx, left.center().y + 2.0), &loading_text(&msg), regular(12.0), pal().accent_soft, tw);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        } else {
            let artist_size = if side && large { metrics::BODY } else { 12.5 };
            let at = pos2(tx, left.center().y + if side && large { 3.0 } else { 2.0 });
            let (a, feat) = artist_links(ui, egui::Id::new("np_artist"), at, &t, regular(artist_size), pal().text_muted, tw);
            if a.clicked() {
                app.open_artist(&t, &ctx);
            }
            if let Some(a) = feat {
                app.open_artist_ref(&a, &ctx);
            }
        }
        let liked = app.liked_ids.contains(&t.id);
        let hr = Rect::from_center_size(pos2(left.right() - if side && !deck::short(ui) { 10.0 } else { 16.0 }, left.center().y), Vec2::splat(metrics::ICON_TARGET));
        let h = ui.interact(hr, egui::Id::new("np_like"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr(if liked { "Remove from Liked Songs" } else { "Save to Liked Songs" }));
        resp_selected(ui, &h, liked, tr("Like current song"));
        // Keyed to the song, so changing songs doesn't make an already-liked heart pop.
        let size = 18.0 * heart_pop(ui, egui::Id::new(("np_like_pop", &t.id)), liked);
        let (font, col) = if liked { (filled_icon(size), pal().accent_soft) } else { (regular(size), if h.hot() { pal().text } else { pal().text_muted }) };
        paint_icon(ui.painter(), hr.center(), icon::HEART, font, col);
        if h.clicked() {
            app.toggle_like(&t, &ctx);
        }
    } else {
        ui.painter().text(left.left_center(), Align2::LEFT_CENTER, tr("Pick something to play"), regular(metrics::BODY), pal().text_faint);
    }

}

fn playback_buttons(app: &mut App, ui: &mut Ui, row: Rect) {
    let ctx = ui.ctx().clone();
    let diameter = row.height();
    let step = ((row.width() - metrics::ICON_TARGET) * 0.25).min(if diameter > 40.0 { 66.0 } else { 50.0 });
    let mut slot = |n: i32, size: f32| {
        let w = if n == 0 { diameter } else { (size + 12.0).max(metrics::ICON_TARGET) };
        let at = pos2(row.center().x + n as f32 * step, row.center().y);
        let rect = Rect::from_center_size(at, vec2(w, diameter));
        ui.new_child(egui::UiBuilder::new().id_salt(("player_button", n)).max_rect(rect).layout(Layout::left_to_right(Align::Center)))
    };
    {
        let ui = &mut slot(-2, 17.0);
        let shuf_col = if app.saved.shuffle { pal().accent_soft } else { pal().text_muted };
        let tip = if app.saved.shuffle { "Shuffle: on (S)" } else { "Shuffle: off (S)" };
        let s = icon_toggle(ui, icon::SHUFFLE, 17.0, shuf_col, tr(tip), tr("Shuffle"), app.saved.shuffle);
        if app.saved.shuffle {
            active_dot(ui, &s);
        }
        if s.clicked() {
            app.toggle_shuffle();
        }
        let ui = &mut slot(-1, 19.0);
        if icon_button(ui, icon::SKIP_BACK, 19.0, pal().text, tr("Previous (Ctrl ←)")).clicked() {
            app.previous(&ctx);
        }
        let ui = &mut slot(0, 40.0);
        let loading = (app.audio.load_state().is_busy() || app.audio.seeking()) && app.current.is_some();
        let (r, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let playing = app.is_playing();
        a11y(ui, &resp, egui::WidgetType::Button, || tr(if playing { "Pause" } else { "Play" }).to_owned());
        let (fill, ink) = play_colors();
        ui.painter().circle_filled(r.center(), diameter / 2.0, if resp.hot() { fill.lerp_to_gamma(ink, 0.12) } else { fill });
        if loading {
            let t = ui.input(|i| i.time) as f32;
            let start = t * 6.0;
            let pts: Vec<_> = (0..20)
                .map(|k| {
                    let a = start + k as f32 * 0.2;
                    r.center() + vec2(a.cos(), a.sin()) * 8.0
                })
                .collect();
            ui.painter().add(egui::Shape::line(pts, Stroke::new(2.2, ink)));
            // About 30 times a second (it asked for every frame the screen can show).
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
        } else {
            let glyph = if app.is_playing() { icon::PAUSE } else { icon::PLAY };
            paint_icon(ui.painter(), r.center(), glyph, filled_icon(diameter * 0.45), ink);
        }
        if resp.on_hover_text(tr("Play / Pause (Space)")).clicked() {
            app.toggle_play(&ctx);
        }
        let ui = &mut slot(1, 19.0);
        if icon_button(ui, icon::SKIP_FORWARD, 19.0, pal().text, tr("Next (Ctrl →)")).clicked() {
            app.next(&ctx);
        }
        let (rg, rc, tip) = match app.saved.repeat {
            Repeat::Off => (icon::REPEAT, pal().text_muted, "Repeat: off (R)"),
            Repeat::All => (icon::REPEAT, pal().accent_soft, "Repeat: all (R)"),
            Repeat::One => (icon::REPEAT_ONCE, pal().accent_soft, "Repeat: one (R)"),
        };
        let ui = &mut slot(2, 17.0);
        let rr = icon_button(ui, rg, 17.0, rc, tr(tip));
        if app.saved.repeat != Repeat::Off {
            active_dot(ui, &rr);
        }
        if rr.clicked() {
            app.cycle_repeat();
        }
    }

}

fn playback_progress(app: &mut App, ui: &mut Ui, rect: Rect, stacked: bool) {
    let dur = app.current_length();
    let pos = app.playhead_seconds();
    let frac = if dur > 0 { (pos / dur as f32).clamp(0.0, 1.0) } else { 0.0 };
    let shown = app.seek_preview.unwrap_or(frac);
    let elapsed = fmt_duration((shown * dur as f32) as u32);
    let total = fmt_duration(dur);
    let inset = if stacked { 0.0 } else { 52.0 };
    let bar = Rect::from_min_size(rect.min + vec2(inset, 0.0), vec2(rect.width() - 2.0 * inset, 24.0));
    let (x, y) = if stacked { (rect.left(), rect.top() + 30.0) } else { (bar.left() - 8.0, bar.center().y) };
    let align = if stacked { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
    ui.painter().text(pos2(x, y), align, elapsed, regular(metrics::META), pal().text_muted);
    let end_align = if stacked { Align2::RIGHT_CENTER } else { Align2::LEFT_CENTER };
    ui.painter().text(pos2(rect.right() - (x - rect.left()), y), end_align, total, regular(metrics::META), pal().text_muted);
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("position").max_rect(bar).layout(Layout::left_to_right(Align::Center)));
    let ui = &mut child;
    let bar_w = bar.width();
    let buffered = (!app.needs_load && app.current.is_some()).then(|| app.audio.buffered());
    let (resp, val) = slim_slider(ui, bar_w, shown, buffered, "Seek");
    if tung_theme(app) && app.current.is_some() {
        tung_runner(ui, resp.rect, shown, app.is_playing());
    }
    if layout().lights && app.current.is_some() {
        lights_progress(ui, &resp, shown);
    }
    if let Some(v) = val {
        app.seek_preview = Some(v);
    }
    if resp.drag_stopped() || resp.clicked() || resp.changed() {
        if let Some(v) = app.seek_preview.take() {
            app.seek_fraction(v);
        }
    } else if !resp.dragged() {
        app.seek_preview = None;
    }
}

fn playback_tools(app: &mut App, ui: &mut Ui, right: Rect, side: bool) {
    let ctx = ui.ctx().clone();
    let mut rui = ui.new_child(egui::UiBuilder::new().id_salt("player_tools").max_rect(right).layout(Layout::right_to_left(Align::Center)));
    let spacing = 6.0;
    rui.spacing_mut().item_spacing.x = spacing;
    let show_cover_toggle = side && deck::short(ui);
    let tools = if side && !show_cover_toggle { 3.0 } else { 4.0 };
    let volume_width = right.width() - tools * (metrics::ICON_TARGET + spacing);
    let (_, v) = slim_slider(&mut rui, volume_width, app.saved.volume, None, "Volume");
    if let Some(v) = v {
        app.set_volume(v);
    }
    let vol_icon = match app.saved.volume {
        v if v <= 0.0 => icon::SPEAKER_X,
        v if v < 0.5 => icon::SPEAKER_LOW,
        _ => icon::SPEAKER_HIGH,
    };
    let mute_tip = if app.saved.volume <= 0.0 { "Unmute (M)" } else { "Mute (M)" };
    if icon_button(&mut rui, vol_icon, 17.0, pal().text_muted, tr(mute_tip)).clicked() {
        app.toggle_mute();
    }
    let on_lyrics = app.route == Route::Lyrics;
    let lyrics_on = on_lyrics || lyrics_page::panel_open(app, &ctx);
    if icon_button(&mut rui, icon::MICROPHONE_STAGE, 17.0, if lyrics_on { pal().accent_soft } else { pal().text_muted }, tr("Lyrics (L)")).clicked() {
        lyrics_page::toggle(app, &ctx);
    }
    let mini_on = app.saved.settings.mini_open;
    if icon_button(&mut rui, icon::PICTURE_IN_PICTURE, 17.0, if mini_on { pal().accent_soft } else { pal().text_muted }, tr("Mini player (Ctrl+M)")).clicked() {
        app.saved.settings.mini_open = !mini_on;
    }
    if show_cover_toggle {
        let compact = app.saved.settings.compact_cover;
        let (glyph, tip) = if compact { (icon::ARROWS_OUT_SIMPLE, "Expand cover") } else { (icon::ARROWS_IN_SIMPLE, "Collapse cover") };
        if icon_button(&mut rui, glyph, 17.0, pal().text_muted, tr(tip)).clicked() {
            app.saved.settings.compact_cover = !compact;
        }
    }
    if side { return; }
    let qcol = if app.route == Route::Queue { pal().accent_soft } else { pal().text_muted };
    let q = icon_button(&mut rui, icon::QUEUE, 18.0, qcol, tr("Queue"));
    if q.clicked() {
        if app.route == Route::Queue {
            app.go_back(&ctx);
        } else {
            app.navigate(Route::Queue, &ctx);
        }
    }
}

// ---------------------------------------------------------------------------
// Pop-ups
// ---------------------------------------------------------------------------

/// The frame every dialog uses.
pub(crate) fn dialog_frame() -> Frame {
    Frame::new().fill(pal().surface).corner_radius(r_lg()).inner_margin(metrics::GUTTER).stroke(Stroke::new(1.0, control_edge()))
}

/// "Pulse closed unexpectedly last time", with the report to copy.
fn crash_dialog(app: &mut App, ctx: &egui::Context) {
    let Some((file, report)) = app.crash_notice.clone() else {
        return;
    };
    let mut close = false;
    egui::Modal::new(egui::Id::new("crash_notice")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(440.0);
        ui.label(RichText::new(tr("Pulse closed unexpectedly last time")).font(heavy(19.0)));
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(tr("Sorry about that. A report of what went wrong was saved on your PC. Send it to the Pulse team so it can be fixed: only this report is sent, with your Windows user name blanked out.")).color(pal().text_muted)).wrap());
        ui.add_space(10.0);
        egui::ScrollArea::vertical().max_height(160.0).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(&report).font(egui::FontId::monospace(11.5)).color(pal().text_muted)).wrap());
        });
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            if ghost_button(ui, icon::COPY, "Copy report").clicked() {
                ctx.copy_text(report.clone());
                app.toast(tr("Report copied"), ctx);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let sending = app.report_sending.is_some();
                if dialog_button(ui, if sending { "Sending…" } else { "Send report" }, true, !sending).clicked() {
                    app.report_sending = Some(crate::report::send(crate::report::Kind::Crash, "", &report));
                    close = true;
                }
                if dialog_button(ui, "Not now", false, true).clicked() {
                    close = true;
                }
            });
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            close = true;
        }
    });
    if close {
        crate::crash::mark_seen(&file);
        app.crash_notice = None;
    }
}

/// "Report a problem": what happened, in your words, and (if you like) the diagnostics.
fn report_dialog(app: &mut App, ctx: &egui::Context) {
    // A report finished sending (from here or from the crash notice).
    if let Some(rx) = &app.report_sending
        && let Ok(result) = rx.try_recv()
    {
        app.report_sending = None;
        match result {
            Ok(()) => app.toast(tr("Report sent. Thank you!"), ctx),
            Err(e) => app.toast(&format!("{} {e}", tr("Couldn't send the report:")), ctx),
        }
    }
    if app.report_sending.is_some() {
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
    let Some((mut text, mut include)) = app.report.take() else {
        return;
    };
    let (mut open, mut send) = (true, false);
    egui::Modal::new(egui::Id::new("report_problem")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(RichText::new(tr("Report a problem")).font(heavy(19.0)));
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(tr("What happened, and what were you doing just before? It goes to the Pulse team (only the developer can read it)."))
                    .color(pal().text_muted),
            )
            .wrap(),
        );
        ui.add_space(10.0);
        ui.add(
            egui::TextEdit::multiline(&mut text)
                .desired_rows(5)
                .desired_width(f32::INFINITY)
                .hint_text(tr("For example: the song stops after a few seconds when I skip quickly"))
                .char_limit(3000),
        );
        ui.add_space(8.0);
        ui.checkbox(&mut include, tr("Include technical details (versions, graphics card, recent problems)"));
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Your Windows user name and email addresses are blanked out before it's sent.")).font(regular(12.0)).color(pal().text_faint));
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let ok = text.trim().chars().count() >= 5;
                if dialog_button(ui, "Send", true, ok).clicked() {
                    send = true;
                }
                if dialog_button(ui, "Cancel", false, true).clicked() {
                    open = false;
                }
            });
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            open = false;
        }
    });
    if send {
        let details = if include { crate::diag::report(&app.diag) } else { String::new() };
        app.report_sending = Some(crate::report::send(crate::report::Kind::Problem, &text, &details));
        app.toast(tr("Sending your report…"), ctx);
    } else if open {
        app.report = Some((text, include));
    }
}

static OWN_PUBLIC: std::sync::Mutex<Option<(String, Option<crate::account::Profile>, std::time::Instant)>> = std::sync::Mutex::new(None);

/// Your public profile (for the profile page), read in the background and kept for a
/// minute. None until it's here.
pub fn own_public_profile(username: &str, ctx: &egui::Context) -> Option<crate::account::Profile> {
    let mut g = OWN_PUBLIC.lock().unwrap();
    let fresh = g.as_ref().is_some_and(|(u, _, at)| u == username && at.elapsed() < std::time::Duration::from_secs(60));
    if !fresh {
        let keep = g.as_ref().filter(|(u, ..)| u == username).and_then(|(_, p, _)| p.clone());
        *g = Some((username.to_string(), keep, std::time::Instant::now()));
        let (name, ctx) = (username.to_string(), ctx.clone());
        std::thread::spawn(move || {
            if let Ok(p) = crate::account::profile(&name) {
                if let Some((u, slot, _)) = OWN_PUBLIC.lock().unwrap().as_mut()
                    && *u == name
                {
                    *slot = Some(p);
                }
                ctx.request_repaint();
            }
        });
    }
    g.as_ref().and_then(|(_, p, _)| p.clone())
}

/// Read your public profile again next time (after you change it).
pub fn forget_own_public_profile() {
    if let Some((_, _, at)) = OWN_PUBLIC.lock().unwrap().as_mut() {
        // Old enough to be read again (if the clock allows going that far back).
        if let Some(old) = std::time::Instant::now().checked_sub(std::time::Duration::from_secs(120)) {
            *at = old;
        }
    }
}

/// One of the Tung Tung theme's pictures, loaded once (`repeat`: tiles when stretched).
fn tung_texture(ctx: &egui::Context, name: &'static str, bytes: &'static [u8], repeat: bool) -> egui::TextureHandle {
    let id = egui::Id::new(("tung_texture", name));
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let img = image::load_from_memory(bytes).map(|i| i.to_rgba8()).unwrap_or_default();
    let color = egui::ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    let mut opts = egui::TextureOptions::LINEAR;
    if repeat {
        opts.wrap_mode = egui::TextureWrapMode::Repeat;
    }
    let t = ctx.load_texture(name, color, opts);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Faint wood grain over `rect` (the Tung Tung theme only): `tint` is the grain's color,
/// `scale` how big the grain is (1.0 = the picture's own size).
fn wood_grain(ui: &Ui, rect: Rect, tint: Color32, scale: f32, v_offset: f32) {
    if crate::perf::mode() == crate::perf::Mode::UltraLow || crate::perf::software() {
        return;
    }
    let tex = tung_texture(ui.ctx(), "tung_wood", include_bytes!("../assets/themes/Tung Tung/wood.png"), true);
    let [w, h] = tex.size().map(|v| v as f32 * scale);
    let uv = Rect::from_min_size(pos2(rect.left() / w, v_offset + rect.top() / h), vec2(rect.width() / w, rect.height() / h));
    ui.painter().image(tex.id(), rect, uv, tint);
}

/// The bulbs' glass, for themes with `lights` on: red, green, blue.
const LIGHTS: [Color32; 3] = [Color32::from_rgb(255, 74, 62), Color32::from_rgb(64, 214, 112), Color32::from_rgb(74, 134, 255)];
/// How tall the string of lights is.
const LIGHTS_HEIGHT: f32 = 26.0;

/// A string of lights across the top of the window: a green wire hanging in swags between
/// sockets, glass bulbs tilted a little either way, each with a soft glow. About one bulb in
/// four is dimmed, picked again about once a second, so it redraws then and not every frame;
/// with reduce motion, Gaming or Ultra-low every bulb stays lit and nothing moves.
fn lights_strip(ui: &mut Ui) {
    const GAP: f32 = 24.0;
    const STEP: f64 = 0.9;
    const WIRE: Color32 = Color32::from_rgb(0x1e, 0x3a, 0x2a);
    const SOCKET: Color32 = Color32::from_rgb(0x24, 0x36, 0x2c);
    let rect = ui.max_rect();
    let step = (!crate::theme::reduce_motion()).then(|| {
        let t = ui.input(|i| i.time);
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(STEP - t % STEP));
        (t / STEP) as u64
    });
    let y = rect.top() + 4.0;
    let xs: Vec<f32> = (0..=(rect.width() / GAP).ceil() as usize).map(|i| rect.left() + GAP * (i as f32 + 0.5)).collect();
    let lit = |i: usize| step.is_none_or(|s| !twinkle_off(i, s));
    let tilt = |i: usize| if i.is_multiple_of(2) { -0.157 } else { 0.157 };
    // A layer above the panels, so the glow can spill a little onto the top bar.
    let p = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("christmas-lights")));

    let mut glows = egui::Mesh::default();
    for (i, &x) in xs.iter().enumerate() {
        if lit(i) {
            glow(&mut glows, bulb_point(pos2(x, y), tilt(i), 0.0, 12.0), 13.0, LIGHTS[i % 3], 0.42);
        }
    }
    p.add(glows);

    let mut wire = vec![];
    for &x in &xs {
        let (a, b) = (vec2(x - GAP, y), vec2(x, y));
        let sag = vec2(0.0, 4.5);
        wire.extend((0..=8).map(|k| pos2_of(cubic(a, a + vec2(GAP * 0.3, 0.0) + sag, b - vec2(GAP * 0.3, 0.0) + sag, b, k as f32 / 8.0))));
    }
    p.add(egui::Shape::line(wire, Stroke::new(1.4, WIRE)));

    let outline = bulb_outline();
    for (i, &x) in xs.iter().enumerate() {
        let (top, turn, on) = (pos2(x, y), tilt(i), lit(i));
        let pt = |px: f32, py: f32| bulb_point(top, turn, px, py);
        let quad = |x0: f32, x1: f32| vec![pt(x0, 0.0), pt(x1, 0.0), pt(x1, 4.6), pt(x0, 4.6)];
        p.add(egui::Shape::convex_polygon(quad(-2.2, 2.2), SOCKET, Stroke::NONE));
        p.add(egui::Shape::convex_polygon(quad(-2.2, -1.0), Color32::from_white_alpha(26), Stroke::NONE));
        let c = LIGHTS[i % 3];
        let glass = if on { c } else { Color32::from_rgb((c.r() as f32 * 0.42) as u8, (c.g() as f32 * 0.42) as u8, (c.b() as f32 * 0.42) as u8) };
        p.add(egui::Shape::convex_polygon(outline.iter().map(|v| pt(v.x, v.y)).collect(), glass, Stroke::NONE));
        if on {
            // The lit filament shows through the glass.
            let mut core = egui::Mesh::default();
            glow(&mut core, pt(0.0, 12.5), 4.0, Color32::WHITE, 0.55);
            p.add(core);
        }
        let shine = (0..10).map(|k| k as f32 / 10.0 * std::f32::consts::TAU).map(|t| pt(-1.5 + 0.72 * t.cos(), 9.3 + 1.62 * t.sin())).collect();
        p.add(egui::Shape::convex_polygon(shine, Color32::from_white_alpha(if on { 140 } else { 51 }), Stroke::NONE));
    }
}

/// Whether bulb `i` is dimmed in twinkle step `step`: about one in four, scattered.
fn twinkle_off(i: usize, step: u64) -> bool {
    // A small integer hash (splitmix64): looks random, the same answer every frame of a step.
    let mut x = (i as u64).wrapping_add(step.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (x ^ (x >> 31)).is_multiple_of(4)
}

/// A point of a bulb that hangs from its socket at `top`, turned by `tilt` radians.
fn bulb_point(top: egui::Pos2, tilt: f32, x: f32, y: f32) -> egui::Pos2 {
    let (s, c) = tilt.sin_cos();
    top + vec2(x * c - y * s, x * s + y * c)
}

/// A C7 bulb's outline, from its neck at the socket down to its round tip (0, 17.6).
fn bulb_outline() -> Vec<Vec2> {
    let curves = [
        [vec2(-1.7, 4.4), vec2(-1.9, 7.5), vec2(-3.8, 9.2), vec2(-3.8, 12.0)],
        [vec2(-3.8, 12.0), vec2(-3.8, 15.6), vec2(-1.6, 17.6), vec2(0.0, 17.6)],
        [vec2(0.0, 17.6), vec2(1.6, 17.6), vec2(3.8, 15.6), vec2(3.8, 12.0)],
        [vec2(3.8, 12.0), vec2(3.8, 9.2), vec2(1.9, 7.5), vec2(1.7, 4.4)],
    ];
    curves.iter().flat_map(|[a, b, c, d]| (0..6).map(move |k| cubic(*a, *b, *c, *d, k as f32 / 6.0))).collect()
}

fn cubic(a: Vec2, b: Vec2, c: Vec2, d: Vec2, t: f32) -> Vec2 {
    let u = 1.0 - t;
    a * (u * u * u) + b * (3.0 * u * u * t) + c * (3.0 * u * t * t) + d * (t * t * t)
}

fn pos2_of(v: Vec2) -> egui::Pos2 {
    pos2(v.x, v.y)
}

/// A soft round glow: brightest in the middle, gone at `radius`.
fn glow(mesh: &mut egui::Mesh, at: egui::Pos2, radius: f32, color: Color32, alpha: f32) {
    rings(mesh, &[(at, 0.0, color.gamma_multiply(alpha)), (at, radius * 0.45, color.gamma_multiply(alpha * 0.35)), (at, radius, Color32::TRANSPARENT)]);
}

/// Fills nested circles with colors that blend from one to the next. The first is the middle
/// point; each one after is a ring (center, radius, color), so the centers can drift, which
/// puts the bright spot of a shiny ball off to one side.
fn rings(mesh: &mut egui::Mesh, rings: &[(egui::Pos2, f32, Color32)]) {
    const SEGS: u32 = 24;
    let base = mesh.vertices.len() as u32;
    mesh.colored_vertex(rings[0].0, rings[0].2);
    for &(c, r, col) in &rings[1..] {
        for s in 0..SEGS {
            let a = s as f32 / SEGS as f32 * std::f32::consts::TAU;
            mesh.colored_vertex(c + r * vec2(a.cos(), a.sin()), col);
        }
    }
    for s in 0..SEGS {
        mesh.add_triangle(base, base + 1 + s, base + 1 + (s + 1) % SEGS);
    }
    for k in 1..rings.len() as u32 - 1 {
        let (inner, outer) = (base + 1 + (k - 1) * SEGS, base + 1 + k * SEGS);
        for s in 0..SEGS {
            let n = (s + 1) % SEGS;
            mesh.add_triangle(inner + s, outer + s, outer + n);
            mesh.add_triangle(inner + s, outer + n, inner + n);
        }
    }
}

/// The played part of the progress bar as a candy cane, with an ornament where the song is.
/// The stripes belong to places on the bar, so they don't move and cost no redraws.
fn lights_progress(ui: &Ui, resp: &egui::Response, at: f32) {
    const RED: Color32 = Color32::from_rgb(214, 40, 40);
    const WHITE: Color32 = Color32::from_rgb(247, 242, 235);
    let (track, hot) = slider_track(resp);
    let end = track.left() + track.width() * at.clamp(0.0, 1.0);
    let (h, p) = (track.height(), ui.painter());
    p.rect_filled(Rect::from_min_max(track.min, pos2(end, track.bottom())), CornerRadius::same(3), WHITE);
    // The stripes stop short of the round ends, which stay white.
    let inner = Rect::from_min_max(pos2(track.left() + h / 2.0, track.top()), pos2(end - h / 2.0, track.bottom()));
    let stripes = p.with_clip_rect(inner.intersect(p.clip_rect()));
    let mut x = track.left() - h;
    while x < end {
        let pts = vec![pos2(x, track.bottom()), pos2(x + 3.4, track.bottom()), pos2(x + 3.4 + h, track.top()), pos2(x + h, track.top())];
        stripes.add(egui::Shape::convex_polygon(pts, RED, Stroke::NONE));
        x += 6.5;
    }
    ornament(p, pos2(end, track.center().y), if hot { 7.0 } else { 6.0 });
}

/// A red Christmas ornament with a gold cap and a shine, centered at `c`.
fn ornament(p: &egui::Painter, c: egui::Pos2, r: f32) {
    let mut m = egui::Mesh::default();
    glow(&mut m, c, r * 1.8, Color32::from_rgb(255, 70, 60), 0.25);
    p.add(m);
    // A smooth edge first; the shaded ball sits just inside it.
    p.circle_filled(c, r, Color32::from_rgb(115, 8, 13));
    let focus = c + vec2(-0.27, -0.3) * r;
    let mut ball = egui::Mesh::default();
    rings(&mut ball, &[(focus, 0.0, Color32::from_rgb(255, 140, 128)), (focus.lerp(c, 0.55), r * 0.55, Color32::from_rgb(214, 31, 31)), (c, r - 0.6, Color32::from_rgb(115, 8, 13))]);
    p.add(ball);
    let mut shine = egui::Mesh::default();
    glow(&mut shine, c + vec2(-0.3, -0.36) * r, r * 0.55, Color32::WHITE, 0.9);
    p.add(shine);
    p.rect_filled(Rect::from_center_size(c - vec2(0.0, r + 0.9), vec2(r * 0.6, r * 0.43)), CornerRadius::same(1), Color32::from_rgb(219, 178, 82));
}

fn tung_theme(app: &App) -> bool {
    app.saved.settings.theme == crate::themes::SECRET_THEME
}

/// The Tung Tung theme's runner: a small figure that runs along the progress bar, his feet
/// on the bar where the song is. 8 frames at 12 a second while music plays; standing still
/// on the first frame when paused, with reduce motion, or in Gaming and Ultra-low modes.
fn tung_runner(ui: &mut Ui, bar: Rect, at: f32, playing: bool) {
    const FRAMES: usize = 8;
    const FPS: f64 = 12.0;
    const SIZE: f32 = 26.0;
    let tex = tung_texture(ui.ctx(), "tung_runner", include_bytes!("../assets/themes/Tung Tung/runner.png"), false);
    // The bar is a wooden plank he runs on: grain over the whole track, played part too.
    let track = Rect::from_center_size(bar.center(), vec2(bar.width(), 5.0));
    wood_grain(ui, track, Color32::from_black_alpha(110), 0.35, 0.3);
    let moving = playing && !crate::theme::reduce_motion();
    let frame = if moving { (ui.input(|i| i.time) * FPS) as usize % FRAMES } else { 0 };
    if moving {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(1.0 / FPS));
    }
    let x = bar.left() + bar.width() * at.clamp(0.0, 1.0);
    // Feet just on the bar's line (the frame has a little empty space under the feet).
    let rect = Rect::from_center_size(pos2(x, bar.center().y - SIZE / 2.0 + 3.0), vec2(SIZE, SIZE));
    let uv = Rect::from_min_max(pos2(frame as f32 / FRAMES as f32, 0.0), pos2((frame + 1) as f32 / FRAMES as f32, 1.0));
    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
}

/// "Pulse 1.2.1 is available": asked once each time Pulse opens with an update out, after
/// the intro. "Later" leaves the banner at the top.
fn update_dialog(app: &mut App, ctx: &egui::Context) {
    use crate::update::Status;
    let Status::Available(release) = &app.updater.status else {
        return;
    };
    if app.update_asked || app.intro.is_some() || app.account_dialog.is_some() || app.picker.is_some() || app.report.is_some() {
        return;
    }
    let (version, page) = (release.version.clone(), release.page.clone());
    let (mut later, mut update) = (false, false);
    egui::Modal::new(egui::Id::new("update_available")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(egui_phosphor::regular::ARROW_CIRCLE_UP).size(24.0).color(pal().accent));
            ui.label(RichText::new(format!("{} {} {}", tr("Pulse"), version, tr("is available."))).font(heavy(19.0)));
        });
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(tr("It only takes a moment: Pulse restarts and your library stays as it is.")).color(pal().text_muted)).wrap());
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if dialog_button(ui, "What's new", false, true).clicked() {
                ctx.open_url(egui::OpenUrl::new_tab(&page));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if dialog_button(ui, "Update now", true, true).clicked() {
                    update = true;
                }
                if dialog_button(ui, "Later", false, true).clicked() {
                    later = true;
                }
            });
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            later = true;
        }
    });
    if update || later {
        app.update_asked = true;
    }
    if update {
        app.start_update(ctx);
    }
}

/// Asks before a backup replaces your library.
fn restore_dialog(app: &mut App, ctx: &egui::Context) {
    let Some((label, lib)) = app.pending_restore.take() else {
        return;
    };
    let (mut keep, mut restore) = (true, false);
    egui::Modal::new(egui::Id::new("confirm_restore")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(400.0);
        ui.label(RichText::new(tr("Restore this backup?")).font(heavy(20.0)));
        ui.add_space(8.0);
        let body = format!(
            "{} ({}: {}, {}: {})\n\n{}",
            label,
            tr("Liked Songs"),
            lib.liked.len(),
            tr("Playlists"),
            lib.playlists.len(),
            tr("It replaces your likes, playlists and history. Your settings stay as they are, and your library as it is now is backed up first.")
        );
        ui.add(egui::Label::new(RichText::new(body).color(pal().text_muted)).wrap());
        ui.add_space(16.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if dialog_button(ui, "Restore", true, true).clicked() {
                restore = true;
            }
            let cancel = dialog_button(ui, "Cancel", false, true);
            if ui.memory(|m| m.focused().is_none()) {
                cancel.request_focus();
            }
            if cancel.clicked() {
                keep = false;
            }
        });
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            keep = false;
        }
    });
    if restore {
        app.restore_library(*lib, ctx);
    } else if keep {
        app.pending_restore = Some((label, lib));
    }
}

fn dialogs(app: &mut App, ctx: &egui::Context) {
    crash_dialog(app, ctx);
    report_dialog(app, ctx);
    update_dialog(app, ctx);
    restore_dialog(app, ctx);
    credits_dialog(app, ctx);
    choose_dialog(app, ctx);
    add_custom_dialog(app, ctx);
    import_review_dialog(app, ctx);
    import_dialog(app, ctx);
    online::account_dialog(app, ctx);
    personal::profile_dialog(app, ctx);
    // After the profile form, so cropping its picture shows on top of it.
    crop::crop_dialog(app, ctx);
    // "Pick artists you like": once, when you're starting out, after the other welcome windows.
    if app.picker.is_none() && !app.saved.artists_picked && app.account_dialog.is_none() && app.profile_editing.is_none() && app.intro.is_none() {
        if app.saved.followed_artists.is_empty() && app.saved.played_artists.len() < 5 {
            pick_artists::open(app, ctx);
        } else {
            app.saved.artists_picked = true; // you already have artists to start from
        }
    }
    pick_artists::show(app, ctx);
    if let Some(idx) = app.confirm_delete.take() {
        let name = app.saved.playlists.get(idx).map(|p| p.name.clone()).unwrap_or_default();
        let (mut keep, mut delete) = (true, false);
        egui::Modal::new(egui::Id::new("confirm_delete"))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new(tr("Delete playlist?")).font(heavy(metrics::HEADING)));
                ui.add_space(8.0);
                ui.label(RichText::new(tr("“{}” will be removed from your library. This can't be undone.").replace("{}", &name)).color(pal().text_muted));
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if danger_button(ui, "Delete").clicked() {
                        delete = true;
                    }
                    // Cancel gets focus first so Enter never deletes by accident.
                    let cancel = dialog_button(ui, "Cancel", false, true);
                    if ui.memory(|m| m.focused().is_none()) {
                        cancel.request_focus();
                    }
                    if cancel.clicked() {
                        keep = false;
                    }
                });
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        if delete {
            app.delete_playlist(idx, ctx);
        } else if keep {
            app.confirm_delete = Some(idx);
        }
    }

    if let Some((mut name, track)) = app.new_playlist.take() {
        let mut keep = true;
        let mut create = false;
        egui::Modal::new(egui::Id::new("new_playlist"))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new(tr("New playlist")).font(heavy(metrics::HEADING)));
                ui.add_space(12.0);
                let r = ui
                    .add(egui::TextEdit::singleline(&mut name).hint_text(tr("Playlist name")).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
                if ui.memory(|m| m.focused().is_none()) { r.request_focus(); }
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    create = true;
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if dialog_button(ui, "Create", true, true).clicked() {
                        create = true;
                    }
                    if dialog_button(ui, "Cancel", false, true).clicked() {
                        keep = false;
                    }
                });
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        if create {
            app.create_playlist(name, track, ctx);
        } else if keep {
            app.new_playlist = Some((name, track));
        }
    }

    if let Some((idx, mut name)) = app.rename_playlist.take() {
        let mut keep = true;
        let mut done = false;
        egui::Modal::new(egui::Id::new("rename_playlist"))
            .frame(dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new(tr("Rename playlist")).font(heavy(metrics::HEADING)));
                ui.add_space(12.0);
                let r = ui.add(egui::TextEdit::singleline(&mut name).desired_width(f32::INFINITY).margin(Margin::symmetric(10, 8)));
                if ui.memory(|m| m.focused().is_none()) { r.request_focus(); }
                if !name.trim().is_empty() && r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    done = true;
                }
                ui.add_space(16.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if dialog_button(ui, "Save", true, !name.trim().is_empty()).clicked() {
                        done = true;
                    }
                    if dialog_button(ui, "Cancel", false, true).clicked() {
                        keep = false;
                    }
                });
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    keep = false;
                }
            });
        if done {
            if let Some(p) = app.saved.playlists.get_mut(idx)
                && !name.trim().is_empty()
            {
                p.name = name.trim().to_string();
            }
        } else if keep {
            app.rename_playlist = Some((idx, name));
        }
    }
}

/// Use neutral primary buttons throughout the app. The red confirmation
/// always names the destructive action and Cancel receives initial focus.
fn dialog_button(ui: &mut Ui, label: &str, primary: bool, enabled: bool) -> egui::Response {
    let (fill, ink) = if primary { (pal().text, pal().bg) } else { (pal().surface, pal().text) };
    let b = egui::Button::new(RichText::new(tr(label)).font(semi(metrics::BODY)).color(ink))
        .min_size(vec2(96.0, metrics::CONTROL)).corner_radius(control_radius()).fill(fill)
        .stroke(if primary { Stroke::NONE } else { Stroke::new(1.0, control_edge()) });
    ui.add_enabled(enabled, b).on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn danger_button(ui: &mut Ui, label: &str) -> egui::Response {
    let text = RichText::new(tr(label)).font(semi(metrics::BODY)).color(Color32::WHITE);
    ui.add(egui::Button::new(text).min_size(vec2(96.0, metrics::CONTROL)).fill(DANGER_FILL).corner_radius(control_radius()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The "Import a playlist" window.
fn import_dialog(app: &mut App, ctx: &egui::Context) {
    if !app.import_open {
        return;
    }
    let mut close = false;
    let mut start = false;
    let modal = egui::Modal::new(egui::Id::new("import")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(500.0);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.label(RichText::new(tr("Import a playlist")).font(heavy(22.0)).color(pal().text));
        ui.add_space(8.0);
        ui.label(
            RichText::new(tr("Paste a link to a playlist or album. Pulse finds each song and makes a playlist of it."))
                .font(regular(13.5))
                .color(pal().text_muted),
        );
        ui.add_space(18.0);
        if let Some(job) = &app.import_running {
            let p = job.progress.lock().unwrap().clone();
            ui.horizontal(|ui| {
                ui.spinner();
                ui.add_space(4.0);
                let count = if p.total > 0 { format!("  {} / {}", p.done, p.total) } else { String::new() };
                ui.label(RichText::new(format!("{}{count}", tr(&p.status))).font(med(13.5)).color(pal().text));
            });
            ui.add_space(12.0);
            if p.total > 0 {
                ui.add(egui::ProgressBar::new(p.done as f32 / p.total as f32).desired_height(6.0).fill(pal().accent));
            }
            ui.add_space(22.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if dialog_button(ui, tr("Cancel"), false, true).clicked() {
                    app.cancel_import();
                }
            });
            return;
        }
        // The box: outlined, and tall enough to show a pasted list of songs.
        let songs = crate::import::spotify_track_ids(&app.import_url).len();
        let focus_id = egui::Id::new("import_box");
        let focused = ui.memory(|m| m.has_focus(focus_id));
        let r = Frame::new()
            .fill(pal().bg)
            .stroke(Stroke::new(if focused { 1.5 } else { 1.0 }, if focused { pal().accent_soft } else { control_edge() }))
            .corner_radius(r_sm())
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().max_height(84.0).show(ui, |ui| {
                    ui.add(
                        egui::TextEdit::multiline(&mut app.import_url)
                            .id(focus_id)
                            .frame(egui::Frame::NONE)
                            .hint_text("https://open.spotify.com/playlist/…")
                            .desired_rows(if songs > 1 { 4 } else { 1 })
                            .desired_width(f32::INFINITY),
                    )
                })
                .inner
            })
            .inner;
        if app.import_url.is_empty() && ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        // Enter starts the import (the line break it typed is dropped).
        let enter = r.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if enter {
            app.import_url = app.import_url.trim().to_string();
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            if songs > 1 {
                ui.label(RichText::new(format!("{} {songs} {}", icon::SPOTIFY_LOGO, tr("Spotify songs ready to import"))).font(med(12.5)).color(pal().accent_soft));
            } else {
                for (glyph, name) in [(icon::YOUTUBE_LOGO, "YouTube"), (icon::SPOTIFY_LOGO, "Spotify"), (icon::SOUNDCLOUD_LOGO, "SoundCloud")] {
                    ui.label(RichText::new(format!("{glyph}  {name}")).font(regular(12.5)).color(pal().text_faint));
                }
            }
        });
        ui.add_space(16.0);
        // Help for long playlists is optional and specific to Spotify.
        if songs <= 1 && (app.import_url.is_empty() || app.import_url.contains("spotify")) {
            egui::CollapsingHeader::new(tr("Spotify playlist with more than 100 songs?")).show(ui, |ui| {
                ui.label(RichText::new(tr("A Spotify link only shares the first 100. For all of them: open the playlist in the Spotify app, click a song, press Ctrl+A, then Ctrl+C, and paste here."))
                    .font(regular(13.0)).color(pal().text_muted));
            });
        }
        ui.add_space(22.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let ok = !app.import_url.trim().is_empty();
            if dialog_button(ui, tr("Import"), true, ok).clicked() || (enter && ok) {
                start = true;
            }
            if dialog_button(ui, tr("Cancel"), false, true).clicked() {
                close = true;
            }
        });
    });
    if start {
        app.start_import(ctx);
    }
    if (close || modal.should_close()) && app.import_running.is_none() {
        app.import_open = false;
    }
}

/// After an import: each song worth a look, as the other service named it, with the catalog
/// songs it might be.
fn import_review_dialog(app: &mut App, ctx: &egui::Context) {
    use crate::app::ReviewPick;
    use crate::import::ReviewWhy;
    let Some(r) = &mut app.import_review else { return };
    let (mut apply, mut close) = (false, false);
    let song = |t: &crate::deezer::Track| {
        let e = if t.explicit { " · E" } else { "" };
        format!("{} – {} · {}{e}", t.title, t.all_artists(), crate::widgets::fmt_duration(t.duration))
    };
    let modal = egui::Modal::new(egui::Id::new("import-review")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(600.0);
        ui.label(RichText::new("Check these songs").font(heavy(18.0)).color(pal().text));
        ui.label(RichText::new("Pulse wasn't sure about these. Pick the right song, or keep them as they are.").font(regular(13.0)).color(pal().text_muted));
        ui.add_space(10.0);
        egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
            for (n, (row, pick)) in r.rows.iter_mut().enumerate() {
                let o = &row.original;
                let len = if o.duration > 0 { format!(" · {}", crate::widgets::fmt_duration(o.duration)) } else { String::new() };
                ui.label(RichText::new(format!("{} – {}{len}", o.artist, o.title)).font(med(14.0)).color(pal().text));
                let why = match row.why {
                    ReviewWhy::LocalFile => "A local file in Spotify",
                    ReviewWhy::NotFound => "Not found in the catalog",
                    ReviewWhy::Unsure => "Maybe a different version",
                };
                ui.label(RichText::new(why).font(regular(12.0)).color(pal().text_muted));
                let shown = match *pick {
                    ReviewPick::Keep => "Keep as imported".to_string(),
                    ReviewPick::Song(k) => row.candidates.get(k).map(song).unwrap_or_default(),
                    ReviewPick::Remove => "Remove from playlist".to_string(),
                };
                egui::ComboBox::from_id_salt(("review", n)).selected_text(shown).width(560.0).show_ui(ui, |ui| {
                    ui.selectable_value(pick, ReviewPick::Keep, "Keep as imported");
                    for (k, t) in row.candidates.iter().enumerate() {
                        ui.selectable_value(pick, ReviewPick::Song(k), song(t));
                    }
                    ui.selectable_value(pick, ReviewPick::Remove, "Remove from playlist");
                });
                ui.add_space(10.0);
            }
        });
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dialog_button(ui, "Apply", true, true).clicked() {
                apply = true;
            }
            if dialog_button(ui, "Keep all", false, true).clicked() {
                close = true;
            }
        });
    });
    if apply {
        app.apply_import_review(ctx);
    } else if close || modal.should_close() {
        app.import_review = None;
    }
}

/// The "Choose version" window: search YouTube and pick the exact video a song plays.
fn choose_dialog(app: &mut App, ctx: &egui::Context) {
    let previewing = app.preview.as_ref().map(|p| p.video.clone());
    let Some(c) = &mut app.choose else { return };
    let (mut close, mut search, mut pick, mut reset) = (false, false, None, false);
    let mut preview: Option<(String, Option<f64>)> = None;
    let modal = egui::Modal::new(egui::Id::new("choose-version")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(460.0);
        ui.label(RichText::new(tr("Choose version")).font(heavy(metrics::HEADING)).color(pal().text));
        ui.label(RichText::new(format!("{} – {}", c.track.all_artists(), c.track.title)).font(med(13.5)).color(pal().text_muted));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut c.query).desired_width(318.0).hint_text(tr("Search YouTube")).margin(Margin::symmetric(10, 8)));
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if dialog_button(ui, "Search", true, c.results.is_some()).clicked() || (enter && c.results.is_some()) {
                search = true;
            }
        });
        ui.add_space(8.0);
        match &c.results {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Searching YouTube…").font(regular(13.0)).color(pal().text_muted));
                });
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).font(regular(13.0)).color(pal().text_muted));
            }
            Some(Ok(list)) => {
                egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                    for e in list {
                        let picked = c.chosen.as_deref() == Some(e.id.as_str());
                        ui.horizontal(|ui| {
                            // The video's picture, with a button to hear a short part of it.
                            let (art, resp) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::click());
                            artwork(ui, art, Some(&format!("https://i.ytimg.com/vi/{}/hqdefault.jpg", e.id)), CornerRadius::same(6));
                            let on = previewing.as_deref() == Some(e.id.as_str());
                            if on || resp.hovered() {
                                ui.painter().rect_filled(art, CornerRadius::same(6), Color32::from_black_alpha(140));
                                paint_icon(ui.painter(), art.center(), if on { icon::STOP } else { icon::PLAY }, filled_icon(20.0), Color32::WHITE);
                            }
                            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr(if on { "Stop preview" } else { "Play a short preview" })).clicked() {
                                preview = Some((e.id.clone(), e.duration));
                            }
                            ui.vertical(|ui| {
                                ui.set_width(270.0);
                                ui.label(RichText::new(&e.title).font(med(14.0)).color(pal().text));
                                let mut info = vec![e.channel.clone().or_else(|| e.uploader.clone()).unwrap_or_default()];
                                if let Some(d) = e.duration {
                                    info.push(crate::widgets::fmt_duration(d as u32));
                                }
                                if e.explicit == Some(true) {
                                    info.push("Explicit".into());
                                }
                                ui.label(RichText::new(info.join(" · ")).font(regular(12.0)).color(pal().text_muted));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if picked {
                                    ui.label(RichText::new(tr("In use")).font(med(metrics::META)).color(pal().text_muted));
                                } else if ui.button(tr("Use")).clicked() {
                                    pick = Some(e.id.clone());
                                }
                            });
                        });
                        ui.add_space(6.0);
                    }
                });
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if c.chosen.is_some() && dialog_button(ui, "Let Pulse choose", false, true).clicked() {
                reset = true;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if dialog_button(ui, "Close", false, true).clicked() {
                    close = true;
                }
            });
        });
    });
    if let Some((video, length)) = preview {
        app.toggle_preview(&video, length, ctx);
    }
    if search {
        app.stop_preview();
        app.search_choices(ctx);
    } else if let Some(v) = pick {
        app.stop_preview();
        app.use_version(Some(v), ctx);
    } else if reset {
        app.stop_preview();
        app.use_version(None, ctx);
    } else if close || modal.should_close() {
        app.stop_preview();
        app.choose = None;
    }
}

/// The "Add custom song" window: paste a YouTube or SoundCloud link, check what was found, add it.
fn add_custom_dialog(app: &mut App, ctx: &egui::Context) {
    let Some(a) = &mut app.add_custom else { return };
    let (mut close, mut read, mut add) = (false, false, false);
    let modal = egui::Modal::new(egui::Id::new("add-custom")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(420.0);
        ui.label(RichText::new(tr("Add custom song")).font(heavy(metrics::HEADING)).color(pal().text));
        ui.label(RichText::new(tr("Paste a YouTube or SoundCloud link, like an unreleased song.")).font(regular(12.5)).color(pal().text_muted));
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            let field = ui.add(egui::TextEdit::singleline(&mut a.link).desired_width(286.0).hint_text("https://…").margin(Margin::symmetric(10, 8)));
            if !field.has_focus() && a.link.is_empty() && a.found.is_none() && !a.busy {
                field.request_focus();
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let ready = !a.busy && !a.link.trim().is_empty();
            if dialog_button(ui, "Find", false, ready).clicked() || (enter && ready) {
                read = true;
            }
        });
        ui.add_space(8.0);
        if a.busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new(tr("Reading the link…")).font(regular(13.0)).color(pal().text_muted));
            });
        }
        if let Some(e) = &a.error {
            ui.label(RichText::new(tr(e)).font(regular(13.0)).color(pal().text_muted));
        }
        if let Some(t) = &a.found {
            ui.horizontal(|ui| {
                let (art, _) = ui.allocate_exact_size(Vec2::splat(72.0), Sense::hover());
                artwork(ui, art, t.art_small(), CornerRadius::same(8));
                ui.vertical(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut a.title).desired_width(320.0).hint_text(tr("Title")));
                    ui.add(egui::TextEdit::singleline(&mut a.artist).desired_width(320.0).hint_text(tr("Artist")));
                    if t.duration > 0 {
                        ui.label(RichText::new(crate::widgets::fmt_duration(t.duration)).font(regular(12.0)).color(pal().text_muted));
                    }
                });
            });
        }
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let label = if a.target == crate::app::CustomTarget::Liked { "Save to Liked Songs" } else { "Add to playlist" };
            if dialog_button(ui, label, true, a.found.is_some() && !a.title.trim().is_empty()).clicked() {
                add = true;
            }
            if dialog_button(ui, "Cancel", false, true).clicked() {
                close = true;
            }
        });
    });
    if add {
        app.add_custom_song(ctx);
    } else if read {
        app.read_custom_link(ctx);
    } else if close || modal.should_close() {
        app.add_custom = None;
    }
}

/// The "View credits" window.
fn credits_dialog(app: &mut App, ctx: &egui::Context) {
    let Some((t, data)) = &app.credits else {
        return;
    };
    let mut close = false;
    let modal = egui::Modal::new(egui::Id::new("credits")).frame(dialog_frame()).show(ctx, |ui| {
        ui.set_width(380.0);
        ui.horizontal(|ui| {
            let (art, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
            artwork(ui, art, t.art_small(), CornerRadius::same(6));
            ui.vertical(|ui| {
                ui.label(RichText::new("Credits").font(heavy(18.0)).color(pal().text));
                ui.label(RichText::new(&t.title).font(med(13.5)).color(pal().text_muted));
            });
        });
        ui.add_space(10.0);
        match data {
            None => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("Loading credits…").font(regular(13.0)).color(pal().text_muted));
                });
            }
            Some(Err(e)) => {
                ui.label(RichText::new(e).font(regular(13.0)).color(pal().text_muted));
            }
            Some(Ok(c)) => {
                let row = |ui: &mut Ui, label: &str, value: &str| {
                    ui.label(RichText::new(value).font(med(14.0)).color(pal().text));
                    ui.label(RichText::new(label).font(regular(12.0)).color(pal().text_muted));
                    ui.add_space(6.0);
                };
                if c.people.is_empty() {
                    row(ui, "Main artist", &t.artist.name);
                    for a in &t.featured {
                        row(ui, "Featured artist", &a.name);
                    }
                }
                for (name, role) in &c.people {
                    row(ui, role, name);
                }
                ui.separator();
                ui.add_space(4.0);
                if let Some(a) = &c.album {
                    row(ui, "Album", a);
                }
                if let Some(d) = &c.release_date {
                    row(ui, "Released", &pretty_date(d));
                }
                if !c.genres.is_empty() {
                    row(ui, "Genre", &c.genres.join(", "));
                }
                if let Some(l) = &c.label {
                    row(ui, "Label", l);
                }
                if let Some(b) = c.bpm {
                    row(ui, "Tempo", &format!("{b:.0} BPM"));
                }
                if let Some(i) = &c.isrc {
                    row(ui, "ISRC", i);
                }
            }
        }
        ui.add_space(6.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if dialog_button(ui, "Close", false, true).clicked() {
                close = true;
            }
        });
    });
    if close || modal.should_close() {
        app.credits = None;
    }
}

fn toast(app: &App, ctx: &egui::Context) {
    let Some((msg, at)) = &app.toast else { return };
    let age = ctx.input(|i| i.time) - at;
    let still = reduce_motion();
    let end = crate::app::toast_secs(msg);
    let alpha = if still {
        1.0
    } else if age < 0.15 {
        age / 0.15
    } else if age > end - 0.5 {
        (end - age) / 0.5
    } else {
        1.0
    }
    .clamp(0.0, 1.0) as f32;
    let screen = ctx.content_rect();
    // It rises into place as it fades in.
    let rise = if still || age >= 0.15 { 0.0 } else { (1.0 - crate::theme::ease_out((age / 0.15) as f32)) * 14.0 };
    egui::Area::new(egui::Id::new("toast")).order(egui::Order::Foreground).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -104.0 + rise)).interactable(false).show(
        ctx,
        |ui| {
            ui.set_max_width(screen.width() * 0.6);
            ui.multiply_opacity(alpha);
            Frame::new()
                .fill(pal().text)
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(16, 10))
                .shadow(egui::Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(120) })
                .show(ui, |ui| {
                    ui.label(RichText::new(msg).font(med(13.0)).color(pal().bg));
                });
        },
    );
    // Redraw quickly only while it fades in or out; in between, wake up when the fade-out
    // starts (it used to redraw 33 times a second the whole time it showed).
    let next = if still {
        3.5 - age
    } else if !(0.15..=3.0).contains(&age) {
        0.03
    } else {
        3.0 - age
    };
    ctx.request_repaint_after(std::time::Duration::from_secs_f64(next.max(0.01)));
}

/// "1 song" / "12 songs".
fn song_count(n: usize) -> String {
    format!("{n} {}", tr(if n == 1 { "song" } else { "songs" }))
}

/// "Single · 2024 · 3 songs". The count is left out when Deezer didn't give one,
/// rather than showing "0 songs".
fn release_line(a: &crate::deezer::AlbumInfo) -> String {
    let mut s = crate::i18n::tr(a.kind()).to_string();
    if let Some(y) = a.year() {
        s.push_str(&format!(" · {y}"));
    }
    if a.nb_tracks > 0 {
        s.push_str(&format!(" · {}", song_count(a.nb_tracks as usize)));
    }
    s
}

#[cfg(test)]
mod list_selection_tests {
    use super::*;
    use crate::app::{ListView, SortBy};

    #[test]
    fn changing_list_contents_clears_rows_and_anchor() {
        let before = ListView::default();
        let selected = || ("local".to_string(), [1].into_iter().collect(), Some(1));
        for after in [
            ListView { sort: SortBy::Title, ..before.clone() },
            ListView { search: "song".into(), ..before.clone() },
            ListView { genre: Some("Rock".into()), ..before.clone() },
        ] {
            let mut selection = selected();
            clear_changed_list_selection(&before, &after, &mut selection);
            assert!(selection.1.is_empty());
            assert_eq!(selection.2, None);
        }
        let mut selection = selected();
        let after = ListView { search_open: true, ..before.clone() };
        clear_changed_list_selection(&before, &after, &mut selection);
        assert_eq!(selection, selected());
    }
}
