//! A song's credits, release and related tracks.

use super::{Hero, hero, tracks_block, with_remote};
use crate::app::{App, Page, Route};
use crate::deezer::{AlbumInfo, Credits, Track};
use crate::i18n::tr;
use crate::theme::*;
use crate::widgets::*;
use egui::{Align, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;

pub fn song_page(app: &mut App, ui: &mut Ui, id: &str) {
    if id.starts_with("dz:") {
        with_remote(app, ui, |app, ui, page| {
            let Page::Song(p) = page else { return };
            draw(app, ui, &p.track, Some(&p.credits), p.album.as_ref(), &p.artist_top);
        });
    } else if let Some(t) = app.song_tracks.get(id).cloned() {
        draw(app, ui, &t, None, None, &[]);
    } else {
        empty_state(ui, icon::MUSIC_NOTE, "Song not found", "Open it again from a list.", None);
    }
}

fn draw(app: &mut App, ui: &mut Ui, t: &Track, credits: Option<&Credits>, album: Option<&(AlbumInfo, Vec<Track>)>, top: &[Track]) {
    let ctx = ui.ctx().clone();
    app.ensure_views(std::slice::from_ref(t));

    // Header: "Artist · Album · 2024 · 3:21 · 1,234,567 views"
    // The artists are links; the rest follows them.
    let artists: Vec<&crate::deezer::ArtistRef> = std::iter::once(&t.artist).chain(&t.featured).collect();
    let names: Vec<&str> = artists.iter().map(|a| a.name.as_str()).collect();
    let mut parts = vec![String::new()];
    if let Some((info, _)) = album {
        parts.push(info.title.clone());
        if let Some(y) = info.year() {
            parts.push(y.to_string());
        }
    } else if let Some(al) = &t.album {
        parts.push(al.title.clone());
    }
    if crate::fixes::shown_length(t) > 0 {
        parts.push(fmt_duration(crate::fixes::shown_length(t)));
    }
    if let Some((v, _)) = app.saved.views.get(&t.id) {
        parts.push(format!("{} {}", fmt_thousands(*v), tr("views")));
    }
    let sub = parts.join(" · ");
    let clicks = hero(
        ui,
        &Hero {
            editable: false,
            kind: tr("Song"),
            title: &t.title,
            subtitle: &sub,
            art: t.art_big(),
            glyph: icon::MUSIC_NOTE,
            round: false,
            banner: None,
            links: &names,
        },
    );
    if let Some(i) = clicks.link {
        let a = artists[i];
        if i == 0 {
            app.open_artist(t, &ctx);
        } else if crate::deezer::is_deezer_id(&a.id) {
            app.navigate(crate::app::Route::Artist(a.id.clone()), &ctx);
        }
    }

    // Play (the album from this song, so the music carries on), like, download, more.
    let current = app.current.as_ref().is_some_and(|c| c.id == t.id);
    let mut events = vec![];
    ui.horizontal(|ui| {
        if play_action(ui, current && app.is_playing(), current).clicked() {
            if current {
                app.toggle_play(&ctx);
            } else if let Some((_, tracks)) = album && let Some(i) = tracks.iter().position(|x| x.id == t.id) {
                app.play_list(tracks, i, &ctx);
            } else {
                app.play_list(std::slice::from_ref(t), 0, &ctx);
            }
        }
        if super::save_heart(ui, app.liked_ids.contains(&t.id)).clicked() {
            app.toggle_like(t, &ctx);
        }
        super::download_control(app, ui, std::slice::from_ref(t));
        dots_menu(ui, 20.0, tr("More options"), |ui| {
            let names = app.playlist_names();
            let mcx = MenuCtx {
                liked: app.liked_ids.contains(&t.id),
                playlists: &names,
                index: None,
                removable: false,
                queue_mode: false,
                downloaded: app.is_downloaded(&t.id),
            };
            track_menu(ui, t, &mcx, &mut events);
        });
    });
    if !events.is_empty() {
        app.handle_events(events, std::slice::from_ref(t), &ctx);
    }
    ui.add_space(12.0);

    // The header already links each artist.
    // Credits
    if let Some(c) = credits
        && (!c.people.is_empty() || c.label.is_some())
    {
        section_title(ui, "Credits", None);
        let frame = egui::Frame::new().fill(pal().surface).corner_radius(r_lg()).inner_margin(16.0);
        frame.show(ui, |ui| {
            ui.set_width(ui.available_width().min(720.0));
            for (name, role) in &c.people {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(name).font(med(14.0)).color(pal().text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(tr(role)).font(regular(12.5)).color(pal().text_muted));
                    });
                });
            }
            let mut facts = vec![];
            if let Some(d) = &c.release_date {
                facts.push(format!("{} {d}", tr("Released")));
            }
            if !c.genres.is_empty() {
                facts.push(c.genres.join(", "));
            }
            if let Some(l) = &c.label {
                facts.push(l.clone());
            }
            if !facts.is_empty() {
                ui.add_space(6.0);
                ui.painter().hline(ui.available_rect_before_wrap().x_range(), ui.cursor().top(), Stroke::new(1.0, pal().border));
                ui.add_space(6.0);
                ui.label(RichText::new(facts.join("  ·  ")).font(regular(12.5)).color(pal().text_muted));
            }
        });
    }

    // The artist's popular songs
    let others: Vec<Track> = top.iter().filter(|x| x.id != t.id).take(5).cloned().collect();
    if !others.is_empty() {
        section_title(ui, &format!("{} {}", tr("Popular tracks by"), t.artist.name), None);
        tracks_block(app, ui, "song_top", &others);
    }

    // The rest of the album, with this song highlighted.
    if let Some((info, tracks)) = album {
        ui.add_space(8.0);
        let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 72.0), Sense::click());
        a11y(ui, &resp, egui::WidgetType::Button, || info.title.clone());
        if resp.hot() {
            ui.painter().rect_filled(row, r_md(), pal().surface_hover);
        }
        let cover = Rect::from_min_size(row.min + vec2(8.0, 8.0), Vec2::splat(56.0));
        artwork(ui, cover, info.cover.as_deref(), r_sm());
        let kind = format!("{} · {}", tr(info.kind()), info.year().map(|y| y.to_string()).unwrap_or_default());
        paint_line(ui, pos2(cover.right() + 14.0, row.center().y - 18.0), kind.trim_end_matches(" · "), semi(11.0), pal().text_muted, 400.0);
        paint_line(ui, pos2(cover.right() + 14.0, row.center().y - 2.0), &info.title, semi(16.0), pal().text, 400.0);
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.navigate(Route::Album(info.id.clone()), &ctx);
        }
        super::album_tracks(app, ui, "song_album", tracks, &info.artist.name);
    }
}
