//! The first-run flow shares the app's colors and controls. Each page is
//! self-contained, including when setup is opened again from Settings.

use super::pick_artists::{self, Picker};
use crate::app::App;
use crate::i18n::tr;
use crate::theme::*;
use egui::{Align, Id, Key, Layout, RichText, Sense, Ui, vec2};
use std::sync::mpsc::{Receiver, channel};

#[derive(PartialEq, Clone, Copy)]
enum Step {
    Welcome,
    Account,
    Artists,
    Settings,
    Theme,
    Done,
}

pub struct Setup {
    step: Step,
    ask_account: bool,
    // Account
    log_in: bool,
    email: String,
    username: String,
    password: String,
    password2: String,
    birthday: String,
    busy: bool,
    error: Option<String>,
    rx: Option<Receiver<Result<crate::account::Session, String>>>,
    // Artists
    picker: Option<Picker>,
}

impl Setup {
    pub fn new() -> Self {
        Setup {
            step: Step::Welcome,
            ask_account: crate::account::available() && crate::account::session().is_none(),
            log_in: false,
            email: String::new(),
            username: String::new(),
            password: String::new(),
            password2: String::new(),
            birthday: String::new(),
            busy: false,
            error: None,
            rx: None,
            picker: None,
        }
    }
}

impl Default for Setup {
    fn default() -> Self {
        Self::new()
    }
}

fn go(s: &mut Setup, step: Step) {
    s.step = step;
    s.error = None;
}

/// No continuous animation or hidden library controls while setting up.
pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(mut s) = app.setup.take() else { return };
    let screen = ctx.content_rect();
    let wide = matches!(s.step, Step::Artists | Step::Theme);
    let width = (screen.width() - 96.0).min(if wide { 720.0 } else { 464.0 });
    let max_h = screen.height() - 88.0;
    egui::Area::new(Id::new(("first_setup", s.step as u8)))
        .default_size(vec2(width + 50.0, screen.height() - 32.0))
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
        .movable(false)
        .show(ctx, |ui| {
            super::dialog_frame().show(ui, |ui| {
                ui.set_width(width);
                ui.set_max_height(max_h);
                ui.spacing_mut().item_spacing.y = 0.0;
                egui::ScrollArea::vertical().id_salt(("setup", s.step as u8)).max_height(max_h).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if s.step != Step::Welcome {
                        let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                        crate::widgets::pulse_mark(ui.painter(), row.left_center() + vec2(12.0, 0.0), 22.0, pal().accent_soft);
                        ui.painter().text(row.left_center() + vec2(32.0, 0.0), egui::Align2::LEFT_CENTER, "Pulse", semi(16.0), pal().text);
                        let offset = usize::from(s.ask_account);
                        let total = 3 + offset;
                        let step = match s.step {
                            Step::Account => 1,
                            Step::Artists => 1 + offset,
                            Step::Settings => 2 + offset,
                            _ => total,
                        };
                        ui.painter().text(row.right_center(), egui::Align2::RIGHT_CENTER, format!("{step} / {total}"), med(metrics::META), pal().text_muted);
                        ui.add_space(metrics::SECTION);
                    }
                    match s.step {
                        Step::Welcome => welcome_step(ui, &mut s),
                        Step::Account => account_step(ui, &mut s),
                        Step::Artists => artists_step(app, ui, &mut s, max_h),
                        Step::Settings => settings_step(app, ui, &mut s),
                        Step::Theme => theme_step(app, ui, &mut s),
                        Step::Done => {}
                    }
                });
            });
        });
    receive_account(app, &mut s, ctx);
    if s.step == Step::Done {
        let show_intro = !app.saved.intro_seen && !reduce_motion() && app.saved.settings.perf_mode == crate::perf::Mode::Normal;
        app.saved.setup_done = true;
        app.saved.intro_seen = true;
        app.save_now = true;
        if show_intro { app.intro = Some(crate::ui::intro::Intro::default()); }
        ctx.request_repaint();
    } else {
        app.setup = Some(s);
    }
}

fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(tr(text)).font(heavy(metrics::TITLE)).color(pal().text));
}

fn subtitle(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(tr(text)).font(regular(metrics::BODY)).color(pal().text_muted)).wrap());
}

/// The step's buttons, bottom right: [secondary] [primary]. Returns (primary, secondary) clicked.
fn footer(ui: &mut Ui, primary: &str, ready: bool, secondary: Option<&str>) -> (bool, bool) {
    ui.add_space(metrics::SECTION);
    let mut out = (false, false);
    // Only as tall as the buttons (a right-to-left layout would otherwise take all the height left).
    let w = ui.available_width();
    ui.allocate_ui_with_layout(vec2(w, metrics::CONTROL), Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        out.0 = super::dialog_button(ui, tr(primary), true, ready).clicked();
        if let Some(sec) = secondary {
            out.1 = super::dialog_button(ui, tr(sec), false, true).clicked();
        }
    });
    out
}

fn welcome_step(ui: &mut Ui, s: &mut Setup) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::hover());
    crate::widgets::pulse_mark(ui.painter(), r.center(), 60.0, pal().accent_soft);
    ui.add_space(metrics::GAP);
    ui.vertical_centered(|ui| {
        title(ui, "Welcome to Pulse");
        ui.add_space(8.0);
        subtitle(ui, "Choose some artists and set up your player.");
        ui.add_space(metrics::SECTION);
        let start = super::dialog_button(ui, tr("Get started"), true, true);
        if start.clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
            go(s, if s.ask_account { Step::Account } else { Step::Artists });
        }
        ui.add_space(8.0);
    });
}

fn field(ui: &mut Ui, label: &str, value: &mut String, password: bool, id: &str) -> egui::Response {
    super::online::field(ui, label, value, password, id, "")
}

fn account_step(ui: &mut Ui, s: &mut Setup) {
    title(ui, if s.log_in { "Log in" } else { "Make an account" });
    ui.add_space(6.0);
    subtitle(
        ui,
        if s.log_in {
            "Welcome back. Your playlists and profile come with you."
        } else {
            "Optional: it gives you a profile, public playlists and your name in the app."
        },
    );
    ui.add_space(20.0);
    let mut enter = false;
    if s.log_in {
        enter |= field(ui, "Username", &mut s.username, false, "setup_user").lost_focus();
        enter |= field(ui, "Password", &mut s.password, true, "setup_pass").lost_focus();
    } else {
        ui.columns(2, |cols| {
            enter |= field(&mut cols[0], "Username", &mut s.username, false, "setup_user").lost_focus();
            enter |= field(&mut cols[1], &format!("{} ({})", tr("Birthday"), super::online::birthday_hint()), &mut s.birthday, false, "setup_birthday").lost_focus();
        });
        enter |= field(ui, "Email", &mut s.email, false, "setup_email").lost_focus();
        ui.columns(2, |cols| {
            enter |= field(&mut cols[0], "Password", &mut s.password, true, "setup_pass").lost_focus();
            enter |= field(&mut cols[1], "Password again", &mut s.password2, true, "setup_pass2").lost_focus();
        });
    }
    enter &= ui.input(|i| i.key_pressed(Key::Enter));
    if let Some(e) = &s.error {
        ui.label(RichText::new(tr(e)).font(med(13.0)).color(danger_color()));
    }
    if s.busy {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(RichText::new(tr(if s.log_in { "Logging in…" } else { "Making your account…" })).color(pal().text_muted));
        });
    }
    ui.add_space(4.0);
    let switch_label = if s.log_in { "New here? Make an account" } else { "Already have an account? Log in" };
    if ui
        .add(egui::Label::new(RichText::new(tr(switch_label)).font(med(13.0)).color(pal().accent_soft).underline()).sense(Sense::click()))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        s.log_in = !s.log_in;
        s.error = None;
    }
    let primary = if s.log_in { "Log in" } else { "Create account" };
    let (submit, skip) = footer(ui, primary, !s.busy, Some("Skip"));
    if skip {
        go(s, Step::Artists);
        return;
    }
    if (submit || enter) && !s.busy {
        let (user, pass) = (s.username.trim().to_string(), s.password.clone());
        if !crate::account::valid_username(&user) {
            s.error = Some("Usernames are 3–20 letters, numbers or _.".into());
            return;
        }
        let mut birthdate = String::new();
        if !s.log_in {
            match crate::account::check_birthday(&s.birthday, super::online::month_first()) {
                Ok(b) => birthdate = b,
                Err(e) => {
                    s.error = Some(e.into());
                    return;
                }
            }
            if !s.email.contains('@') {
                s.error = Some("Enter your email address.".into());
                return;
            }
            if s.password != s.password2 {
                s.error = Some("The passwords don't match.".into());
                return;
            }
        }
        s.busy = true;
        s.error = None;
        let (tx, rx) = channel();
        s.rx = Some(rx);
        let (log_in, email, ctx) = (s.log_in, s.email.trim().to_string(), ui.ctx().clone());
        std::thread::spawn(move || {
            let r = if log_in { crate::account::sign_in(&user, &pass) } else { crate::account::sign_up(&user, &email, &pass, &birthdate) };
            let _ = tx.send(r);
            ctx.request_repaint();
        });
    }
}

fn receive_account(app: &mut App, s: &mut Setup, ctx: &egui::Context) {
    let Some(rx) = &s.rx else { return };
    let Ok(r) = rx.try_recv() else { return };
    s.rx = None;
    s.busy = false;
    match r {
        Ok(session) => {
            s.password.clear();
            s.password2.clear();
            app.account_done(crate::app::AccountDone::SignedIn(session), ctx);
            go(s, Step::Artists);
        }
        Err(e) => s.error = Some(e),
    }
}

fn artists_step(app: &mut App, ui: &mut Ui, s: &mut Setup, max_h: f32) {
    title(ui, "Pick 3 artists you like");
    ui.add_space(6.0);
    subtitle(ui, "Your home page starts from them until what you play takes over.");
    ui.add_space(18.0);
    let ctx = ui.ctx().clone();
    let p = s.picker.get_or_insert_with(|| Picker::start(&ctx));
    p.tick(&ctx);
    let now = ctx.input(|i| i.time);
    let grid_h = (max_h - 420.0).clamp(180.0, 420.0);
    pick_artists::body(p, ui, now, grid_h);
    let n = p.picked.len();
    let ready = n >= pick_artists::ENOUGH;
    let label = if ready { tr("Continue").to_string() } else { format!("{} {}", tr("Pick"), pick_artists::ENOUGH - n) };
    let (go_on, skip) = footer(ui, &label, ready, Some("Skip"));
    if go_on {
        for a in p.picked.iter().rev() {
            if !app.follows(&a.id) {
                app.saved.followed_artists.insert(0, a.clone());
            }
        }
        app.cache.remove("home");
    }
    if go_on || skip {
        s.picker = None;
        go(s, Step::Settings);
    }
}

/// One setting: title and a line under it on the left, the switch on the right.
fn setting(ui: &mut Ui, on: &mut bool, name: &str, body: &str, indent: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_space(indent);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width() - 70.0);
            ui.label(RichText::new(tr(name)).font(semi(if indent > 0.0 { 14.0 } else { 16.0 })).color(pal().text));
            ui.add(egui::Label::new(RichText::new(tr(body)).font(regular(12.5)).color(pal().text_muted)).wrap());
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = super::settings_page::switch(ui, on, tr(name)).changed();
        });
    });
    ui.add_space(16.0);
    changed
}

fn settings_step(app: &mut App, ui: &mut Ui, s: &mut Setup) {
    use crate::perf::Mode;
    title(ui, "Now choose your settings");
    ui.add_space(6.0);
    subtitle(ui, "You can change any of these later in Settings.");
    ui.add_space(24.0);
    let before = app.saved.settings.clone();
    let mut gaming = before.perf_mode != Mode::Normal;
    let mut ultra = before.perf_mode == Mode::UltraLow;
    let mut discord = before.discord_status;
    let mut explicit = before.explicit;
    let mut changed = false;
    changed |= setting(ui, &mut gaming, "Gaming Mode", "Pauses Pulse's extras while you play. Your music stays the same.", 0.0);
    if gaming {
        changed |= setting(ui, &mut ultra, "Ultra-Gaming Mode", "The least Pulse can use: fewer pictures and redraws on top of Gaming Mode.", 22.0);
    }
    changed |= setting(ui, &mut discord, "Discord status", "Shows the song you're playing on your Discord profile.", 0.0);
    changed |= setting(ui, &mut explicit, "Explicit songs", "Plays the uncensored version of a song when there is one.", 0.0);
    if changed {
        let st = &mut app.saved.settings;
        st.perf_mode = match (gaming, ultra) {
            (false, _) => Mode::Normal,
            (true, false) => Mode::Gaming,
            (true, true) => Mode::UltraLow,
        };
        st.discord_status = discord;
        st.explicit = explicit;
        app.apply_settings(&before, ui.ctx());
        app.toast = None; // the switch itself shows the change
    }
    let (go_on, _) = footer(ui, "Continue", true, None);
    if go_on {
        go(s, Step::Theme);
    }
}

fn theme_step(app: &mut App, ui: &mut Ui, s: &mut Setup) {
    title(ui, "Lastly, pick your theme");
    ui.add_space(6.0);
    subtitle(ui, "It changes as you click, so try a few.");
    ui.add_space(20.0);
    let before = app.saved.settings.clone();
    super::settings_page::theme_gallery(app, ui, true);
    if before.theme != app.saved.settings.theme {
        app.apply_settings(&before, ui.ctx());
        app.toast = None;
    }
    let (go_on, _) = footer(ui, "Finish", true, None);
    if go_on {
        go(s, Step::Done);
    }
}
