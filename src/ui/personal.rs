//! The personal parts: home page made from what you listen to, artist mixes,
//! your profile page, and the welcome screen where you make your profile.

use super::{Hero, album_grid_visits, hero, open_and_play, tracks_block, with_remote};
use crate::app::{App, Page, Place, Route, Visit, now_unix, top_artists};
use crate::i18n::tr;
use crate::theme::*;
use crate::widgets::*;
use egui::{Align, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;

/// Keep one way back to each release. Old libraries can have a listening
/// history but no album visits. Use the history to finish that first shelf.
fn shelf(albums: &[Visit], visits: &[Visit], history: &[crate::deezer::Track], playing: Option<&str>) -> Vec<Visit> {
    let mut items: Vec<Visit> = Vec::with_capacity(12);
    for item in visits.iter().chain(albums) {
        match &item.place {
            Place::Artist(_) | Place::Mix(_) | Place::Liked => continue,
            Place::Album(id) if playing == Some(id.as_str()) => continue,
            _ => {}
        }
        if !items.iter().any(|v| v.place == item.place) {
            items.push(item.clone());
        }
        if items.len() == 12 { return items; }
    }
    for song in history {
        let Some(album) = &song.album else { continue };
        if playing == Some(album.id.as_str()) || !crate::deezer::is_deezer_id(&album.id) { continue; }
        if items.iter().any(|v| matches!(&v.place, Place::Album(id) if id == &album.id)) { continue; }
        items.push(Visit {
            place: Place::Album(album.id.clone()), title: album.title.clone(), subtitle: song.artist.name.clone(),
            image: song.art_big().map(str::to_owned), round: false, count: 0, last: 0,
        });
        if items.len() == 12 { break; }
    }
    items
}

/// Returns whether anything personal precedes discovery on this page.
pub fn home(app: &mut App, ui: &mut Ui) -> bool {
    let playing = app.current.as_ref().and_then(|t| t.album.as_ref()).map(|a| a.id.as_str());
    let recent = shelf(&app.saved.played_albums, &app.saved.visits, &app.saved.recent, playing);
    let has_shelf = !recent.is_empty();
    if has_shelf {
        let cols = grid_columns(ui.available_width(), recent.len());
        let end = recent.len().saturating_sub(cols);
        let id = ui.id().with("release_shelf");
        let mut start = ui.data(|d| d.get_temp::<usize>(id).unwrap_or(0)).min(end);
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Jump back in")).font(heavy(metrics::TITLE)));
            if end > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui.add_enabled_ui(start < end, |ui| icon_button(ui, icon::CARET_RIGHT, 18.0, pal().text, tr("Next releases"))).inner.clicked() {
                        start = (start + cols).min(end);
                    }
                    if ui.add_enabled_ui(start > 0, |ui| icon_button(ui, icon::CARET_LEFT, 18.0, pal().text, tr("Previous releases"))).inner.clicked() {
                        start = start.saturating_sub(cols);
                    }
                    ui.data_mut(|d| d.insert_temp(id, start));
                });
            }
        });
        ui.add_space(10.0);
        album_grid_visits(app, ui, &recent[start..(start + cols).min(recent.len())], Some(1));
    }

    let artists = top_artists(&app.saved.played_artists, now_unix());
    let artists: Vec<Visit> = artists.into_iter().take(6).cloned().collect();
    let has_mixes = !artists.is_empty();
    let has_likes = !app.saved.liked.is_empty();
    let split = has_mixes && has_likes && ui.available_width() >= 620.0;
    let gap = 2.0 * metrics::GAP;
    let w = ui.available_width();
    let mix_w = if split { ((w - gap) * 0.40).round() } else { w };
    let mut action = None;
    if has_mixes {
        let columns = if split { 1 } else { ((w + metrics::GAP) / 288.0).floor().clamp(1.0, 3.0) as usize };
        let row_w = (mix_w - metrics::GAP * (columns - 1) as f32) / columns as f32;
        let mut draw_mixes = |ui: &mut Ui| {
            ui.set_width(mix_w);
            if has_shelf { section_title(ui, "Artist mixes", None); }
            else { super::page_title(ui, "Artist mixes", None); }
            ui.spacing_mut().item_spacing = vec2(metrics::GAP, 0.0);
            for row in artists.chunks(columns) {
                ui.horizontal(|ui| {
                    for artist in row {
                        let Place::Artist(id) = &artist.place else { continue };
                        let click = mix_row(ui, row_w, artist);
                        if !matches!(click, CardClick::None) { action = Some((Route::Mix(id.clone()), click)); }
                    }
                });
            }
        };
        if split {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.vertical(&mut draw_mixes);
                ui.vertical(|ui| {
                    ui.set_width(w - mix_w - gap);
                    liked_preview(app, ui, has_shelf);
                });
            });
        } else {
            ui.vertical(&mut draw_mixes);
        }
    }
    if has_likes && !split { liked_preview(app, ui, has_shelf || has_mixes); }
    if let Some((route, click)) = action {
        let ctx = ui.ctx().clone();
        match click {
            CardClick::Open => app.navigate(route, &ctx),
            CardClick::Play => open_and_play(app, route, &ctx),
            CardClick::Preview => app.preload(route, &ctx),
            CardClick::None => {}
        }
    }
    has_shelf || has_mixes || has_likes
}

fn liked_preview(app: &mut App, ui: &mut Ui, after_section: bool) {
    if !after_section {
        super::page_title(ui, "Liked Songs", None);
    } else if section_title(ui, "Liked Songs", Some("See all")) {
        app.navigate(Route::Liked, &ui.ctx().clone());
        return;
    }
    let tracks = app.liked_snapshot();
    super::tracks_block_ex(app, ui, "home_liked", &tracks[..tracks.len().min(6)], true);
}

/// Artist portraits on record labels distinguish mixes from album sleeves.
/// Open and play are separate keyboard targets.
fn mix_row(ui: &mut Ui, width: f32, artist: &Visit) -> CardClick {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 56.0), Sense::click());
    let id = resp.id.with("play_mix");
    let play = Rect::from_center_size(rect.right_center() - vec2(22.0, 0.0), Vec2::splat(metrics::CONTROL));
    let button = ui.interact(play, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let hot = resp.hovered() || button.hovered();
    if hot && hover_fx() {
        ui.painter().rect_filled(rect, r_md(), pal().surface_hover);
    }
    a11y(ui, &resp, egui::WidgetType::Button, || mix_title(&artist.title));
    a11y(ui, &button, egui::WidgetType::Button, || format!("{} {}", tr("Play"), mix_title(&artist.title)));
    if ui.is_rect_visible(rect) {
        let center = rect.left_center() + vec2(24.0, 0.0);
        let p = ui.painter();
        p.circle_filled(center, 23.0, Color32::from_gray(9));
        for radius in [20.0, 22.5] {
            p.circle_stroke(center, radius, Stroke::new(1.0, Color32::from_gray(59)));
        }
        let cover = Rect::from_center_size(center, Vec2::splat(36.0));
        if artist.image.is_some() {
            artwork(ui, cover, artist.image.as_deref(), CornerRadius::same(18));
        } else {
            artist_monogram(ui, cover, &artist.title, CornerRadius::same(18));
        }
        let x = center.x + 36.0;
        let g = one_line(ui, &artist.title, semi(metrics::BODY), pal().text, play.left() - x - 6.0);
        p.galley(pos2(x, center.y - g.size().y / 2.0), g, pal().text);
        let (fill, ink) = if button.hot() || button.has_focus() { play_colors() } else { (pal().surface, pal().text_muted) };
        p.circle_filled(play.center(), 16.0, fill);
        paint_icon(p, play.center(), icon::PLAY, filled_icon(14.0), ink);
    }
    if button.on_hover_text(tr("Play")).clicked() { return CardClick::Play; }
    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() { return CardClick::Open; }
    if hover_intent(ui, id, hot) { CardClick::Preview } else { CardClick::None }
}

/// Use the same name from Home, search and artist pages.
pub fn mix_title(artist: &str) -> String {
    if artist.is_empty() { tr("Artist mix").into() } else { tr("{} mix").replace("{}", artist) }
}

pub fn mix_page(app: &mut App, ui: &mut Ui, artist_id: &str) {
    let place = Place::Artist(artist_id.to_string());
    let seed = app.saved.played_artists.iter().find(|a| a.place == place).cloned();
    let artist_id = artist_id.to_string();
    with_remote(app, ui, |app, ui, page| {
        let Page::Tracks(tracks) = page else { return };
        // The artist's name and picture: from your history, else from the songs themselves.
        let from_songs = tracks.iter().find(|t| t.artist.id == artist_id).map(|t| (t.artist.name.clone(), t.artist.picture.clone()));
        let name = seed.as_ref().map(|s| s.title.clone()).or_else(|| from_songs.as_ref().map(|f| f.0.clone())).unwrap_or_default();
        let image = seed.as_ref().and_then(|s| s.image.clone()).or_else(|| from_songs.and_then(|f| f.1));
        let title = mix_title(&name);
        let sub = format!("{} · {}", super::song_count(tracks.len()), super::total_time(tracks));
        hero(ui, &Hero {
            editable: false, kind: "Playlist", title: &title, subtitle: &sub, art: image.as_deref(),
            glyph: icon::VINYL_RECORD, round: true, banner: None, links: &[],
        });
        app.note_visit(Place::Mix(artist_id.clone()), &title, "Artist mix", image.as_deref(), true);
        let ctx = ui.ctx().clone();
        super::autoplay_page(app, &ctx, tracks);
        super::action_row(app, ui, tracks);
        tracks_block(app, ui, "mix", tracks);
    });
}

/// A round profile picture, or the first letter of the name.
pub fn avatar(ui: &Ui, rect: Rect, app: &App) {
    let p = &app.saved.profile;
    let r = CornerRadius::same((rect.width() / 2.0).min(255.0) as u8);
    match &p.picture {
        Some(pic) => artwork(ui, rect, Some(&crate::settings::file_uri(pic)), r),
        None => {
            ui.painter().circle_filled(rect.center(), rect.width() / 2.0, pal().surface_active);
            let letter = p.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| icon::USER.to_string());
            let font = if p.name.is_empty() { regular(rect.width() * 0.5) } else { heavy(rect.width() * 0.45) };
            paint_icon(ui.painter(), rect.center(), letter, font, pal().text);
        }
    }
}

/// Your profile page.
pub fn profile_page(app: &mut App, ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let size = if ui.available_width() < 760.0 { 96.0 } else { 112.0 };
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), size), Sense::hover());
    let pic = Rect::from_min_size(rect.min, Vec2::splat(size));
    avatar(ui, pic, app);
    let edit = ui.interact(pic, egui::Id::new("profile_pic"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Edit profile"));
    a11y(ui, &edit, egui::WidgetType::Button, || tr("Edit profile").to_owned());
    if edit.hot() {
        ui.painter().circle_filled(pic.center(), size / 2.0, Color32::from_black_alpha(155));
        paint_icon(ui.painter(), pic.center(), icon::PENCIL_SIMPLE, regular(28.0), Color32::WHITE);
    }
    let tx = pic.right() + metrics::GAP;
    let tw = rect.right() - tx;
    let p = app.saved.profile.clone();
    let name = if p.name.is_empty() { tr("Your profile") } else { &p.name };
    let g = one_line(ui, name, heavy(metrics::TITLE), pal().text, tw);
    let name_rect = Rect::from_min_size(pos2(tx, rect.center().y - g.size().y / 2.0), g.size());
    paint_line(ui, pos2(tx, name_rect.top() - 22.0), tr("Profile"), med(metrics::META), pal().text_muted, tw);
    ui.painter().galley(name_rect.min, g, pal().text);
    let n_pl = app.saved.playlists.len();
    let since = if p.created > 0 {
        format!(" · {} {}", tr("Member since"), fmt_added(p.created, u64::MAX / 2).rsplit(' ').next().unwrap_or(""))
    } else {
        String::new()
    };
    let badge = if crate::account::session().is_some_and(|s| s.supporter) { format!(" · {} {}", icon::STAR, tr("Early supporter")) } else { String::new() };
    let stats = format!("{n_pl} {} · {} {}{since}{badge}", tr(if n_pl == 1 { "playlist" } else { "playlists" }), app.saved.liked.len(), tr("liked songs"));
    paint_line(ui, pos2(tx, name_rect.bottom() + 4.0), &stats, regular(metrics::BODY), pal().text_muted, tw);
    let name_click = ui.interact(name_rect, egui::Id::new("profile_name"), Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tr("Edit profile"));
    a11y(ui, &name_click, egui::WidgetType::Button, || format!("{} · {name}", tr("Edit profile")));
    if edit.clicked() || name_click.clicked() {
        app.profile_editing = Some(ProfileForm::from(&p));
    }
    ui.add_space(metrics::GAP - ui.spacing().item_spacing.y);

    let account = crate::account::session();
    ui.horizontal_wrapped(|ui| {
        if ghost_button(ui, icon::PENCIL_SIMPLE, "Edit profile").clicked() {
            app.profile_editing = Some(ProfileForm::from(&p));
        }
        // Signed in: your public profile is this page too.
        if let Some(s) = &account {
            if ghost_button(ui, icon::LINK, "Copy link").clicked() {
                ctx.copy_text(crate::account::profile_link(&s.username));
                app.toast(tr("Link copied"), &ctx);
            }
            if ghost_button(ui, icon::GLOBE, "Open on the website").clicked() {
                ctx.open_url(egui::OpenUrl::new_tab(format!("{}&me=1", crate::account::profile_link(&s.username))));
            }
            ui.label(RichText::new(format!("@{}", s.username)).font(med(13.0)).color(pal().text_muted));
        }
    });
    if !p.bio.is_empty() {
        ui.add_space(6.0);
        ui.label(RichText::new(&p.bio).font(regular(13.5)).color(pal().text_muted));
    }

    // Top artists
    let top: Vec<Visit> = top_artists(&app.saved.played_artists, now_unix()).into_iter().take(12).cloned().collect();
    if !top.is_empty() {
        section_title(ui, "Top artists", None);
        ui.label(RichText::new(tr("Only visible to you")).font(regular(12.0)).color(pal().text_muted));
        ui.add_space(4.0);
        album_grid_visits(app, ui, &top, Some(1));
    }

    // Your playlists, with sharing
    if !app.saved.playlists.is_empty() {
        section_title(ui, "Playlists", None);
        let mut share = None;
        let mut open = None;
        let names: Vec<(usize, String, usize, Option<String>)> =
            app.saved.playlists.iter().enumerate().map(|(i, pl)| (i, pl.name.clone(), pl.tracks.len(), app.playlist_art(i))).collect();
        for (i, name, n, art) in &names {
            ui.horizontal(|ui| {
                let (r, resp) = ui.allocate_exact_size(vec2(48.0, 48.0), Sense::click());
                artwork(ui, r, art.as_deref(), r_sm());
                ui.vertical(|ui| {
                    ui.add_space(6.0);
                    let t = ui.add(egui::Label::new(RichText::new(name).font(semi(14.0)).color(pal().text)).sense(Sense::click()));
                    ui.label(RichText::new(format!("{n} {}", tr(if *n == 1 { "song" } else { "songs" }))).font(regular(12.0)).color(pal().text_muted));
                    if t.clicked() || resp.clicked() {
                        open = Some(*i);
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, icon::SHARE_FAT, "Copy share code").clicked() {
                        share = Some(*i);
                    }
                });
            });
            ui.add_space(6.0);
        }
        if let Some(i) = share {
            app.share_playlist(i, &ctx);
        }
        if let Some(i) = open {
            app.navigate(Route::Local(i), &ctx);
        }
    }

    // Signed in: the playlists you made public, as others see them.
    if let Some(s) = &account
        && let Some(public) = crate::ui::own_public_profile(&s.username, &ctx)
        && !public.playlists.is_empty()
    {
        section_title(ui, "Public playlists", None);
        let cards: Vec<_> = public.playlists.iter().map(|l| l.info(&s.username)).collect();
        crate::ui::playlist_grid(app, ui, &cards, None);
    }

    // Recently played
    let recent: Vec<_> = app.saved.recent.iter().take(10).cloned().collect();
    if !recent.is_empty() {
        if section_title(ui, "Recently played", Some("Show all")) {
            app.navigate(Route::Recent, &ctx);
        }
        tracks_block(app, ui, "profile_recent", &recent);
    }
}

/// The profile form (welcome screen and "Edit profile").
#[derive(Debug, Clone, Default)]
pub struct ProfileForm {
    pub name: String,
    pub bio: String,
    pub picture: Option<std::path::PathBuf>,
    /// First launch ("Create your profile") rather than editing.
    pub welcome: bool,
}

impl ProfileForm {
    pub fn from(p: &crate::app::Profile) -> Self {
        Self { name: p.name.clone(), bio: p.bio.clone(), picture: p.picture.clone(), welcome: false }
    }
}

/// Usernames: 2–30 characters; letters, numbers, spaces, `_ . -`.
pub fn check_name(name: &str) -> Result<(), &'static str> {
    let n = name.trim();
    if n.chars().count() < 2 {
        return Err("Pick a name with at least 2 characters.");
    }
    if n.chars().count() > 30 {
        return Err("Names can be up to 30 characters.");
    }
    if !n.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '_' | '.' | '-')) {
        return Err("Use letters, numbers, spaces, _ . or -");
    }
    Ok(())
}

/// The "Create your profile" / "Edit profile" window: picture on the left (click to
/// pick one, then crop it), name and bio on the right, pill buttons like Pulse's other
/// windows. Enter saves, Esc cancels.
pub fn profile_dialog(app: &mut App, ctx: &egui::Context) {
    let Some(mut form) = app.profile_editing.take() else { return };
    let mut keep = true;
    let mut save = false;
    let mut pick = false;
    // The crop window is on top: this one waits under it.
    let cropping = app.crop.is_some();
    egui::Modal::new(egui::Id::new("profile_form")).frame(super::dialog_frame()).show(ctx, |ui| {
        ui.set_width(440.0);
        if form.welcome {
            ui.vertical_centered(|ui| {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::hover());
                pulse_mark(ui.painter(), r.center(), 44.0, pal().accent_soft);
                ui.add_space(8.0);
                ui.label(RichText::new(tr("Welcome to Pulse")).font(heavy(24.0)).color(pal().text));
                ui.label(
                    RichText::new(tr("Create your profile. It's saved on this computer only: no email or password."))
                        .font(regular(13.0))
                        .color(pal().text_muted),
                );
            });
        } else {
            ui.label(RichText::new(tr("Edit profile")).font(heavy(20.0)).color(pal().text));
            ui.label(RichText::new(tr("How you appear on your profile and to friends.")).font(regular(13.0)).color(pal().text_muted));
        }
        ui.add_space(18.0);
        ui.horizontal_top(|ui| {
            // Picture, with a camera badge: click to choose one.
            ui.vertical(|ui| {
                ui.set_width(112.0);
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(112.0), Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                a11y(ui, &resp, egui::WidgetType::Button, || tr("Choose picture").to_owned());
                let c = r.center();
                match &form.picture {
                    Some(p) => artwork(ui, r, Some(&crate::settings::file_uri(p)), CornerRadius::same(56)),
                    None => {
                        ui.painter().circle_filled(c, 56.0, pal().surface_active);
                        paint_icon(ui.painter(), c, icon::USER, regular(40.0), pal().text_muted);
                    }
                }
                if resp.hot() {
                    ui.painter().circle_filled(c, 56.0, Color32::from_black_alpha(110));
                    paint_icon(ui.painter(), c, icon::CAMERA, regular(26.0), Color32::WHITE);
                }
                ui.painter().circle_stroke(c, 56.0, Stroke::new(1.0, pal().border));
                let badge = pos2(r.right() - 16.0, r.bottom() - 16.0);
                ui.painter().circle_filled(badge, 15.0, pal().accent);
                ui.painter().circle_stroke(badge, 15.0, Stroke::new(3.0, pal().surface));
                paint_icon(ui.painter(), badge, icon::PENCIL_SIMPLE, regular(14.0), Color32::WHITE);
                focus_ring(ui, &resp);
                if resp.clicked() {
                    pick = true;
                }
                if form.picture.is_some() {
                    ui.add_space(6.0);
                    ui.vertical_centered(|ui| {
                        if ui.add(egui::Button::new(RichText::new(tr("Remove")).font(med(12.5)).color(pal().text_muted)).frame_when_inactive(false).corner_radius(12)).clicked() {
                            form.picture = None;
                        }
                    });
                }
            });
            ui.add_space(18.0);
            ui.vertical(|ui| {
                let field = |ui: &mut Ui, text: &mut String, hint: &str, limit: usize| {
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .hint_text(tr(hint))
                            .char_limit(limit)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::symmetric(12, 9))
                            .font(regular(14.0)),
                    )
                };
                ui.label(RichText::new(tr("Username")).font(med(12.5)).color(pal().text_muted));
                ui.add_space(2.0);
                let r = field(ui, &mut form.name, "What should we call you?", 30);
                if form.welcome && form.name.is_empty() && !r.has_focus() && !cropping {
                    r.request_focus();
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    save = true;
                }
                // The name's problem, right under it.
                if let Some(p) = check_name(&form.name).err().filter(|_| !form.name.is_empty()) {
                    ui.add_space(3.0);
                    ui.label(RichText::new(tr(p)).font(regular(12.0)).color(pal().accent_soft));
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tr("About you (optional)")).font(med(12.5)).color(pal().text_muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}/120", form.bio.chars().count())).font(regular(11.5)).color(pal().text_muted));
                    });
                });
                ui.add_space(2.0);
                let r = field(ui, &mut form.bio, "A line about you or your music", 120);
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    save = true;
                }
            });
        });
        let problem = check_name(&form.name).err();
        ui.add_space(20.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let label = if form.welcome { tr("Create profile") } else { tr("Save") };
            if super::dialog_button(ui, label, true, problem.is_none()).clicked() {
                save = true;
            }
            let cancel = if form.welcome { tr("Later") } else { tr("Cancel") };
            if super::dialog_button(ui, cancel, false, true).clicked() || (!cropping && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                keep = false;
                if form.welcome {
                    app.saved.profile.skipped = true;
                }
            }
        });
    });
    // A picture to crop (round) before it's used.
    #[cfg(windows)]
    if pick && let Some(file) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "webp"]).pick_file() {
        app.crop = Some(super::crop::CropJob::open(file, super::crop::CropFor::Profile));
    }
    #[cfg(not(windows))]
    let _ = pick;
    if save && !cropping && check_name(&form.name).is_ok() {
        if let Err(e) = app.save_profile(&form) {
            app.toast(&e, ctx);
        }
        keep = false;
    }
    if keep {
        app.profile_editing = Some(form);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn release_shelf_skips_duplicates_and_the_current_album() {
        use super::*;
        use crate::deezer::{AlbumRef, Track};
        let songs: Vec<_> = (0..20).map(|id| Track {
            album: Some(AlbumRef { id: id.to_string(), title: format!("Album {id}") }),
            ..Track::default()
        }).collect();
        let visits = shelf(&[], &[], &songs, None);
        assert_eq!(visits.len(), 12);
        let list = shelf(&visits[..2], &visits[..1], &songs, Some("0"));
        assert_eq!(list.len(), 12);
        assert_eq!(list[0].place, Place::Album("1".to_string()));
        assert!(!list.iter().any(|v| v.place == Place::Album("0".to_string())));
        assert_eq!(list[11].place, Place::Album("12".to_string()));
    }

    #[test]
    fn usernames() {
        assert!(super::check_name("tacent").is_ok());
        assert!(super::check_name("DJ x.y-z_1").is_ok());
        assert!(super::check_name("a").is_err());
        assert!(super::check_name("<script>").is_err());
        assert!(super::check_name(&"a".repeat(31)).is_err());
    }
}
