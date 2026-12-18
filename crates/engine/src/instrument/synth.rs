//! An eight-voice subtractive synth: PolyBLEP saws into a 12 dB low-pass.

use std::f32::consts::TAU;

use super::InstrumentKind;
use super::envelope::Envelope;

const VOICES: usize = 8;

/// Everything that makes the bass sound different from the keys.
#[derive(Clone, Copy, Debug)]
struct Preset {
    /// Saw detune amounts in cents; one oscillator per entry (at most 2).
    detune_cents: [f32; 2],
    saw_count: usize,
    /// Level of a sine one octave below the note.
    sub_level: f32,
    cutoff_hz: f32,
    /// How far the envelope opens the filter, as a multiple of the cutoff.
    envelope_amount: f32,
    adsr: [f32; 4],
    gain: f32,
}

const BASS: Preset = Preset {
    detune_cents: [0.0, 0.0],
    saw_count: 1,
    sub_level: 0.8,
    cutoff_hz: 600.0,
    envelope_amount: 1.5,
    adsr: [0.003, 0.25, 0.5, 0.08],
    gain: 0.45,
};

const KEYS: Preset = Preset {
    detune_cents: [-7.0, 7.0],
    saw_count: 2,
    sub_level: 0.0,
    cutoff_hz: 2200.0,
    envelope_amount: 0.5,
    adsr: [0.02, 0.6, 0.6, 0.5],
    gain: 0.16,
};

#[derive(Clone, Copy, Debug)]
struct Voice {
    pitch: u8,
    velocity: f32,
    age: u64,
    env: Envelope,
    phases: [f32; 2],
    /// Phase steps per sample for each saw, fixed when the note starts.
    increments: [f32; 2],
    sub_phase: f32,
    sub_increment: f32,
    lp: [f32; 2],
}

pub fn midi_to_hz(pitch: u8) -> f32 {
    440.0 * 2.0_f32.powf((f32::from(pitch) - 69.0) / 12.0)
}

/// Band-limits the saw's jump at the wrap point.
fn poly_blep(phase: f32, dt: f32) -> f32 {
    if phase < dt {
        let t = phase / dt;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - dt {
        let t = (phase - 1.0) / dt;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

fn wrap(phase: f32) -> f32 {
    if phase >= 1.0 { phase - 1.0 } else { phase }
}

#[derive(Clone, Debug)]
pub struct Synth {
    sample_rate: f32,
    preset: Preset,
    voices: [Voice; VOICES],
    clock: u64,
}

impl Synth {
    pub fn new(kind: InstrumentKind, sample_rate: f64) -> Self {
        let preset = if kind == InstrumentKind::Bass {
            BASS
        } else {
            KEYS
        };
        let [a, d, s, r] = preset.adsr;
        let voice = Voice {
            pitch: 0,
            velocity: 0.0,
            age: 0,
            env: Envelope::new(sample_rate, a, d, s, r),
            phases: [0.0; 2],
            increments: [0.0; 2],
            sub_phase: 0.0,
            sub_increment: 0.0,
            lp: [0.0; 2],
        };
        Self {
            sample_rate: sample_rate as f32,
            preset,
            voices: [voice; VOICES],
            clock: 0,
        }
    }

    pub fn note_on(&mut self, pitch: u8, velocity: f32) {
        self.clock += 1;
        let index = self.pick_voice(pitch);
        let voice = &mut self.voices[index];
        let fresh = voice.env.is_idle();
        voice.pitch = pitch;
        voice.velocity = velocity;
        voice.age = self.clock;
        let freq = midi_to_hz(pitch);
        for (inc, cents) in voice.increments.iter_mut().zip(self.preset.detune_cents) {
            *inc = freq * 2.0_f32.powf(cents / 1200.0) / self.sample_rate;
        }
        voice.sub_increment = freq * 0.5 / self.sample_rate;
        if fresh {
            voice.phases = [0.0; 2];
            voice.sub_phase = 0.0;
            voice.lp = [0.0; 2];
        }
        voice.env.gate_on();
    }

    /// Same pitch first, then an idle voice, then the quietest one.
    fn pick_voice(&self, pitch: u8) -> usize {
        let same = self
            .voices
            .iter()
            .position(|v| !v.env.is_idle() && v.pitch == pitch);
        same.or_else(|| self.voices.iter().position(|v| v.env.is_idle()))
            .unwrap_or_else(|| self.quietest())
    }

    /// A releasing voice if there is one, else the lowest-level voice.
    fn quietest(&self) -> usize {
        let key = |v: &Voice| (!v.env.is_releasing(), v.env.level());
        let order = |a: &(usize, &Voice), b: &(usize, &Voice)| {
            let (ka, kb) = (key(a.1), key(b.1));
            ka.0.cmp(&kb.0)
                .then(ka.1.total_cmp(&kb.1))
                .then(a.1.age.cmp(&b.1.age))
        };
        self.voices
            .iter()
            .enumerate()
            .min_by(order)
            .map_or(0, |(i, _)| i)
    }

    /// Whether a held (not yet released) voice is playing this pitch.
    #[cfg(test)]
    pub fn is_sounding(&self, pitch: u8) -> bool {
        self.voices
            .iter()
            .any(|v| v.pitch == pitch && !v.env.is_idle() && !v.env.is_releasing())
    }

    pub fn note_off(&mut self, pitch: u8) {
        for voice in self.voices.iter_mut().filter(|v| v.pitch == pitch) {
            voice.env.gate_off();
        }
    }

    pub fn all_notes_off(&mut self) {
        for voice in &mut self.voices {
            voice.env.gate_off();
        }
    }

    pub fn render(&mut self) -> f32 {
        let (sr, preset) = (self.sample_rate, self.preset);
        let mut mix = 0.0;
        for voice in self.voices.iter_mut().filter(|v| !v.env.is_idle()) {
            mix += render_voice(voice, &preset, sr);
        }
        mix * preset.gain
    }
}

fn render_voice(voice: &mut Voice, preset: &Preset, sr: f32) -> f32 {
    let level = voice.env.next();
    let mut raw = 0.0;
    for i in 0..preset.saw_count {
        let dt = voice.increments[i];
        let phase = voice.phases[i];
        raw += 2.0 * phase - 1.0 - poly_blep(phase, dt);
        voice.phases[i] = wrap(phase + dt);
    }
    raw /= preset.saw_count as f32;
    if preset.sub_level > 0.0 {
        raw += preset.sub_level * (voice.sub_phase * TAU).sin();
        voice.sub_phase = wrap(voice.sub_phase + voice.sub_increment);
    }
    let cutoff = (preset.cutoff_hz * (1.0 + preset.envelope_amount * level)).min(sr * 0.45);
    let x = TAU * cutoff / sr;
    let coef = x / (1.0 + x);
    voice.lp[0] += coef * (raw - voice.lp[0]);
    voice.lp[1] += coef * (voice.lp[0] - voice.lp[1]);
    voice.lp[1] * level * voice.velocity
}
