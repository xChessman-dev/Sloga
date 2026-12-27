//! Delays are measured from the input event, never from completion of the
//! previous check. The desktop and WebView use the same timing table.
use serde::{Deserialize, Serialize};
use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    #[default]
    Adaptive,
    Instant,
    Fast,
    Calm,
    Manual,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Delays {
    pub word: u64,
    pub end: u64,
    pub pause: u64,
    pub paste: u64,
}
impl Delays {
    fn new(word: u64, end: u64, pause: u64) -> Self {
        Self {
            word,
            end,
            pause,
            paste: pause.max(120),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Timing {
    pub speed: Speed,
    pub telegram: bool,
    pub manual: u64,
}

const START: u64 = 95;
const IDLE: u64 = 1200;
const BANDS: [u64; 5] = [55, 85, 125, 190, u64::MAX];

impl Timing {
    pub fn delays(self, gap: u64) -> Delays {
        let pause = |chat, other| if self.telegram { chat } else { other };
        match self.speed {
            Speed::Instant => Delays::new(5, 30, pause(65, 90)),
            Speed::Fast => Delays::new(10, 50, pause(150, 220)),
            Speed::Calm => Delays::new(15, 70, pause(500, 800)),
            Speed::Manual => Delays::new(15, self.manual.min(70), self.manual),
            Speed::Adaptive => match BANDS.partition_point(|&limit| gap > limit) {
                0 => Delays::new(5, 30, pause(120, 150)),
                1 => Delays::new(7, 40, pause(145, 180)),
                2 => Delays::new(9, 50, pause(180, 220)),
                3 => Delays::new(12, 60, pause(245, 310)),
                _ => Delays::new(15, 70, pause(370, 470)),
            },
        }
    }
}

#[derive(Default)]
pub struct Cadence {
    previous: Option<Instant>,
    average: u64,
}
impl Cadence {
    pub fn sample(&mut self, now: Instant) -> u64 {
        let elapsed = self
            .previous
            .replace(now)
            .map(|t| now.saturating_duration_since(t).as_millis() as u64);
        self.average = match elapsed {
            Some(ms) if ms < IDLE => (3 * self.average + ms.clamp(15, 350) + 2) / 4,
            _ => START,
        };
        self.average
    }
    pub fn estimate(&self) -> u64 {
        if self.previous.is_some() {
            self.average
        } else {
            START
        }
    }
}

pub fn catalog() -> serde_json::Value {
    let mut table = serde_json::json!({"start":START,"idle":IDLE});
    for speed in [
        Speed::Adaptive,
        Speed::Instant,
        Speed::Fast,
        Speed::Calm,
        Speed::Manual,
    ] {
        let mut rows = Vec::new();
        for limit in BANDS {
            let desktop = Timing {
                speed,
                telegram: false,
                manual: 850,
            };
            let telegram = Timing {
                telegram: true,
                ..desktop
            };
            rows.push(serde_json::json!({
                "limit":limit.min(IDLE),"desktop":desktop.delays(limit),
                "telegram":telegram.delays(limit)
            }));
            if speed != Speed::Adaptive {
                break;
            }
        }
        let name = serde_json::to_value(speed).unwrap();
        table[name.as_str().unwrap()] = rows.into();
    }
    table
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn adaptive_follows_cadence_and_forgets_idle_time() {
        let mut clock = Cadence::default();
        let mut now = Instant::now();
        let timing = Timing {
            speed: Speed::Adaptive,
            telegram: false,
            manual: 850,
        };
        assert_eq!(timing.delays(clock.sample(now)).pause, 220);
        for _ in 0..10 {
            now += Duration::from_millis(32);
            clock.sample(now);
        }
        let fast = timing.delays(clock.estimate());
        assert_eq!((fast.word, fast.end, fast.pause), (5, 30, 150));
        for _ in 0..10 {
            now += Duration::from_millis(280);
            clock.sample(now);
        }
        assert_eq!(timing.delays(clock.estimate()).pause, 470);
        assert_eq!(clock.sample(now + Duration::from_secs(2)), START);
    }

    #[test]
    fn explicit_choices_do_not_drift_with_typing_speed() {
        for (speed, word, end, tg, other) in [
            (Speed::Instant, 5, 30, 65, 90),
            (Speed::Fast, 10, 50, 150, 220),
            (Speed::Calm, 15, 70, 500, 800),
            (Speed::Manual, 15, 70, 350, 850),
        ] {
            for gap in [25, 100, 300] {
                for (telegram, pause) in [(true, tg), (false, other)] {
                    let manual = if telegram { 350 } else { 850 };
                    let d = Timing {
                        speed,
                        telegram,
                        manual,
                    }
                    .delays(gap);
                    assert_eq!((d.word, d.end, d.pause), (word, end, pause));
                    assert!(d.paste >= 120);
                }
            }
        }
    }
}
