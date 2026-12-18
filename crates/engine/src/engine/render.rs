//! Block rendering: schedule a block frame by frame, render each track's
//! block in one go, then mix to the device's channels.

use super::{Engine, GAIN_SNAP, sanitize};
use crate::command::MAX_BLOCK;

impl Engine {
    /// Fills `out` with interleaved audio. Left and right go to the first two
    /// channels and any others are silent; a mono device gets their average.
    pub fn process(&mut self, out: &mut [f32], channels: usize) {
        if channels == 0 {
            return;
        }
        self.drain_commands();
        self.apply_swaps();
        let whole = out.len() - out.len() % channels;
        let (body, tail) = out.split_at_mut(whole);
        tail.fill(0.0);
        for chunk in body.chunks_mut(MAX_BLOCK * channels) {
            self.render_block(chunk, channels);
        }
        self.publish_status();
    }

    /// Renders one block of at most `MAX_BLOCK` frames.
    fn render_block(&mut self, out: &mut [f32], channels: usize) {
        let frames = out.len() / channels;
        for offset in 0..frames {
            if self.transport.is_playing() {
                self.tick_tracks(offset);
            }
            self.transport.advance();
            self.frame += 1;
        }
        for track in &mut self.tracks {
            track.finish_block(frames);
        }
        for (offset, frame) in out.chunks_exact_mut(channels).enumerate() {
            let (left, right) = self.mix_frame(offset);
            write_frame(frame, left, right);
        }
        for track in &mut self.tracks {
            track.begin_block();
        }
    }

    /// Sums the tracks at one frame and applies the smoothed master gain.
    fn mix_frame(&mut self, offset: usize) -> (f32, f32) {
        let (mut left, mut right) = (0.0f32, 0.0f32);
        for track in &self.tracks {
            let (l, r) = track.output(offset);
            left += l;
            right += r;
        }
        self.gain += (self.gain_target - self.gain) * self.gain_coef;
        if (self.gain_target - self.gain).abs() < GAIN_SNAP {
            self.gain = self.gain_target;
        }
        (
            sanitize((left * self.gain).tanh()),
            sanitize((right * self.gain).tanh()),
        )
    }
}

fn write_frame(frame: &mut [f32], left: f32, right: f32) {
    match frame {
        [mono] => *mono = 0.5 * (left + right),
        [l, r, extra @ ..] => {
            *l = left;
            *r = right;
            extra.fill(0.0);
        }
        [] => {}
    }
}
