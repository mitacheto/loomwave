//! An ADSR envelope with linear attack and exponential decay and release.

/// Shortest attack, to avoid clicks.
const MIN_ATTACK_SECONDS: f32 = 0.002;
/// Release ends below this level.
const IDLE_LEVEL: f32 = 1e-5;
/// Decay is finished when this close to the sustain level.
const SUSTAIN_EPSILON: f32 = 1e-4;
/// `exp(-LN_1000)` is one thousandth: levels fall 60 dB in the given time.
const LN_1000: f32 = 6.907_755;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy, Debug)]
pub struct Envelope {
    stage: Stage,
    level: f32,
    attack_step: f32,
    decay_coef: f32,
    sustain: f32,
    release_coef: f32,
}

fn coefficient(seconds: f32, sample_rate: f32) -> f32 {
    (-LN_1000 / (seconds.max(1e-4) * sample_rate)).exp()
}

impl Envelope {
    pub fn new(sample_rate: f64, attack: f32, decay: f32, sustain: f32, release: f32) -> Self {
        let sr = sample_rate as f32;
        Self {
            stage: Stage::Idle,
            level: 0.0,
            attack_step: 1.0 / (attack.max(MIN_ATTACK_SECONDS) * sr),
            decay_coef: coefficient(decay, sr),
            sustain,
            release_coef: coefficient(release, sr),
        }
    }

    /// Starts the attack from the current level, so retriggers don't click.
    pub fn gate_on(&mut self) {
        self.stage = Stage::Attack;
    }

    pub fn gate_off(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
    }

    pub fn is_releasing(&self) -> bool {
        self.stage == Stage::Release
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn is_idle(&self) -> bool {
        self.stage == Stage::Idle
    }

    pub fn next(&mut self) -> f32 {
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += self.attack_step;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level = self.sustain + (self.level - self.sustain) * self.decay_coef;
                if self.level - self.sustain < SUSTAIN_EPSILON {
                    self.stage = Stage::Sustain;
                }
            }
            Stage::Sustain => self.level = self.sustain,
            Stage::Release => {
                self.level *= self.release_coef;
                if self.level < IDLE_LEVEL {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    #[test]
    fn attack_takes_at_least_two_milliseconds() {
        let mut env = Envelope::new(SR, 0.0, 0.1, 0.5, 0.1);
        env.gate_on();
        let first_ms: Vec<f32> = (0..48).map(|_| env.next()).collect();
        assert!(first_ms.iter().all(|&l| l < 0.6));
    }

    #[test]
    fn settles_on_sustain_then_releases_to_idle() {
        let mut env = Envelope::new(SR, 0.003, 0.1, 0.5, 0.1);
        env.gate_on();
        let level = (0..48_000).map(|_| env.next()).last().unwrap();
        assert!((level - 0.5).abs() < 1e-3);
        env.gate_off();
        for _ in 0..48_000 {
            env.next();
        }
        assert!(env.is_idle());
    }

    #[test]
    fn gate_off_on_idle_stays_idle() {
        let mut env = Envelope::new(SR, 0.003, 0.1, 0.5, 0.1);
        env.gate_off();
        assert!(env.is_idle());
        assert_eq!(env.next(), 0.0);
    }
}
