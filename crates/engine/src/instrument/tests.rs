use super::*;

const SR: f64 = 48_000.0;

fn render(inst: &mut Instrument, frames: usize) -> Vec<f32> {
    (0..frames).map(|_| inst.render()).collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn synth_note_is_audible_within_100ms() {
    for kind in [InstrumentKind::Bass, InstrumentKind::Keys] {
        let mut inst = Instrument::new(kind, SR);
        inst.note_on(57, 0.9);
        let out = render(&mut inst, 4800);
        assert!(peak(&out) > 0.01, "{kind:?} was silent");
    }
}

#[test]
fn synth_is_silent_two_seconds_after_release() {
    for kind in [InstrumentKind::Bass, InstrumentKind::Keys] {
        let mut inst = Instrument::new(kind, SR);
        inst.note_on(57, 0.9);
        render(&mut inst, 24_000);
        inst.note_off(57);
        let out = render(&mut inst, 96_000 + 4800);
        assert!(peak(&out[96_000..]) < 1e-4, "{kind:?} still sounding");
    }
}

#[test]
fn nine_notes_on_eight_voices_do_not_panic_and_stay_finite() {
    let mut inst = Instrument::new(InstrumentKind::Keys, SR);
    for pitch in 50..59 {
        inst.note_on(pitch, 1.0);
        render(&mut inst, 100);
    }
    assert!(render(&mut inst, 4800).iter().all(|s| s.is_finite()));
}

#[test]
fn retriggering_a_pitch_reuses_its_voice() {
    let mut inst = Instrument::new(InstrumentKind::Bass, SR);
    for _ in 0..20 {
        inst.note_on(40, 1.0);
        render(&mut inst, 10);
    }
    inst.note_on(45, 1.0);
    assert!(render(&mut inst, 4800).iter().all(|s| s.is_finite()));
}

#[test]
fn all_notes_off_releases_everything() {
    let mut inst = Instrument::new(InstrumentKind::Keys, SR);
    for p in [57, 60, 64] {
        inst.note_on(p, 0.8);
    }
    render(&mut inst, 4800);
    inst.all_notes_off();
    let out = render(&mut inst, 96_000 + 4800);
    assert!(peak(&out[96_000..]) < 1e-4);
}

#[test]
fn drum_kick_is_loud_then_silent() {
    let mut inst = Instrument::new(InstrumentKind::Drums, SR);
    inst.note_on(36, 1.0);
    let out = render(&mut inst, 96_000 + 4800);
    assert!(peak(&out[..4800]) > 0.1);
    assert!(peak(&out[96_000..]) < 1e-6);
    assert!(out.iter().all(|s| s.is_finite()));
}

#[test]
fn every_drum_sounds_and_unknown_pitches_do_not() {
    for pitch in [36, 38, 42, 46] {
        let mut inst = Instrument::new(InstrumentKind::Drums, SR);
        inst.note_on(pitch, 1.0);
        assert!(
            peak(&render(&mut inst, 4800)) > 0.01,
            "pitch {pitch} silent"
        );
    }
    let mut inst = Instrument::new(InstrumentKind::Drums, SR);
    inst.note_on(60, 1.0);
    assert_eq!(peak(&render(&mut inst, 4800)), 0.0);
}

#[test]
fn drum_note_off_is_ignored() {
    let mut inst = Instrument::new(InstrumentKind::Drums, SR);
    inst.note_on(36, 1.0);
    render(&mut inst, 100);
    inst.note_off(36);
    assert!(peak(&render(&mut inst, 2000)) > 0.05);
}

#[test]
fn closed_hat_chokes_open_hat() {
    let mut open = Instrument::new(InstrumentKind::Drums, SR);
    open.note_on(46, 1.0);
    render(&mut open, 2400);
    let mut choked = Instrument::new(InstrumentKind::Drums, SR);
    choked.note_on(46, 1.0);
    render(&mut choked, 2400);
    choked.note_on(42, 0.01);
    render(&mut choked, 4800);
    let open_tail = peak(&render(&mut open, 9600)[4800..]);
    let choked_tail = peak(&render(&mut choked, 9600)[4800..]);
    assert!(
        choked_tail < open_tail * 0.2,
        "{choked_tail} vs {open_tail}"
    );
}

fn biggest_step(samples: &[f32]) -> f32 {
    samples
        .windows(2)
        .fold(0.0, |m, w| m.max((w[1] - w[0]).abs()))
}

#[test]
fn retriggering_a_kick_does_not_click() {
    let mut inst = Instrument::new(InstrumentKind::Drums, SR);
    inst.note_on(36, 1.0);
    render(&mut inst, 150);
    inst.note_on(36, 1.0);
    let out = render(&mut inst, 600);
    assert!(biggest_step(&out) < 0.08, "step {}", biggest_step(&out));
}

#[test]
fn choked_open_hat_fades_instead_of_cutting() {
    let mut inst = Instrument::new(InstrumentKind::Drums, SR);
    inst.note_on(46, 1.0);
    render(&mut inst, 2400);
    inst.note_on(42, 0.001);
    let out = render(&mut inst, 4800);
    assert!(peak(&out[..48]) > 0.01, "cut instantly");
    assert!(peak(&out[960..]) < 1e-3, "still ringing");
}

#[test]
fn stealing_a_voice_does_not_jump() {
    let mut inst = Instrument::new(InstrumentKind::Keys, SR);
    for pitch in 50..58 {
        inst.note_on(pitch, 0.8);
    }
    render(&mut inst, 24_000);
    let before = render(&mut inst, 200);
    inst.note_on(70, 0.8);
    let after = render(&mut inst, 200);
    let limit = biggest_step(&before) * 3.0 + 0.01;
    assert!(
        biggest_step(&after) < limit,
        "{} vs {limit}",
        biggest_step(&after)
    );
}

#[test]
fn stealing_prefers_a_released_voice() {
    let mut inst = Instrument::new(InstrumentKind::Keys, SR);
    for pitch in 50..58 {
        inst.note_on(pitch, 0.8);
    }
    render(&mut inst, 24_000);
    inst.note_off(53);
    render(&mut inst, 480);
    inst.note_on(70, 0.8);
    // Pitch 50 is the oldest; it must survive because 53 was already releasing.
    inst.note_off(70);
    for pitch in 51..58 {
        inst.note_off(pitch);
    }
    let Instrument::Synth(synth) = &inst else {
        unreachable!()
    };
    assert!(synth.is_sounding(50));
    assert!(!synth.is_sounding(53));
}
