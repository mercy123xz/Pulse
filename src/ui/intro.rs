//! A brief, skippable five-bar mark after first-time setup. Returning
//! listeners and people using motion or performance controls skip it.

use crate::app::App;
use crate::audio::INTRO_HITS;
use crate::theme::*;
use egui::{CornerRadius, Id, Rect, Sense, pos2, vec2};
use crate::widgets::MARK_HEIGHTS;

/// When the beat starts (seconds into the intro): a moment to see the bars first.
const LEAD: f64 = 0.35;
/// The sweep: the middle bar grows to the window's height, then its width, then slides away.
const GROW: f64 = 0.25;
const WIDEN: f64 = 0.35;
const SLIDE: f64 = 0.5;

#[derive(Default)]
pub struct Intro {
    clock: Clock,
    played: bool,
}

/// Time since the intro first showed, moving at most `MAX_STEP` per frame.
#[derive(Default)]
pub struct Clock {
    t: f64,
    last: Option<f64>,
}

const MAX_STEP: f64 = 1.0 / 20.0;

impl Clock {
    fn tick(&mut self, now: f64) -> f64 {
        if let Some(last) = self.last {
            self.t += (now - last).clamp(0.0, MAX_STEP);
        }
        self.last = Some(now);
        self.t
    }
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(intro) = &mut app.intro else { return };
    let t = intro.clock.tick(ctx.input(|i| i.time));
    let skip = ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
    let end = LEAD + INTRO_HITS[4].0 as f64 + 0.1 + GROW + WIDEN + SLIDE;
    if t >= end || (skip && t > 0.1) || reduce_motion() {
        app.intro = None;
        app.saved.intro_seen = true;
        app.save_now = true;
        ctx.request_repaint();
        return;
    }
    if !intro.played && t >= LEAD {
        intro.played = true;
        if app.saved.volume > 0.0 {
            app.audio.play_intro(app.saved.volume * 0.8);
        }
    }
    first(ctx, t);
    ctx.request_repaint_after(std::time::Duration::from_millis(16));
}

fn ease(x: f64) -> f32 {
    let x = x.clamp(0.0, 1.0) as f32;
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

fn first(ctx: &egui::Context, t: f64) {
    let screen = ctx.content_rect();
    let beat = t - LEAD;
    let last = INTRO_HITS[4].0 as f64;
    let sweep = beat - last - 0.1; // seconds into the sweep (negative before it)
    let accent = pal().accent;
    egui::Area::new(Id::new("pulse_intro")).order(egui::Order::Tooltip).fixed_pos(screen.min).interactable(true).show(ctx, |ui| {
        ui.allocate_rect(screen, Sense::click());
        let p = ui.painter();
        if sweep < GROW + WIDEN {
            p.rect_filled(screen, CornerRadius::ZERO, pal().bg);
        }
        // The bars.
        let unit = (screen.height() * 0.16).clamp(70.0, 140.0);
        let w = unit * 0.135;
        let gap = unit * 0.085;
        let total = w * 5.0 + gap * 4.0;
        let left = screen.center().x - total / 2.0;
        let mut middle = Rect::NOTHING;
        if sweep < GROW + WIDEN {
            for (i, h) in MARK_HEIGHTS.iter().enumerate() {
                let hit = INTRO_HITS[i].0 as f64;
                let since = beat - hit;
                let bounce = if (0.0..0.34).contains(&since) { (since / 0.34 * std::f64::consts::PI).sin() as f32 } else { 0.0 };
                let height = unit * h * (1.0 + 0.3 * bounce);
                let x = left + i as f32 * (w + gap);
                let cy = screen.center().y - unit * 0.12 * bounce;
                let r = Rect::from_center_size(pos2(x + w / 2.0, cy), vec2(w, height));
                let lit = beat >= last;
                let color = if lit { pal().accent_soft } else { pal().text };
                if i == 2 {
                    middle = r;
                }
                if !(i == 2 && sweep > 0.0) {
                    p.rect_filled(r, CornerRadius::same((w / 2.0) as u8), color);
                }
            }
        }
        // Expand the middle bar to reveal the library.
        if sweep > 0.0 {
            let start = if middle == Rect::NOTHING { Rect::from_center_size(screen.center(), vec2(w, unit)) } else { middle };
            let wall = if sweep < GROW {
                let k = ease(sweep / GROW);
                Rect::from_min_max(pos2(start.min.x, lerp(start.min.y, screen.min.y, k)), pos2(start.max.x, lerp(start.max.y, screen.max.y, k)))
            } else if sweep < GROW + WIDEN {
                let k = ease((sweep - GROW) / WIDEN);
                Rect::from_min_max(pos2(lerp(start.min.x, screen.min.x, k), screen.min.y), pos2(lerp(start.max.x, screen.max.x, k), screen.max.y))
            } else {
                let k = ease((sweep - GROW - WIDEN) / SLIDE);
                screen.translate(vec2(screen.width() * k, 0.0))
            };
            let radius = if sweep < GROW { (w / 2.0) as u8 } else { 0 };
            p.rect_filled(wall, CornerRadius::same(radius), accent);
        }
    });
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

#[cfg(test)]
mod tests {
    use super::Clock;

    #[test]
    fn a_slow_start_doesnt_use_up_the_intro() {
        let mut c = Clock::default();
        assert_eq!(c.tick(10.0), 0.0);
        // The window took 3 seconds to draw its next frame: the intro moves on a little only.
        assert!(c.tick(13.0) <= 0.05 + 1e-9);
        // Ordinary 60 fps frames count in full.
        let t = c.tick(13.0 + 1.0 / 60.0);
        assert!((t - (0.05 + 1.0 / 60.0)).abs() < 1e-9);
    }
}
