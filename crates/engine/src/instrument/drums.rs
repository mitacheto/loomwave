//! A tiny synthesized drum kit: kick, snare, closed and open hat.

use std::f32::consts::TAU;

const KICK: u8 = 36;
const SNARE: u8 = 38;
const CLOSED_HAT: u8 = 42;
const OPEN_HAT: u8 = 46;

const LN_1000: f32 = 6.907_755;
/// A one-shot is done when its level falls below this.
const DONE: f32 = 1e-5;

/// Per-sample multiplier that falls 60 dB over `seconds`.
fn decay(seconds: f32, sr: f32) -> f32 {
    (-LN_1000 / (seconds * sr)).exp()
}

/// How long a retrigger ramps or a choke fades.
const FADE_SECONDS: f32 = 0.0025;

/// A decaying level that changes smoothly when hit again or choked.
#[derive(Clone, Copy, Debug, Default)]
struct Level {
    value: f32,
    coef: f32,
    ramp_step: f32,
    ramp_left: u32,
    choke_coef: f32,
    choking: bool,
    ramp_samples: u32,
}

impl Level {
    fn new(seconds: f32, sr: f32) -> Self {
        Self {
            coef: decay(seconds, sr),
            choke_coef: decay(FADE_SECONDS, sr),
            ramp_samples: (FADE_SECONDS * sr) as u32,
            ..Self::default()
        }
    }

    /// Starts at `velocity`, or ramps there if still sounding.
    fn hit(&mut self, velocity: f32) {
        self.choking = false;
        if self.value <= 0.0 {
            self.value = velocity;
            self.ramp_left = 0;
        } else {
            self.ramp_step = (velocity - self.value) / self.ramp_samples as f32;
            self.ramp_left = self.ramp_samples;
        }
    }

    /// Fades out quickly instead of cutting.
    fn choke(&mut self) {
        self.choking = true;
        self.ramp_left = 0;
    }

    fn step(&mut self) -> f32 {
        let v = self.value;
        if self.choking {
            self.value *= self.choke_coef;
        } else if self.ramp_left > 0 {
            self.ramp_left -= 1;
            self.value += self.ramp_step;
        } else {
            self.value *= self.coef;
        }
        if self.value < DONE {
            self.value = 0.0;
            self.choking = false;
        }
        v
    }

    fn is_active(&self) -> bool {
        self.value > 0.0
    }
}

#[derive(Clone, Debug)]
pub struct DrumKit {
    sr: f32,
    noise_state: u32,
    kick: Level,
    kick_phase: f32,
    kick_time: f32,
    snare_noise: Level,
    snare_tone: Level,
    snare_phase: f32,
    closed: Level,
    open: Level,
    /// One-pole low-pass states used to high-pass the noise.
    hp: [f32; 2],
}

impl DrumKit {
    pub fn new(sample_rate: f64) -> Self {
        let sr = sample_rate as f32;
        let level = |seconds| Level::new(seconds, sr);
        Self {
            sr,
            noise_state: 0x1234_5678,
            kick: level(0.4),
            kick_phase: 0.0,
            kick_time: 0.0,
            snare_noise: level(0.18),
            snare_tone: level(0.1),
            snare_phase: 0.0,
            closed: level(0.045),
            open: level(0.3),
            hp: [0.0; 2],
        }
    }

    pub fn note_on(&mut self, pitch: u8, velocity: f32) {
        match pitch {
            KICK => {
                if !self.kick.is_active() {
                    self.kick_phase = 0.0;
                }
                self.kick.hit(velocity);
                self.kick_time = 0.0;
            }
            SNARE => {
                if !self.snare_noise.is_active() {
                    self.hp[0] = 0.0;
                }
                if !self.snare_tone.is_active() {
                    self.snare_phase = 0.0;
                }
                self.snare_noise.hit(velocity);
                self.snare_tone.hit(velocity);
            }
            CLOSED_HAT => {
                self.start_hat();
                self.open.choke();
                self.closed.hit(velocity);
            }
            OPEN_HAT => {
                self.start_hat();
                self.open.hit(velocity);
            }
            _ => {}
        }
    }

    /// Clears the hat's filter when no hat was sounding.
    fn start_hat(&mut self) {
        if !self.closed.is_active() && !self.open.is_active() {
            self.hp[1] = 0.0;
        }
    }

    /// Drums are one-shots: releases and all-notes-off change nothing.
    pub fn render(&mut self) -> f32 {
        let noise = self.next_noise();
        let mut out = 0.0;
        if self.kick.is_active() {
            out += 0.9 * self.kick_sample();
        }
        if self.snare_noise.is_active() || self.snare_tone.is_active() {
            out += self.snare_sample(noise);
        }
        if self.closed.is_active() || self.open.is_active() {
            let bright = self.high_pass(noise, 1, 7000.0);
            out += 0.35 * bright * (self.closed.step() + self.open.step());
        }
        out
    }

    /// xorshift32 white noise in -1..1.
    fn next_noise(&mut self) -> f32 {
        let mut x = self.noise_state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.noise_state = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    fn high_pass(&mut self, input: f32, slot: usize, cutoff: f32) -> f32 {
        let x = TAU * cutoff / self.sr;
        self.hp[slot] += x / (1.0 + x) * (input - self.hp[slot]);
        input - self.hp[slot]
    }

    fn kick_sample(&mut self) -> f32 {
        let freq = 48.0 + 112.0 * (-self.kick_time / 0.02).exp();
        self.kick_time += 1.0 / self.sr;
        self.kick_phase += freq / self.sr;
        self.kick_phase -= self.kick_phase.floor();
        (self.kick_phase * TAU).sin() * self.kick.step()
    }

    fn snare_sample(&mut self, noise: f32) -> f32 {
        let hissy = self.high_pass(noise, 0, 1500.0);
        self.snare_phase += 190.0 / self.sr;
        self.snare_phase -= self.snare_phase.floor();
        let tone = (self.snare_phase * TAU).sin() * self.snare_tone.step();
        0.5 * hissy * self.snare_noise.step() + 0.4 * tone
    }
}
