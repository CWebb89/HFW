//! Feed limits on the grid the printer reads.

use hfw_config::PrinterConfig;

/// Solve the rise using the duration at the reduced speed.
pub(super) fn rising_speed(speed: f64, section: f64, len: f64, last: f64, up: f64) -> f64 {
    if up > 0.0 && last > 0.0 && section * speed > last {
        let reach = (last + (last * last + 4.0 * section * up * len).sqrt()) * 0.5;
        speed.min(reach / section)
    } else {
        speed
    }
}

struct Step {
    section: f64,
    len: f64,
    feed: f64,
}

/// The default path streams. Only a falling-rate limit needs future moves.
#[derive(Default)]
pub(super) struct Rates {
    last: f64,
    steps: Vec<Step>,
    replay: bool,
}

/// Retain fractional feeds for ramps. An integer step on a short segment
/// can consume more than the entire allowed change in rate.
fn ramp_feed(speed: f64) -> f64 {
    (speed * 60_000_000.0).floor() / 1_000_000.0
}

impl Rates {
    /// Return the modal F value, not an unrounded estimate in mm/s.
    pub(super) fn feed(&mut self, cfg: &PrinterConfig, speed: f64, section: f64, len: f64) -> f64 {
        let mut speed = speed.min(cfg.max_speed);
        let xy = super::feed_ceiling(cfg, super::Axis::XY);
        if xy > 0.0 {
            speed = speed.min(xy);
        }
        let limit = crate::volumetric_limit(cfg);
        if limit > 0.0 && section > 0.0 {
            speed = speed.min(limit / section);
        }
        let up = cfg.max_volumetric_rate_slope_positive;
        let down = cfg.max_volumetric_rate_slope_negative;
        if up <= 0.0 && down <= 0.0 {
            return (speed * 60.0 + 1e-9).floor();
        }
        if self.replay {
            return self.steps.pop().expect("same ordered moves on replay").feed;
        }
        let feed = ramp_feed(rising_speed(speed, section, len, self.last, up));
        self.last = section * (feed / 60.0);
        if down > 0.0 {
            self.steps.push(Step { section, len, feed });
        }
        feed
    }

    /// A fall is paid for by the following move's duration. Slow the approach
    /// rather than raising that move above its own limits. Each reduced rate
    /// remains at least the following rate, so no new rise is introduced.
    pub(super) fn prepare_replay(&mut self, down: f64) -> bool {
        let mut ceiling = f64::INFINITY;
        for step in self.steps.iter_mut().rev() {
            if step.section * (step.feed / 60.0) > ceiling {
                step.feed = ramp_feed(ceiling / step.section);
                self.replay = true;
            }
            let speed = step.feed / 60.0;
            ceiling = step.section * speed + down * step.len / speed;
        }
        self.steps.reverse();
        self.replay
    }
}
