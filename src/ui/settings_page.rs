//! The Settings page.

use crate::app::App;
use crate::i18n::tr;
use crate::settings::{EQ_BANDS, EQ_MAX_DB, EQ_PRESETS, Language, Quality, fmt_bytes};
use crate::theme::*;
use crate::widgets::*;
use egui::{Align, Align2, Color32, CornerRadius, Layout, Rect, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};
use egui_phosphor::regular as icon;

/// Navigation stays in view on long settings pages. Its key also identifies
/// the scroll area, so switching tabs never lands halfway down a different page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(super) enum SettingsTab {
    #[default]
    Appearance,
    Playback,
    Library,
    Account,
    About,
}

pub(super) fn tabs(ui: &mut Ui) -> SettingsTab {
    use SettingsTab::*;
    let key = egui::Id::new("settings_section");
    let mut current = ui.data(|d| d.get_temp::<SettingsTab>(key)).unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = metrics::SECTION;
        ui.label(RichText::new(tr("Settings")).font(heavy(metrics::TITLE)));
        for (id, label) in [(Appearance, "Appearance"), (Playback, "Playback"), (Library, "Library"), (Account, "Account"), (About, "About")] {
            if tab(ui, tr(label), id == current).clicked() {
                current = id;
                ui.data_mut(|d| d.insert_temp(key, id));
            }
        }
    });
    current
}

pub(super) fn settings_page(app: &mut App, ui: &mut Ui, current: SettingsTab) {
    let ctx = ui.ctx().clone();
    let before = app.saved.settings.clone();
    let autoplay_before = app.saved.autoplay;
    ui.set_max_width(ui.available_width().min(1024.0));
    ui.spacing_mut().interact_size.y = metrics::ICON_TARGET;
    match current {
        SettingsTab::Appearance => appearance(app, ui),
        SettingsTab::Playback => playback(app, ui),
        SettingsTab::Library => library(app, ui, &ctx),
        SettingsTab::Account => account(app, ui, &ctx),
        SettingsTab::About => about(app, ui, &ctx),
    }
    if app.saved.settings != before || app.saved.autoplay != autoplay_before {
        app.apply_settings(&before, &ctx);
    }
}

fn appearance(app: &mut App, ui: &mut Ui) {
    themes_section(app, ui);
    let s = &mut app.saved.settings;
    section(ui, tr("Accessibility"));
    row(ui, tr("High contrast mode"), tr("Stronger colors and borders, easier to read."), |ui| {
        switch(ui, &mut s.high_contrast, tr("High contrast mode"));
    });
    row(ui, tr("Reduce motion"), tr("Skips the launch animation and turns off moving backgrounds and transitions."), |ui| {
        switch(ui, &mut s.reduce_motion, tr("Reduce motion"));
    });
    row(ui, tr("Language"), "", |ui| {
        egui::ComboBox::from_id_salt("language").selected_text(s.language.native_name()).width(180.0).show_ui(ui, |ui| {
            for l in Language::ALL {
                ui.selectable_value(&mut s.language, l, l.native_name());
            }
        });
    });
    if layout().backdrop && !s.reduce_motion {
        row(ui, tr("Moving background"), tr("In themes with a song-colored background, let it drift slowly while music plays."), |ui| {
            switch(ui, &mut s.moving_background, tr("Moving background"));
        });
    }
    section(ui, tr("Mini player"));
    row(
        ui,
        tr("Show the mini player"),
        tr(
            "A small window with the song and controls that stays on top of games (Ctrl+M). Drag it anywhere. Over a game it shows in borderless or windowed mode, not exclusive full screen.",
        ),
        |ui| {
            switch(ui, &mut s.mini_open, tr("Show the mini player"));
        },
    );
    row(ui, tr("Always on top"), tr("Keep it above other windows."), |ui| {
        switch(ui, &mut s.mini_on_top, tr("Always on top"));
    });
    row(ui, tr("Show the lyric being sung"), tr("For songs with synced lyrics, the mini player shows the current line instead of the artists."), |ui| {
        switch(ui, &mut s.mini_lyrics, tr("Show the lyric being sung"));
    });
}

/// Derived from the saved audio settings. Opening Playback never normalizes
/// somebody's existing values. Only choosing a different mode writes them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Transition {
    Off,
    Gapless,
    Crossfade,
    Automix,
}

impl Transition {
    const ALL: [Self; 4] = [Self::Off, Self::Gapless, Self::Crossfade, Self::Automix];

    fn current(s: &crate::settings::Settings) -> Self {
        if s.automix { Self::Automix }
        else if s.crossfade_secs > 0.0 { Self::Crossfade }
        else if s.gapless { Self::Gapless }
        else { Self::Off }
    }

    fn apply(self, s: &mut crate::settings::Settings) {
        s.automix = self == Self::Automix;
        s.gapless = self == Self::Gapless;
        s.crossfade_secs = match self {
            Self::Off | Self::Gapless => 0.0,
            Self::Crossfade if s.crossfade_secs <= 0.0 => 5.0,
            Self::Crossfade | Self::Automix => s.crossfade_secs,
        };
    }

    fn label(self) -> &'static str {
        tr(match self {
            Self::Off => "Off",
            Self::Gapless => "Gapless playback",
            Self::Crossfade => "Crossfade songs",
            Self::Automix => "Automix",
        })
    }
}

fn transitions(ui: &mut Ui, s: &mut crate::settings::Settings) {
    let previous = Transition::current(s);
    let mut selected = previous;
    let description = tr(match selected {
        Transition::Off => "Play each song from start to finish.",
        Transition::Gapless => "Start the next song with no silence in between.",
        Transition::Crossfade => "Fade each song into the next.",
        Transition::Automix => "Skip silent endings and blend songs for at least 6 seconds.",
    });
    row(ui, tr("Between songs"), description, |ui| {
        egui::ComboBox::from_id_salt("transition").selected_text(selected.label()).width(180.0).show_ui(ui, |ui| {
            for mode in Transition::ALL {
                ui.selectable_value(&mut selected, mode, mode.label());
            }
        });
    });
    if selected != previous { selected.apply(s); }
    if matches!(selected, Transition::Crossfade | Transition::Automix) {
        let min = if selected == Transition::Automix { 6.0 } else { 1.0 };
        let mut seconds = s.crossfade_secs.clamp(min, 10.0);
        row(ui, tr("Fade duration"), "", |ui| {
            ui.spacing_mut().slider_width = 116.0;
            let slider = egui::Slider::new(&mut seconds, min..=10.0).step_by(1.0).fixed_decimals(0).suffix(" s");
            if ui.add(slider).changed() {
                s.crossfade_secs = seconds;
            }
        });
    }
}

fn playback(app: &mut App, ui: &mut Ui) {
    let s = &mut app.saved.settings;
    section(ui, tr("Audio quality"));
    row(ui, tr("Streaming quality"), tr("Low uses less data. High is the best YouTube offers (usually 128 kbps AAC)."), |ui| {
        quality_combo(ui, "stream_q", &mut s.stream_quality);
    });
    row(ui, tr("Download"), tr("Quality of songs you download for offline listening."), |ui| {
        quality_combo(ui, "download_q", &mut s.download_quality);
    });
    section(ui, tr("Playback"));
    row(ui, tr("Autoplay"), tr("When your queue ends, keep playing similar songs."), |ui| {
        switch(ui, &mut app.saved.autoplay, tr("Autoplay"));
    });
    transitions(ui, s);
    row(ui, tr("Explicit songs"), tr("Play the uncensored version of a song when there is one. Off: Pulse picks the clean version instead."), |ui| {
        switch(ui, &mut s.explicit, tr("Explicit songs"));
    });
    row(ui, tr("Mono audio"), tr("Plays the same sound from left and right speakers."), |ui| {
        switch(ui, &mut s.mono, tr("Mono audio"));
    });
    row(ui, tr("Equalizer"), tr("Shape the sound with presets or by dragging the points."), |ui| {
        switch(ui, &mut s.eq_enabled, tr("Equalizer"));
    });
    if s.eq_enabled {
        equalizer_editor(ui, s);
    }
    section(ui, tr("Performance"));
    row(
        ui,
        tr("Mode"),
        tr(
            "Gaming Mode pauses the extras while you play a game (Ctrl+G). Ultra-low resource also drops pictures in lists and redraws less. Music plays exactly the same in every mode.",
        ),
        |ui| {
            egui::ComboBox::from_id_salt("performance").selected_text(tr(s.perf_mode.label())).width(180.0).show_ui(ui, |ui| {
                for m in [crate::perf::Mode::Normal, crate::perf::Mode::Gaming, crate::perf::Mode::UltraLow] {
                    ui.selectable_value(&mut s.perf_mode, m, tr(m.label()));
                }
            });
        },
    );
    if s.perf_mode != crate::perf::Mode::Normal {
        ui.label(RichText::new(tr("Paused in this mode (tick one to keep it on):")).font(semi(12.5)).color(pal().text_muted));
        for e in crate::perf::Extra::ALL.into_iter().filter(|e| e.off_in(s.perf_mode)) {
            let key = crate::perf::key(e).to_string();
            let mut keep = s.perf_keep.contains(&key);
            if ui.checkbox(&mut keep, tr(e.label())).changed() {
                if keep {
                    s.perf_keep.push(key);
                } else {
                    s.perf_keep.retain(|k| *k != key);
                }
            }
        }
        ui.add_space(6.0);
    }
}

fn storage_limit(ui: &mut Ui, id: &str, selected: &mut u64, choices: &[u64]) {
    let label = |mb: u64| match mb {
        0 => tr("Off").to_string(),
        n if n.is_multiple_of(1000) => format!("{} GB", n / 1000),
        n => format!("{n} MB"),
    };
    egui::ComboBox::from_id_salt(id).selected_text(label(*selected)).width(180.0).show_ui(ui, |ui| {
        for &mb in choices {
            ui.selectable_value(selected, mb, label(mb));
        }
    });
}

fn library(app: &mut App, ui: &mut Ui, ctx: &egui::Context) {
    section(ui, tr("Your Library"));
    let music = crate::settings::music_dir().map(|p| p.display().to_string()).unwrap_or_default();
    let mut open_import = false;
    row(ui, tr("Import a playlist"), tr("Bring in a playlist from YouTube, Spotify or SoundCloud."), |ui| {
        open_import = ui.button(tr("Import")).clicked();
    });
    if open_import {
        app.import_open = true;
    }
    let s = &mut app.saved.settings;
    row(ui, tr("Show Local Files"), &format!("{} {music}", tr("Songs from your Music folder:")), |ui| {
        switch(ui, &mut s.show_local_files, tr("Show Local Files"));
    });
    section(ui, tr("Storage"));
    let size = *app.cache_size.get_or_insert_with(crate::app::cache_size);
    let mut clear = false;
    row(ui, tr("Cache"), &format!("{} {}", tr("Temporary files Pulse can download again:"), fmt_bytes(size)), |ui| {
        clear = ui.button(tr("Clear cache")).clicked();
    });
    row(
        ui,
        tr("Space for saved pictures"),
        tr("Covers and artist photos are kept so they aren't downloaded again. The oldest go first when this fills up."),
        |ui| {
            storage_limit(ui, "cache_art", &mut s.art_cache_mb, &[100, 300, 1000]);
        },
    );
    row(
        ui,
        tr("Space for played songs"),
        tr("Songs you've played are kept for a while, so they start at once next time. The ones you haven't played for longest go first."),
        |ui| {
            storage_limit(ui, "cache_audio", &mut s.replay_cache_mb, &[0, 500, 1000, 3000]);
        },
    );
    let offline = s.offline_dir();
    row(ui, tr("Offline storage location"), &offline.display().to_string(), |ui| {
        #[cfg(windows)]
        if ui.button(tr("Change location")).clicked()
            && let Some(dir) = rfd::FileDialog::new().set_directory(&offline).pick_folder()
        {
            s.offline_dir = Some(dir);
        }
        if s.offline_dir.is_some() && ui.button(tr("Reset")).clicked() {
            s.offline_dir = None;
        }
    });
    if clear { app.clear_cache(ctx); }
    your_data_section(app, ui, ctx);
}

fn account(app: &mut App, ui: &mut Ui, ctx: &egui::Context) {
    if crate::account::session().is_none() {
        section(ui, tr("Your profile"));
        row(ui, tr("Profile"), tr("Your name and picture on this computer."), |ui| {
            if ui.button(tr("Open")).clicked() { app.navigate(crate::app::Route::Profile, ctx); }
        });
    }
    if crate::account::available() {
        section(ui, tr("Account"));
        super::online::account_settings(app, ui, &|ui, title, body, control| row(ui, title, body, |ui| control(ui)));
    }
    if crate::discord::available() {
        section(ui, "Discord");
        row(
            ui,
            tr("Show what you're listening to"),
            tr("Your Discord profile shows the song, artists and cover while Pulse plays. Pulse talks to the Discord app on this PC, so it needs to be open."),
            |ui| {
                switch(ui, &mut app.saved.settings.discord_status, tr("Show what you're listening to"));
            },
        );
        if app.saved.settings.discord_status {
            discord_link(ui);
        }
    }
}

fn about(app: &mut App, ui: &mut Ui, ctx: &egui::Context) {
    updates_section(app, ui, ctx);
    section(ui, tr("Troubleshooting"));
    row(ui, tr("Diagnostics"), tr("Versions, storage, a self-test and recent problems, for when something isn't working."), |ui| {
        if ui.button(tr("Open")).clicked() {
            app.navigate(crate::app::Route::Diagnostics, ctx);
        }
    });
    row(ui, tr("Report a problem"), tr("Tell the Pulse team what went wrong. Only the developer can read it."), |ui| {
        if ui.button(tr("Report")).clicked() {
            app.report = Some((String::new(), true));
        }
    });
    row(ui, tr("First-time setup"), tr("Go through the welcome steps again: account, artists, settings and theme."), |ui| {
        if ui.button(tr("Run again")).clicked() {
            app.setup = Some(crate::ui::setup::Setup::new());
        }
    });
    row(ui, tr("Music info by Deezer"), "Song info, artwork and charts from Deezer. Audio from YouTube.", |ui| {
        if ui.button(tr("Open")).clicked() {
            ui.ctx().open_url(egui::OpenUrl::new_tab("https://www.deezer.com"));
        }
    });
    supporters_section(ui);
}

/// Checking for and installing new versions.
fn updates_section(app: &mut App, ui: &mut Ui, ctx: &egui::Context) {
    use crate::update::Status;
    section(ui, tr("Updates"));
    row(
        ui,
        tr("Check for updates"),
        tr(
            "Each time it opens, Pulse asks GitHub whether there's a newer version. Nothing is installed until you choose Update now, and only if it's signed by Pulse.",
        ),
        |ui| {
            switch(ui, &mut app.saved.settings.check_updates, tr("Check for updates"));
        },
    );
    let status = match &app.updater.status {
        Status::Idle => String::new(),
        Status::Checking => tr("Checking…").to_string(),
        Status::UpToDate => tr("You have the newest version.").to_string(),
        Status::Available(r) => format!("{} {} {}", tr("Pulse"), r.version, tr("is available.")),
        Status::Downloading(_, p) => format!("{} {:.0}%", tr("Downloading…"), p.lock().map(|v| *v).unwrap_or(0.0) * 100.0),
        Status::Installing => tr("Installing…").to_string(),
        Status::Failed(e) | Status::InstallFailed(_, e) => e.clone(),
    };
    let body = if status.is_empty() { tr("Installed version").to_string() } else { status };
    let available = matches!(app.updater.status, Status::Available(_) | Status::InstallFailed(..));
    row(ui, &format!("Pulse {}", env!("CARGO_PKG_VERSION")), &body, |ui| {
        if available {
            if super::dialog_button(ui, "Update now", true, true).clicked() {
                app.start_update(ctx);
            }
        } else {
            ui.add_enabled_ui(!app.updater.busy(), |ui| {
                if ui.button(tr("Check now")).clicked() {
                    app.updater.check(ctx);
                }
            });
        }
    });
}

/// "Early supporters": the people Pulse thanks by name. Read once per session, in the
/// background; nothing shows until there's a list.
fn supporters_section(ui: &mut Ui) {
    use std::sync::{Mutex, OnceLock};
    static LIST: OnceLock<Mutex<Option<Vec<String>>>> = OnceLock::new();
    let list = LIST.get_or_init(|| {
        let ctx = ui.ctx().clone();
        std::thread::spawn(move || {
            if let Ok(names) = crate::account::supporters() {
                *LIST.get().unwrap().lock().unwrap() = Some(names);
                ctx.request_repaint();
            }
        });
        Mutex::new(None)
    });
    let Some(names) = list.lock().unwrap().clone().filter(|n| !n.is_empty()) else { return };
    section(ui, tr("Early supporters"));
    ui.label(RichText::new(tr("The people who believed in Pulse from the start. Thank you!")).color(pal().text_muted));
    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for n in names {
            // Measured first, so the row knows each chip's width and wraps whole chips.
            let text = format!("{} @{n}", icon::STAR);
            let galley = ui.painter().layout_no_wrap(text, med(12.5), pal().text);
            let size = galley.size() + vec2(20.0, 8.0);
            let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("@{n}")));
            ui.painter().rect(rect, 12.0, pal().surface, Stroke::new(1.0, pal().border), egui::StrokeKind::Inside);
            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, pal().text);
        }
    });
}

/// The Windows save or open dialog for a backup file (none elsewhere).
fn ask_backup_file(save: bool) -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        let d = rfd::FileDialog::new().add_filter("Pulse backup", &["json"]);
        if save { d.set_file_name("pulse-library.json").save_file() } else { d.pick_file() }
    }
    #[cfg(not(windows))]
    {
        let _ = save;
        None
    }
}

/// Backups of your library: automatic daily ones, plus making, exporting, importing
/// and restoring them.
fn your_data_section(app: &mut App, ui: &mut Ui, ctx: &egui::Context) {
    section(ui, tr("Your data"));
    ui.add(
        egui::Label::new(
            RichText::new(tr("Pulse backs up your likes, playlists and history once a day and keeps the last seven. Backups stay on this PC."))
                .color(pal().text_muted),
        )
        .wrap(),
    );
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        if ghost_button(ui, icon::FLOPPY_DISK, "Back up now").clicked() {
            match crate::backup::write(&app.saved, crate::backup::Kind::Manual) {
                Ok(_) => app.toast(tr("Library backed up"), ctx),
                Err(e) => app.toast(&e, ctx),
            }
            app.refresh_backups();
        }
        if ghost_button(ui, icon::EXPORT, "Export…").clicked()
            && let Some(path) = ask_backup_file(true)
        {
            match crate::backup::write_to(&app.saved, &path) {
                Ok(()) => app.toast(tr("Library exported"), ctx),
                Err(e) => app.toast(&e, ctx),
            }
        }
        if ghost_button(ui, icon::DOWNLOAD_SIMPLE, "Import…").clicked()
            && let Some(path) = ask_backup_file(false)
        {
            match crate::backup::read(&path) {
                Ok(lib) => {
                    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    app.pending_restore = Some((name, Box::new(lib)));
                }
                Err(e) => app.toast(&e, ctx),
            }
        }
        if ghost_button(ui, icon::FOLDER_OPEN, "Open folder").clicked() {
            let _ = std::fs::create_dir_all(crate::backup::dir());
            crate::settings::open_folder(ctx, &crate::backup::dir());
        }
    });
    // The backups, read in the background when Settings opens (and after making one).
    let Some(list) = app.backup_list(ctx).map(<[_]>::to_vec) else { return };
    ui.add_space(10.0);
    if list.is_empty() {
        ui.label(RichText::new(tr("No backups yet. The first one is made today.")).font(regular(12.5)).color(pal().text_faint));
    } else {
        // Deleting can't be undone: a second step says so before anything goes.
        let ask_id = egui::Id::new("backups_confirm_delete");
        if ui.data(|d| d.get_temp::<bool>(ask_id).unwrap_or(false)) {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(tr("Delete all backups? This can't be undone. Your library stays.")).font(med(13.0)).color(pal().text));
                if super::danger_button(ui, "Delete").clicked() {
                    let n = crate::backup::delete_all();
                    app.toast(&format!("{} {n}", tr("Backups deleted:")), ctx);
                    app.refresh_backups();
                    ui.data_mut(|d| d.remove::<bool>(ask_id));
                }
                if super::dialog_button(ui, "Cancel", false, true).clicked() {
                    ui.data_mut(|d| d.remove::<bool>(ask_id));
                }
            });
        } else if ghost_button(ui, icon::TRASH, "Delete backups").clicked() {
            ui.data_mut(|d| d.insert_temp(ask_id, true));
        }
        ui.add_space(6.0);
    }
    let all_id = egui::Id::new("backups_show_all");
    let show_all = ui.data(|d| d.get_temp::<bool>(all_id).unwrap_or(false));
    for b in list.iter().take(if show_all { usize::MAX } else { 6 }) {
        ui.horizontal(|ui| {
            let kind = match b.kind {
                crate::backup::Kind::Daily => tr("Daily"),
                crate::backup::Kind::Manual => tr("Saved by you"),
                crate::backup::Kind::BeforeRestore => tr("Before a restore"),
            };
            ui.label(RichText::new(crate::crash::utc(b.made)).font(med(13.0)).color(pal().text));
            ui.label(
                RichText::new(format!("{kind} · {} {} · {} {}", b.liked, tr("liked"), b.playlists, tr("playlists")))
                    .font(regular(12.5))
                    .color(pal().text_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if super::dialog_button(ui, "Restore", false, true).clicked() {
                    match crate::backup::read(&b.path) {
                        Ok(lib) => app.pending_restore = Some((crate::crash::utc(b.made), Box::new(lib))),
                        Err(e) => app.toast(&e, ctx),
                    }
                }
            });
        });
    }
    if list.len() > 6 {
        ui.add_space(4.0);
        let label = if show_all { tr("Show fewer").to_string() } else { format!("{} ({})", tr("Show all"), list.len()) };
        if ui.add(egui::Button::new(RichText::new(label).font(med(12.5)).color(pal().text_muted)).frame_when_inactive(false)).clicked() {
            ui.data_mut(|d| d.insert_temp(all_id, !show_all));
        }
    }
}

/// Theme picker: a preview card per theme, the color scheme, and theme-folder tools.
/// A single set of previews for first run and Settings. Show the scheme
/// that will actually be applied, preserving a light or dark preference.
pub(super) fn theme_gallery(app: &mut App, ui: &mut Ui, setup: bool) {
    let current = app.current_theme().map(|t| t.name.as_str()).unwrap_or_default();
    let light = crate::themes::is_light(pal());
    let supporter = crate::account::session().is_some_and(|s| s.supporter);
    let found = app.saved.settings.found_secret_theme;
    let themes = app.themes.iter().filter(|t| (!setup || t.builtin) && crate::themes::offered(t, supporter, found, current));
    let n = themes.clone().count().max(1);
    let available = ui.available_width();
    let gap = 12.0;
    let cols = (((available + gap) / 124.0).floor() as usize).clamp(1, 6).min(n);
    let cols = n.div_ceil(n.div_ceil(cols));
    let w = ((available - (cols - 1) as f32 * gap) / cols as f32).floor().min(200.0);
    let h = (w * 0.56).round();
    let mut pick = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(gap, gap);
        for t in themes {
            let selected = t.name == current;
            let scheme = if selected {
                t.scheme_index(&app.saved.settings.scheme)
            } else {
                t.schemes.iter().position(|s| crate::themes::is_light(&s.palette) == light).unwrap_or(0)
            };
            let sc = &t.schemes[scheme];
            let (rect, resp) = ui.allocate_exact_size(vec2(w, h + 28.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, selected, &t.name));
            focus_ring(ui, &resp);
            let preview = Rect::from_min_size(rect.min, vec2(w, h));
            swatch(ui, preview, &sc.palette, app.saved.settings.bottom_player);
            let edge = if selected { pal().accent_soft } else if resp.hot() { pal().text_muted } else { control_edge() };
            let border = Stroke::new(if selected { 2.0 } else { 1.0 }, edge);
            ui.painter().rect_stroke(preview, r_md(), border, egui::StrokeKind::Inside);
            let y = preview.bottom() + 8.0;
            if selected {
                paint_icon(ui.painter(), pos2(rect.right() - 9.0, y + 8.0), icon::CHECK_CIRCLE, filled_icon(16.0), edge);
            }
            let width = if selected { w - 22.0 } else { w };
            paint_line(ui, pos2(rect.left(), y), &t.name, semi(13.0), pal().text, width);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_ui(|ui| {
                let tag = match t.name.as_str() {
                    crate::themes::SUPPORTERS_THEME => tr("Early Support"),
                    crate::themes::SECRET_THEME => tr("Secret"),
                    _ if !t.builtin => tr("custom"),
                    _ => "",
                };
                let title = if tag.is_empty() { t.name.clone() } else { format!("{} · {tag}", t.name) };
                ui.label(RichText::new(title).font(semi(metrics::BODY)));
                if !t.description.is_empty() { ui.label(&t.description); }
                if !t.author.is_empty() { ui.label(format!("{} {}", tr("By"), t.author)); }
            }).clicked() && !selected {
                pick = Some((t.name.clone(), sc.name.clone()));
            }
        }
    });
    if let Some((theme, scheme)) = pick {
        app.saved.settings.theme = theme;
        app.saved.settings.scheme = scheme;
    }
}

fn themes_section(app: &mut App, ui: &mut Ui) {
    section(ui, tr("Themes"));
    theme_gallery(app, ui, false);
    ui.add_space(8.0);

    let s = &mut app.saved.settings;
    let Some(t) = app.themes.iter().find(|t| t.name.eq_ignore_ascii_case(&s.theme)).or_else(|| app.themes.first()) else { return };
    if t.schemes.len() > 1 {
        row(ui, tr("Color scheme"), "", |ui| {
            let cur = t.scheme_index(&s.scheme);
            egui::ComboBox::from_id_salt("scheme").selected_text(tr(&t.schemes[cur].name)).width(180.0).show_ui(ui, |ui| {
                for (i, sc) in t.schemes.iter().enumerate() {
                    if ui.selectable_label(i == cur, tr(&sc.name)).clicked() {
                        s.scheme = sc.name.clone();
                    }
                }
            });
        });
    }
    row(ui, tr("Player position"), "", |ui| {
        let label = if s.bottom_player { "Bottom" } else { "Left" };
        egui::ComboBox::from_id_salt("player_position").selected_text(tr(label)).width(180.0).show_ui(ui, |ui| {
            ui.selectable_value(&mut s.bottom_player, false, tr("Left"));
            ui.selectable_value(&mut s.bottom_player, true, tr("Bottom"));
        });
    });
    let dir = crate::themes::themes_dir();
    egui::CollapsingHeader::new(RichText::new(tr("Theme files")).font(med(metrics::BODY))).id_salt("theme_files").show(ui, |ui| {
        ui.label(RichText::new(format!("{} {}", tr("Add your own themes here. Pulse reloads a theme as soon as you save it:"), dir.display())).color(pal().text_muted));
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Open themes folder")).clicked() {
                let _ = std::fs::create_dir_all(&dir);
                crate::settings::open_folder(ui.ctx(), &dir);
            }
            if t.builtin && ui.button(tr("Make a copy")).on_hover_text(tr("Copies this theme into the themes folder so you can edit it.")).clicked() {
                match crate::themes::copy_builtin(&t.name) {
                    Ok(copy) => crate::settings::open_folder(ui.ctx(), &copy),
                    Err(e) => {
                        ui.ctx().copy_text(e);
                    }
                }
            }
        });
        if let Some(folder) = &t.folder {
            ui.label(RichText::new(folder.display().to_string()).font(regular(metrics::META)).color(pal().text_faint));
        }
    });
    if !t.warnings.is_empty() {
        egui::CollapsingHeader::new(RichText::new(format!("{} {} ({})", icon::WARNING, tr("Theme notes"), t.warnings.len())).color(pal().text_muted))
            .id_salt("theme_warnings")
            .show(ui, |ui| {
                for w in &t.warnings {
                    ui.label(RichText::new(format!("• {w}")).font(regular(12.0)).color(pal().text_muted));
                }
            });
    }
}

/// Miniature library, scaled to the same aspect ratio at every gallery width.
fn swatch(ui: &Ui, r: Rect, p: &Palette, bottom: bool) {
    let painter = ui.painter();
    let point = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let block = |x, y, w, h, color| {
        painter.rect_filled(Rect::from_min_max(point(x, y), point(x + w, y + h)), CornerRadius::same(2), color);
    };
    painter.rect_filled(r, r_md(), p.bg);
    let sidebar = Rect::from_min_max(r.min, point(0.25, if bottom { 0.82 } else { 1.0 }));
    let corners = CornerRadius { nw: r_md().nw, sw: if bottom { 0 } else { r_md().sw }, ..CornerRadius::ZERO };
    painter.rect_filled(sidebar, corners, if bottom { p.sidebar } else { p.player });
    painter.vline(sidebar.right(), sidebar.y_range(), Stroke::new(1.0, p.border));
    pulse_mark(painter, point(0.09, 0.13), r.height() * 0.12, p.accent_soft);
    if bottom {
        for i in 0..3 {
            block(0.06, 0.29 + i as f32 * 0.14, 0.13, 0.04, if i == 0 { p.text } else { p.text_muted });
        }
    } else {
        block(0.04, 0.26, 0.17, 0.30, p.surface_active);
        block(0.04, 0.61, 0.17, 0.025, p.accent_soft);
        painter.circle_filled(point(0.125, 0.75), r.height() * 0.05, p.text);
        block(0.04, 0.88, 0.13, 0.035, p.text_muted);
    }
    block(0.31, 0.1, 0.3, 0.06, p.text);
    for i in 0..3 {
        let y = 0.25 + i as f32 * if bottom { 0.18 } else { 0.24 };
        block(0.31, y, 0.07, 0.126, if i == 0 { p.accent } else { p.surface_active });
        block(0.42, y + 0.04, [0.26, 0.37, 0.22][i], 0.046, if i == 0 { p.accent_soft } else { p.text_muted });
        block(0.86, y + 0.04, 0.065, 0.04, p.text_faint);
    }
    if !bottom { return; }
    let player = Rect::from_min_max(point(0.0, 0.82), r.max);
    painter.rect_filled(player, CornerRadius { sw: r_md().sw, se: r_md().se, ..CornerRadius::ZERO }, p.player);
    painter.hline(player.x_range(), player.top(), Stroke::new(1.0, p.border));
    painter.circle_filled(player.center(), r.height() * 0.05, p.text);
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(if ui.min_rect().height() < 1.0 { 4.0 } else { metrics::GAP });
    ui.label(RichText::new(title).font(semi(metrics::HEADING)).color(pal().text));
    ui.add_space(4.0);
}

/// Keep a stable right edge for controls and allow explanations and long
/// translations to wrap. One divider separates adjacent settings.
fn row(ui: &mut Ui, title: &str, body: &str, control: impl FnOnce(&mut Ui)) {
    let width = ui.available_width();
    let text_w = (width - 252.0).max(width * 0.54);
    let r = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = metrics::GAP;
        if body.is_empty() {
            ui.allocate_ui_with_layout(vec2(text_w, metrics::ICON_TARGET), Layout::left_to_right(Align::Center), |ui| {
                ui.add(egui::Label::new(RichText::new(title).font(med(metrics::BODY)).color(pal().text)).wrap());
            });
        } else {
            ui.vertical(|ui| {
                ui.set_width(text_w);
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(RichText::new(title).font(med(metrics::BODY)).color(pal().text));
                ui.add(egui::Label::new(RichText::new(body).font(regular(metrics::BODY)).color(pal().text_muted)).wrap());
            });
        }
        ui.with_layout(Layout::right_to_left(Align::Center).with_main_wrap(true), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            control(ui);
        });
    }).response.rect;
    ui.painter().hline(r.x_range(), r.bottom() + 8.0, Stroke::new(1.0, pal().border));
    ui.add_space(12.0);
}

fn quality_combo(ui: &mut Ui, id: &str, q: &mut Quality) {
    egui::ComboBox::from_id_salt(id).selected_text(tr(q.label())).width(180.0).show_ui(ui, |ui| {
        for v in Quality::ALL {
            ui.selectable_value(q, v, tr(v.label()));
        }
    });
}

/// An on/off switch.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> egui::Response {
    crate::widgets::toggle_switch(ui, on, label)
}

/// The equalizer: preset picker and a curve with one draggable point per band.
fn equalizer_editor(ui: &mut Ui, s: &mut crate::settings::Settings) {
    let frame = egui::Frame::new().fill(pal().surface).corner_radius(r_lg()).inner_margin(18.0);
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(tr("Presets")).font(med(13.0)).color(pal().text_muted));
            ui.add_space(8.0);
            egui::ComboBox::from_id_salt("eq_preset").selected_text(tr(&s.eq_preset).to_string()).width(170.0).show_ui(ui, |ui| {
                for (name, gains) in EQ_PRESETS {
                    if ui.selectable_label(s.eq_preset == name, tr(name)).clicked() {
                        s.eq_preset = name.to_string();
                        s.eq_gains = gains;
                    }
                }
                for (name, gains) in s.eq_custom.clone() {
                    if ui.selectable_label(s.eq_preset == name, &name).clicked() {
                        s.eq_preset = name;
                        s.eq_gains = gains;
                    }
                }
            });
            ui.add_space(8.0);
            if s.eq_preset == "Manual" && ui.button(tr("Save preset")).clicked() {
                let name = format!("{} {}", tr("My preset"), s.eq_custom.len() + 1);
                s.eq_custom.push((name.clone(), s.eq_gains));
                s.eq_preset = name;
            }
            let custom = s.eq_custom.iter().position(|(n, _)| *n == s.eq_preset);
            if let Some(i) = custom
                && ui.button(tr("Delete preset")).clicked()
            {
                s.eq_custom.remove(i);
                s.eq_preset = "Manual".into();
            }
        });
        ui.add_space(10.0);
        if eq_curve(ui, &mut s.eq_gains) {
            s.eq_preset = "Manual".into();
        }
        ui.add_space(8.0);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(tr("Reset")).clicked() {
                s.eq_gains = [0.0; 6];
                s.eq_preset = "Flat".into();
            }
        });
    });
}

fn band_label(hz: f32) -> String {
    if hz >= 1000.0 {
        let k = hz / 1000.0;
        if k.fract() == 0.0 { format!("{k:.0}KHz") } else { format!("{k:.1}KHz") }
    } else {
        format!("{hz:.0}Hz")
    }
}

/// Draws the curve and lets each point be dragged up and down. Returns true if changed.
fn eq_curve(ui: &mut Ui, gains: &mut [f32; 6]) -> bool {
    let w = ui.available_width();
    let (outer, _) = ui.allocate_exact_size(vec2(w, 200.0), Sense::hover());
    let plot = Rect::from_min_max(outer.min + vec2(52.0, 8.0), outer.max - vec2(20.0, 30.0));
    let p = ui.painter().clone();
    let n = gains.len();
    let x_of = |i: usize| egui::lerp(plot.left()..=plot.right(), i as f32 / (n - 1) as f32);
    let y_of = |db: f32| egui::remap(db, EQ_MAX_DB..=-EQ_MAX_DB, plot.top()..=plot.bottom());

    // Grid: one line per band, a centre line at 0 dB, and the dB labels.
    for (i, hz) in EQ_BANDS.iter().enumerate() {
        p.vline(x_of(i), plot.y_range(), Stroke::new(1.0, pal().border));
        paint_icon(&p, pos2(x_of(i), plot.bottom() + 16.0), band_label(*hz), med(11.5), pal().text_muted);
    }
    p.hline(plot.x_range(), y_of(0.0), Stroke::new(1.0, pal().border));
    p.text(pos2(outer.left(), plot.top()), Align2::LEFT_CENTER, "+12dB", med(11.5), pal().text_muted);
    p.text(pos2(outer.left(), plot.bottom()), Align2::LEFT_CENTER, "-12dB", med(11.5), pal().text_muted);

    // Smooth curve through the points (Catmull-Rom), filled down to the bottom.
    let pts: Vec<egui::Pos2> = (0..n).map(|i| pos2(x_of(i), y_of(gains[i]))).collect();
    let mut curve = vec![];
    for i in 0..n - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(n - 1)];
        for k in 0..16 {
            let t = k as f32 / 16.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let f = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (c - a) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (3.0 * b - a - 3.0 * c + d) * t3);
            let y = f(p0.y, p1.y, p2.y, p3.y).clamp(plot.top(), plot.bottom());
            curve.push(pos2(f(p0.x, p1.x, p2.x, p3.x), y));
        }
    }
    curve.push(pts[n - 1]);
    let mut mesh = egui::Mesh::default();
    let top = pal().accent.gamma_multiply(0.75);
    let bottom = pal().accent.gamma_multiply(0.05);
    for (k, c) in curve.iter().enumerate() {
        mesh.colored_vertex(*c, top);
        mesh.colored_vertex(pos2(c.x, plot.bottom()), bottom);
        if k > 0 {
            let b = (k as u32) * 2;
            mesh.add_triangle(b - 2, b - 1, b);
            mesh.add_triangle(b - 1, b + 1, b);
        }
    }
    p.add(mesh);
    p.add(egui::Shape::line(curve, Stroke::new(2.5, pal().accent)));

    // Draggable points.
    let mut changed = false;
    for (i, g) in gains.iter_mut().enumerate() {
        let c = pos2(x_of(i), y_of(*g));
        let hit = Rect::from_center_size(c, Vec2::splat(22.0));
        let resp = ui.interact(hit, ui.id().with(("eq_band", i)), Sense::drag());
        let label = format!("{} {}", band_label(EQ_BANDS[i]), tr("band"));
        resp.widget_info(|| egui::WidgetInfo::slider(true, *g as f64, &label));
        if resp.dragged()
            && let Some(pos) = ui.input(|inp| inp.pointer.interact_pos())
        {
            *g = egui::remap_clamp(pos.y, plot.top()..=plot.bottom(), EQ_MAX_DB..=-EQ_MAX_DB);
            *g = (*g * 2.0).round() / 2.0; // half-dB steps
            changed = true;
        }
        if resp.has_focus() {
            let step = ui.input(|inp| (inp.key_pressed(egui::Key::ArrowUp) as i32 - inp.key_pressed(egui::Key::ArrowDown) as i32) as f32);
            if step != 0.0 {
                *g = (*g + step).clamp(-EQ_MAX_DB, EQ_MAX_DB);
                changed = true;
            }
        }
        focus_ring(ui, &resp);
        let r = if resp.hot() || resp.dragged() { 7.0 } else { 5.5 };
        p.circle(pos2(x_of(i), y_of(*g)), r, Color32::WHITE, Stroke::new(1.5, pal().accent));
        if resp.hovered() || resp.dragged() {
            resp.on_hover_text(format!("{:+.1} dB", *g));
        }
    }
    changed
}

/// Under the Discord switch: whether Pulse reached Discord, and what to do if not.
fn discord_link(ui: &mut Ui) {
    use crate::discord::Link;
    let (good, text) = match crate::discord::link() {
        Link::Off | Link::Looking => (true, tr("Looking for the Discord app…").to_string()),
        Link::Connected(true) => (true, tr("Connected to Discord. Your status shows the song that's playing.").to_string()),
        Link::Connected(false) => (true, tr("Connected to Discord. Your status shows up when a song plays.").to_string()),
        Link::NotRunning => (
            false,
            tr("Discord isn't open. Open the Discord desktop app; Pulse finds it within 20 seconds. Using Legcord or Vesktop? Turn on Rich Presence (arRPC) in its settings. The Discord website can't show it.").to_string(),
        ),
        Link::Blocked => (
            false,
            tr("Windows wouldn't let Pulse reach Discord. This happens when one of them runs as administrator and the other doesn't: open both normally.").to_string(),
        ),
        Link::Refused(why) => (false, format!("{} {why}", tr("Discord didn't accept the status:"))),
    };
    let color = if good { pal().text_muted } else { Color32::from_rgb(255, 170, 120) };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(4.0);
        ui.label(RichText::new(text).font(regular(12.5)).color(color));
    });
    ui.label(
        RichText::new(tr("Connected but nothing shows? In Discord, open User Settings → Activity Privacy and turn on “Share my activity”."))
            .font(regular(12.0))
            .color(pal().text_faint),
    );
    ui.add_space(8.0);
    // The connection changes on another thread: look again in a moment.
    ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
}

#[cfg(test)]
mod transition_tests {
    use super::Transition;
    use crate::settings::Settings;

    #[test]
    fn legacy_options_keep_the_effective_transition_and_duration() {
        let mut s = Settings { gapless: true, crossfade_secs: 8.0, automix: true, ..Settings::default() };
        let before = s.clone();
        assert_eq!(Transition::current(&s), Transition::Automix);
        assert_eq!(s, before);
        Transition::Crossfade.apply(&mut s);
        assert_eq!(Transition::current(&s), Transition::Crossfade);
        assert_eq!(s.crossfade_secs, 8.0);
        assert!(!s.automix && !s.gapless);
        Transition::Gapless.apply(&mut s);
        assert_eq!(Transition::current(&s), Transition::Gapless);
        assert_eq!(s.crossfade_secs, 0.0);
        Transition::Off.apply(&mut s);
        assert_eq!(Transition::current(&s), Transition::Off);
        assert!(!s.gapless && !s.automix);
    }

    #[test]
    fn returning_users_get_the_side_player_without_losing_their_other_settings() {
        let s: Settings = serde_json::from_str(r#"{"theme":"Lunar","mono":true}"#).unwrap();
        assert!(!s.bottom_player && !s.compact_cover);
        assert!(s.mono);
        assert_eq!(s.theme, "Lunar");
        for mode in Transition::ALL {
            let mut s = s.clone();
            mode.apply(&mut s);
            assert_eq!(Transition::current(&s), mode);
        }
    }
}
