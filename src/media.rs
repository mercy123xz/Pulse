//! Windows media controls: the touchpad gesture and keyboard keys for Play/Pause, Next and
//! Previous, and the "now playing" card in Windows' volume flyout. Windows sends those keys
//! to the app that registers here (an app never sees them as ordinary keys).

use crate::app::App;

#[derive(Default)]
pub struct Media {
    #[cfg(windows)]
    inner: Option<Inner>,
    /// Starting is tried once: it needs the window, so not before the first frame.
    #[cfg(windows)]
    tried: bool,
}

#[cfg(windows)]
struct Inner {
    controls: souvlaki::MediaControls,
    events: std::sync::mpsc::Receiver<souvlaki::MediaControlEvent>,
    /// The song and play state last shown to Windows.
    shown: (Option<String>, bool),
}

#[cfg(windows)]
fn start(frame: &eframe::Frame, ctx: &egui::Context) -> Option<Inner> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let RawWindowHandle::Win32(h) = frame.window_handle().ok()?.as_raw() else { return None };
    let config = souvlaki::PlatformConfig { dbus_name: "pulse", display_name: "Pulse", hwnd: Some(h.hwnd.get() as *mut _) };
    let mut controls = souvlaki::MediaControls::new(config).inspect_err(|e| crate::audio::trace(&format!("media controls: start failed: {e:?}"))).ok()?;
    let (tx, events) = std::sync::mpsc::channel();
    let ctx = ctx.clone();
    // Windows calls this from its own thread: hand the event over and wake the window.
    controls
        .attach(move |e| {
            tx.send(e).ok();
            ctx.request_repaint();
        })
        .inspect_err(|e| crate::audio::trace(&format!("media controls: attach failed: {e:?}")))
        .ok()?;
    crate::audio::trace("media controls: ready");
    Some(Inner { controls, events, shown: (None, false) })
}

/// Called every frame: acts on what Windows sent, and tells it what's playing.
#[cfg(windows)]
pub fn sync(app: &mut App, frame: &eframe::Frame, ctx: &egui::Context) {
    use souvlaki::{MediaControlEvent as E, MediaMetadata, MediaPlayback, MediaPosition};
    if app.media.inner.is_none() && !app.media.tried {
        app.media.tried = true;
        app.media.inner = start(frame, ctx);
    }
    let Some(inner) = &app.media.inner else { return };
    let events: Vec<E> = inner.events.try_iter().collect();
    for e in events {
        crate::audio::trace(&format!("media key: {e:?}"));
        let playing = app.is_playing();
        match e {
            E::Toggle => app.toggle_play(ctx),
            E::Play if !playing => app.toggle_play(ctx),
            E::Pause | E::Stop if playing => app.toggle_play(ctx),
            E::Next => app.next(ctx),
            E::Previous => app.previous(ctx),
            _ => {}
        }
    }
    let playing = app.is_playing();
    let id = app.current.as_ref().map(|t| t.id.clone());
    let progress = Some(MediaPosition(app.audio.position()));
    let Some(inner) = app.media.inner.as_mut() else { return };
    // shortcut: the position is sent when the song or play/pause changes, not while it plays; add a timer if Windows' progress bar needs to follow seeking.
    if inner.shown == (id.clone(), playing) {
        return;
    }
    if inner.shown.0 != id
        && let Some(t) = &app.current
    {
        let (artist, length) = (t.all_artists(), crate::fixes::shown_length(t));
        inner
            .controls
            .set_metadata(MediaMetadata {
                title: Some(&t.title),
                artist: Some(&artist),
                album: t.album.as_ref().map(|a| a.title.as_str()),
                cover_url: t.cover_big.as_deref(),
                duration: (length > 0).then(|| std::time::Duration::from_secs(length.into())),
            })
            .ok();
    }
    let state = match (&id, playing) {
        (None, _) => MediaPlayback::Stopped,
        (Some(_), true) => MediaPlayback::Playing { progress },
        (Some(_), false) => MediaPlayback::Paused { progress },
    };
    inner.controls.set_playback(state).ok();
    inner.shown = (id, playing);
}

#[cfg(not(windows))]
pub fn sync(_app: &mut App, _frame: &eframe::Frame, _ctx: &egui::Context) {}
