//! The transport: a beat clock driven one audio frame at a time.

/// Beats in one bar (the engine is fixed at 4/4).
pub const BEATS_PER_BAR: f64 = 4.0;

/// Counts frames and converts them to beats.
///
/// The position is `base_beat` plus whole frames since the last rebase, so no
/// floating-point error piles up frame by frame.
#[derive(Clone, Debug)]
pub struct Transport {
    sample_rate: f64,
    tempo: f64,
    base_beat: f64,
    frames_since_base: u64,
    playing: bool,
}

impl Transport {
    pub fn new(sample_rate: f64, tempo: f64) -> Self {
        Self {
            sample_rate,
            tempo,
            base_beat: 0.0,
            frames_since_base: 0,
            playing: false,
        }
    }

    pub fn tempo(&self) -> f64 {
        self.tempo
    }

    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn beats_per_frame(&self) -> f64 {
        self.tempo / 60.0 / self.sample_rate
    }

    /// Half a frame, in beats: how early an event may fire.
    pub fn tolerance(&self) -> f64 {
        0.5 * self.beats_per_frame()
    }

    pub fn beat(&self) -> f64 {
        self.base_beat + self.frames_since_base as f64 * self.beats_per_frame()
    }

    /// Changes speed without moving the position.
    pub fn set_tempo(&mut self, tempo: f64) {
        self.base_beat = self.beat();
        self.frames_since_base = 0;
        self.tempo = tempo;
    }

    /// Plays from beat 0.
    pub fn start(&mut self) {
        self.base_beat = 0.0;
        self.frames_since_base = 0;
        self.playing = true;
    }

    pub fn stop(&mut self) {
        self.playing = false;
    }

    /// Moves one frame forward, but only while playing.
    pub fn advance(&mut self) {
        if self.playing {
            self.frames_since_base += 1;
        }
    }
}

#[cfg(test)]
mod tests;
