//! Turns one pad's finger into relative motion, taps and momentum: motion
//! follows the finger, a light short touch that barely moves is a tap, and
//! a flick keeps gliding.

use crate::layout::TouchpadSettings;

/// A finger on a pad, 0..1 across and down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    pub x: f64,
    pub y: f64,
}

impl Touch {
    pub fn new(x: f64, y: f64) -> Touch {
        Touch { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    pub dx: f64,
    pub dy: f64,
    /// Pad widths per second, for pointer acceleration.
    pub speed: f64,
    /// True for a short pulse after a tap.
    pub tap: bool,
}

#[derive(Clone, Debug)]
pub struct PadTracker {
    pub settings: TouchpadSettings,
    pub friction: f64,
    touching: bool,
    last: Touch,
    start: Touch,
    down_at: f64,
    max_dist: f64,
    clicked: bool,
    prev_delta: (f64, f64),
    velocity: (f64, f64),
    momentum: (f64, f64),
    tap_until: f64,
}

impl PadTracker {
    pub fn new(settings: TouchpadSettings, friction: f64) -> PadTracker {
        PadTracker {
            settings,
            friction,
            touching: false,
            last: Touch::new(0.0, 0.0),
            start: Touch::new(0.0, 0.0),
            down_at: 0.0,
            max_dist: 0.0,
            clicked: false,
            prev_delta: (0.0, 0.0),
            velocity: (0.0, 0.0),
            momentum: (0.0, 0.0),
            tap_until: -1.0,
        }
    }

    pub fn reset(&mut self) {
        self.touching = false;
        self.momentum = (0.0, 0.0);
        self.velocity = (0.0, 0.0);
        self.tap_until = -1.0;
    }

    pub fn update(&mut self, touch: Option<Touch>, click: bool, now: f64, dt: f64) -> Step {
        let mut s = Step::default();
        if let Some(t) = touch {
            if !self.touching {
                self.touching = true;
                self.last = t;
                self.start = t;
                self.down_at = now;
                self.max_dist = 0.0;
                self.clicked = click;
                self.prev_delta = (0.0, 0.0);
                self.velocity = (0.0, 0.0);
                self.momentum = (0.0, 0.0);
            } else {
                let mut d = (t.x - self.last.x, t.y - self.last.y);
                self.last = t;
                self.max_dist = self.max_dist.max((t.x - self.start.x).hypot(t.y - self.start.y));
                if click {
                    self.clicked = true;
                }
                if self.settings.jitter_reduction {
                    // Average with the last step and drop sensor noise.
                    let avg = ((d.0 + self.prev_delta.0) / 2.0, (d.1 + self.prev_delta.1) / 2.0);
                    self.prev_delta = d;
                    d = if avg.0.hypot(avg.1) < 0.0006 { (0.0, 0.0) } else { avg };
                }
                if dt > 0.0 {
                    self.velocity = (self.velocity.0 * 0.6 + d.0 / dt * 0.4, self.velocity.1 * 0.6 + d.1 / dt * 0.4);
                    s.speed = d.0.hypot(d.1) / dt;
                }
                s.dx = d.0;
                s.dy = d.1;
            }
        } else if self.touching {
            self.touching = false;
            let quick = (now - self.down_at) * 1000.0 <= self.settings.tap_time_window_ms;
            if self.settings.enable_taps && quick && self.max_dist <= self.settings.tap_max_motion && !self.clicked {
                self.tap_until = now + 0.03;
            } else if self.settings.momentum && self.velocity.0.hypot(self.velocity.1) > 0.5 {
                self.momentum = self.velocity;
            }
        } else if self.momentum != (0.0, 0.0) {
            let decay = (-self.friction * dt).exp();
            self.momentum = (self.momentum.0 * decay, self.momentum.1 * decay);
            if self.momentum.0.hypot(self.momentum.1) < 0.08 {
                self.momentum = (0.0, 0.0);
            }
            s.dx = self.momentum.0 * dt;
            s.dy = self.momentum.1 * dt;
            s.speed = self.momentum.0.hypot(self.momentum.1);
        }
        s.tap = now < self.tap_until;
        s
    }
}
