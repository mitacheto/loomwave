//! Hosts Loomwave Test Tone in-process and plays it through the adapter.

use clack_host::prelude::PluginEntry;
use loomwave_clap_host::{ClapHostError, ClapInstrument, LoadedPlugin, instruments_in};
use loomwave_engine::{ExternalInstrument, MAX_BLOCK, NoteAction, TimedEvent};
use loomwave_test_plugin::{PLUGIN_ID, TestToneEntry};

const SR: f64 = 48_000.0;

fn entry() -> PluginEntry {
    PluginEntry::load_from_clack::<TestToneEntry>(c"/loomwave/tests/test-tone.clap")
        .expect("the test plugin's entry initialises")
}

fn load() -> (LoadedPlugin, ClapInstrument) {
    LoadedPlugin::instantiate(&entry(), PLUGIN_ID, SR).expect("the test plugin loads")
}

fn render(inst: &mut ClapInstrument, events: &[TimedEvent], frames: usize) -> (Vec<f32>, Vec<f32>) {
    let (mut left, mut right) = (vec![9.0; frames], vec![9.0; frames]);
    inst.process(events, &mut left, &mut right);
    (left, right)
}

fn on(offset: usize, pitch: u8) -> TimedEvent {
    TimedEvent {
        offset,
        action: NoteAction::On {
            pitch,
            velocity: 0.9,
        },
    }
}

fn peak(samples: &[f32]) -> f32 {
    samples.iter().fold(0.0, |m, s| m.max(s.abs()))
}

#[test]
fn the_entry_lists_test_tone_as_an_instrument() {
    let found = instruments_in(&entry(), "/loomwave/tests/test-tone.clap".as_ref()).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].id, PLUGIN_ID);
    assert_eq!(found[0].name, "Loomwave Test Tone");
    assert_eq!(found[0].vendor, "Loomwave");
}

#[test]
fn a_note_at_offset_100_starts_exactly_there_then_decays_to_silence() {
    let (plugin, mut inst) = load();
    let (left, right) = render(&mut inst, &[on(100, 69)], 512);
    assert!(
        left[..100].iter().chain(&right[..100]).all(|s| *s == 0.0),
        "silent before 100"
    );
    assert!(peak(&left[100..140]) > 0.01, "sounding from 100");
    assert!(peak(&right[100..140]) > 0.01, "on both channels");

    let off = TimedEvent {
        offset: 0,
        action: NoteAction::Off { pitch: 69 },
    };
    let (release, _) = render(&mut inst, &[off], 512);
    assert!(peak(&release[..64]) > 0.01, "the release is not a cut");
    let mut tail = Vec::new();
    for _ in 0..(SR as usize / 2 / MAX_BLOCK) {
        tail.extend(render(&mut inst, &[], MAX_BLOCK).0);
    }
    assert!(
        tail[tail.len() - MAX_BLOCK..].iter().all(|s| *s == 0.0),
        "silent after the release"
    );
    plugin.retire(inst).unwrap();
}

#[test]
fn all_off_releases_every_held_note() {
    let (plugin, mut inst) = load();
    render(&mut inst, &[on(0, 60), on(0, 64), on(0, 67)], 256);
    let all_off = TimedEvent {
        offset: 0,
        action: NoteAction::AllOff,
    };
    render(&mut inst, &[all_off], 256);
    let mut tail = Vec::new();
    for _ in 0..30 {
        tail.extend(render(&mut inst, &[], MAX_BLOCK).0);
    }
    assert!(tail[tail.len() - MAX_BLOCK..].iter().all(|s| *s == 0.0));
    plugin.retire(inst).unwrap();
}

#[test]
fn events_in_an_empty_block_play_at_the_start_of_the_next() {
    let (plugin, mut inst) = load();
    render(&mut inst, &[on(0, 72)], 0);
    let (left, _) = render(&mut inst, &[], 64);
    assert!(peak(&left[..8]) > 0.001);
    plugin.retire(inst).unwrap();
}

#[test]
fn a_retired_instrument_comes_back_through_the_engine_trait() {
    let (plugin, mut inst) = load();
    inst.stop();
    let boxed: Box<dyn ExternalInstrument> = Box::new(inst);
    let Ok(back) = ClapInstrument::from_retired(boxed) else {
        panic!("it is a ClapInstrument");
    };
    assert!(plugin.owns(&back));
    plugin.retire(back).unwrap();
}

#[test]
fn an_instrument_is_only_retired_by_its_own_plugin() {
    let (first, first_inst) = load();
    let (second, second_inst) = load();
    let wrong = *first.retire(second_inst).unwrap_err();
    assert!(matches!(wrong.error, ClapHostError::WrongInstance));
    let (first, first_inst) = (wrong.plugin, first_inst);
    first.retire(first_inst).unwrap();
    second.retire(wrong.instrument).unwrap();
}

#[test]
fn an_unknown_id_is_a_typed_error() {
    let error = LoadedPlugin::instantiate(&entry(), "dev.loomwave.nope", SR)
        .err()
        .unwrap();
    assert!(matches!(error, ClapHostError::PluginNotFound(ref id) if id == "dev.loomwave.nope"));
    let error = LoadedPlugin::instantiate(&entry(), "bad\0id", SR)
        .err()
        .unwrap();
    assert!(matches!(error, ClapHostError::BadPluginId(_)));
}

#[test]
fn the_plugin_sounds_inside_the_engine() {
    let (mut engine, mut handle) =
        loomwave_engine::create(&loomwave_engine::demo_project(), SR).unwrap();
    let (plugin, inst) = load();
    handle.set_external(1, Box::new(inst)).ok().unwrap();
    handle
        .send(loomwave_engine::Command::LaunchScene(0))
        .unwrap();
    let mut with_plugin = vec![0.0f32; 2 * 48_000];
    for chunk in with_plugin.chunks_mut(2 * 512) {
        engine.process(chunk, 2);
    }
    let (mut reference, mut ref_handle) =
        loomwave_engine::create(&loomwave_engine::demo_project(), SR).unwrap();
    ref_handle
        .send(loomwave_engine::Command::LaunchScene(0))
        .unwrap();
    let mut without = vec![0.0f32; 2 * 48_000];
    for chunk in without.chunks_mut(2 * 512) {
        reference.process(chunk, 2);
    }
    let differs = with_plugin
        .iter()
        .zip(&without)
        .any(|(a, b)| (a - b).abs() > 1e-3);
    assert!(differs, "the plugin replaced the built-in bass");
    handle
        .set_builtin(1, loomwave_engine::InstrumentKind::Bass)
        .unwrap();
    engine.process(&mut [0.0; 128], 2);
    let Ok(back) = ClapInstrument::from_retired(handle.take_retired().unwrap()) else {
        panic!("it is a ClapInstrument");
    };
    plugin.retire(back).unwrap();
}

#[test]
fn pitches_above_127_are_ignored() {
    let (plugin, mut inst) = load();
    let (left, _) = render(&mut inst, &[on(0, 200)], 256);
    assert!(left.iter().all(|s| *s == 0.0));
    plugin.retire(inst).unwrap();
}

#[test]
fn a_flood_of_events_in_empty_blocks_is_capped_not_grown() {
    let (plugin, mut inst) = load();
    let flood: Vec<TimedEvent> = (0..600).map(|i| on(0, (i % 100) as u8)).collect();
    for _ in 0..4 {
        render(&mut inst, &flood, 0);
    }
    assert!(inst.queued_events() <= loomwave_clap_host::EVENT_CAPACITY);
    let (left, _) = render(&mut inst, &[], 64);
    assert!(left.iter().all(|s| s.is_finite()));
    plugin.retire(inst).unwrap();
}
