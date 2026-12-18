//! The sound of Loomwave Test Tone: one sine per held key, with a short
//! release so notes end without a click.

/// Most notes that sound at once; a new note past this takes the quietest voice.
pub const MAX_VOICES: usize = 16;
/// Peak level of one note at full velocity.
const LEVEL: f32 = 0.2;
/// The release falls by about 63% in this long.
const RELEASE_SECONDS: f32 = 0.02;
/// A releasing voice below this gain is switched off.
const SILENT_GAIN: f32 = 1e-4;

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    key: u8,
    phase: f32,
    step: f32,
    gain: f32,
    releasing: bool,
    active: bool,
}

impl Voice {
    fn next(&mut self, release: f32) -> f32 {
        let sample = (self.phase * std::f32::consts::TAU).sin() * self.gain * LEVEL;
        self.phase = (self.phase + self.step).fract();
        if self.releasing {
            self.gain *= release;
            if self.gain < SILENT_GAIN {
                self.active = false;
            }
        }
        sample
    }
}

pub struct ToneBank {
    voices: [Voice; MAX_VOICES],
    sample_rate: f32,
    release: f32,
}

impl ToneBank {
    pub fn new(sample_rate: f64) -> Self {
        let sample_rate = sample_rate as f32;
        Self {
            voices: [Voice::default(); MAX_VOICES],
            sample_rate,
            release: (-1.0 / (RELEASE_SECONDS * sample_rate)).exp(),
        }
    }

    pub fn note_on(&mut self, key: u8, velocity: f32) {
        let slot = self
            .voices
            .iter()
            .position(|v| v.active && v.key == key)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .unwrap_or_else(|| self.quietest());
        self.voices[slot] = Voice {
            key,
            phase: 0.0,
            step: key_to_hz(key) / self.sample_rate,
            gain: velocity.clamp(0.0, 1.0),
            releasing: false,
            active: true,
        };
    }

    pub fn note_off(&mut self, key: u8) {
        for voice in self.voices.iter_mut().filter(|v| v.active && v.key == key) {
            voice.releasing = true;
        }
    }

    pub fn release_all(&mut self) {
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            voice.releasing = true;
        }
    }

    /// Silences every voice at once, with no release.
    pub fn stop_all(&mut self) {
        for voice in &mut self.voices {
            voice.active = false;
        }
    }

    pub fn is_active(&self) -> bool {
        self.voices.iter().any(|v| v.active)
    }

    /// Writes the mix of every voice into `out`.
    pub fn render(&mut self, out: &mut [f32]) {
        for sample in out.iter_mut() {
            *sample = self
                .voices
                .iter_mut()
                .filter(|v| v.active)
                .map(|v| v.next(self.release))
                .sum();
        }
    }

    fn quietest(&self) -> usize {
        self.voices
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.gain.total_cmp(&b.1.gain))
            .map_or(0, |(i, _)| i)
    }
}

fn key_to_hz(key: u8) -> f32 {
    440.0 * 2f32.powf((f32::from(key) - 69.0) / 12.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f64 = 48_000.0;

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |m, s| m.max(s.abs()))
    }

    #[test]
    fn a_note_sounds_at_its_pitch() {
        let mut bank = ToneBank::new(SR);
        bank.note_on(69, 1.0);
        let mut out = vec![0.0; 48_000];
        bank.render(&mut out);
        let rising_zero_crossings = out.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        assert!(
            (439..=441).contains(&rising_zero_crossings),
            "{rising_zero_crossings}"
        );
        assert!((peak(&out) - LEVEL).abs() < 1e-3);
    }

    #[test]
    fn a_released_note_decays_to_exact_silence() {
        let mut bank = ToneBank::new(SR);
        bank.note_on(60, 0.8);
        let mut out = vec![0.0; 4800];
        bank.render(&mut out);
        bank.note_off(60);
        let mut tail = vec![0.0; 24_000];
        bank.render(&mut tail);
        assert!(peak(&tail[..480]) > 0.01, "the release is not a cut");
        assert!(tail[12_000..].iter().all(|s| *s == 0.0));
        assert!(!bank.is_active());
    }

    #[test]
    fn more_notes_than_voices_steal_instead_of_panicking() {
        let mut bank = ToneBank::new(SR);
        for key in 40..40 + MAX_VOICES as u8 + 4 {
            bank.note_on(key, 0.5);
        }
        let mut out = vec![0.0; 256];
        bank.render(&mut out);
        assert!(out.iter().all(|s| s.is_finite()));
        bank.stop_all();
        assert!(!bank.is_active());
    }
}
