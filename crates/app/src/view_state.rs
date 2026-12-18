//! Small pieces of UI state that are worth testing without a window.

use std::time::{Duration, Instant};

/// How long a send error stays on screen.
const NOTICE_LIFETIME: Duration = Duration::from_secs(4);
/// How long the tempo field waits for the engine to confirm a change.
const TEMPO_CONFIRM_TIMEOUT: Duration = Duration::from_secs(1);
const TEMPO_EPSILON: f64 = 1e-9;

/// A message that fades after a few seconds or when something succeeds.
#[derive(Debug, Default)]
pub struct Notice {
    current: Option<(String, Instant)>,
}

impl Notice {
    pub fn show(&mut self, text: String, now: Instant) {
        self.current = Some((text, now));
    }

    pub fn clear(&mut self) {
        self.current = None;
    }

    pub fn text(&self, now: Instant) -> Option<&str> {
        let (text, since) = self.current.as_ref()?;
        (now.saturating_duration_since(*since) < NOTICE_LIFETIME).then_some(text.as_str())
    }
}

/// The tempo box: an edit value that follows the engine once it has caught up.
#[derive(Debug)]
pub struct TempoField {
    pub value: f64,
    sent: Option<(f64, Instant)>,
}

impl TempoField {
    pub fn new(tempo: f64) -> Self {
        Self {
            value: tempo,
            sent: None,
        }
    }

    /// Records that the user changed the value and it was sent to the engine.
    pub fn sent(&mut self, now: Instant) {
        self.sent = Some((self.value, now));
    }

    /// Follows the engine's tempo unless the user is editing or a change is
    /// still on its way.
    pub fn sync(&mut self, engine_tempo: f64, in_use: bool, now: Instant) {
        if in_use {
            return;
        }
        if let Some((sent, at)) = self.sent {
            let caught_up = (engine_tempo - sent).abs() < TEMPO_EPSILON;
            if !caught_up && now.saturating_duration_since(at) < TEMPO_CONFIRM_TIMEOUT {
                return;
            }
            self.sent = None;
        }
        self.value = engine_tempo;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notice_expires_and_clears() {
        let t0 = Instant::now();
        let mut notice = Notice::default();
        assert_eq!(notice.text(t0), None);
        notice.show("bad".into(), t0);
        assert_eq!(notice.text(t0 + Duration::from_secs(1)), Some("bad"));
        assert_eq!(notice.text(t0 + Duration::from_secs(5)), None);
        notice.clear();
        assert_eq!(notice.text(t0), None);
    }

    #[test]
    fn tempo_field_ignores_stale_status_until_it_catches_up() {
        let t0 = Instant::now();
        let mut field = TempoField::new(120.0);
        field.value = 140.0;
        field.sent(t0);
        field.sync(120.0, false, t0 + Duration::from_millis(30));
        assert_eq!(field.value, 140.0);
        field.sync(140.0, false, t0 + Duration::from_millis(60));
        field.sync(150.0, false, t0 + Duration::from_millis(90));
        assert_eq!(field.value, 150.0);
    }

    #[test]
    fn tempo_field_gives_up_waiting_and_respects_editing() {
        let t0 = Instant::now();
        let mut field = TempoField::new(120.0);
        field.value = 140.0;
        field.sent(t0);
        field.sync(120.0, true, t0 + Duration::from_secs(3));
        assert_eq!(field.value, 140.0);
        field.sync(120.0, false, t0 + Duration::from_secs(3));
        assert_eq!(field.value, 120.0);
    }
}
