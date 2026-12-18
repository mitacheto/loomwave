use loomwave_clap_host::{PluginEntry, instruments_in};
use loomwave_engine::{Engine, create, demo_project};
use loomwave_test_plugin::{PLUGIN_ID, TestToneEntry};

use super::*;

const SR: f64 = 48_000.0;

fn engine() -> (Engine, EngineHandle) {
    create(&demo_project(), SR).unwrap()
}

fn test_tone() -> (PluginEntry, PluginInfo) {
    let path = std::path::Path::new("/loomwave/tests/test-tone.clap");
    let entry =
        PluginEntry::load_from_clack::<TestToneEntry>(c"/loomwave/tests/test-tone.clap").unwrap();
    let info = instruments_in(&entry, path).unwrap().remove(0);
    assert_eq!(info.id, PLUGIN_ID);
    (entry, info)
}

fn block(engine: &mut Engine) {
    engine.process(&mut [0.0; 256], 2);
}

#[test]
fn a_plugin_stays_loaded_until_the_engine_hands_it_back() {
    let (mut engine, mut handle) = engine();
    let (entry, info) = test_tone();
    let mut rack = Rack::default();
    rack.choose_plugin(&mut handle, 1, &entry, &info, SR)
        .unwrap();
    block(&mut engine);
    assert_eq!(rack.loaded(), 1);
    assert!(rack.collect_retired(&mut handle).is_empty());
    assert_eq!(rack.loaded(), 1, "still playing");

    rack.choose(&mut handle, 1, &Choice::BuiltIn(InstrumentKind::Bass), SR)
        .unwrap();
    block(&mut engine);
    assert!(rack.collect_retired(&mut handle).is_empty());
    assert_eq!(rack.loaded(), 0, "retired once it came back");
}

#[test]
fn replacing_one_plugin_with_another_retires_the_first() {
    let (mut engine, mut handle) = engine();
    let (entry, info) = test_tone();
    let mut rack = Rack::default();
    rack.choose_plugin(&mut handle, 0, &entry, &info, SR)
        .unwrap();
    block(&mut engine);
    rack.choose_plugin(&mut handle, 0, &entry, &info, SR)
        .unwrap();
    block(&mut engine);
    assert!(rack.collect_retired(&mut handle).is_empty());
    assert_eq!(rack.loaded(), 1);
}

#[test]
fn a_refused_swap_shuts_the_plugin_down_and_says_why() {
    let (_engine, mut handle) = engine();
    let (entry, info) = test_tone();
    let mut rack = Rack::default();
    let message = rack
        .choose_plugin(&mut handle, 99, &entry, &info, SR)
        .unwrap_err();
    assert!(message.contains("99"), "{message}");
    assert_eq!(rack.loaded(), 0);
}

#[test]
fn a_plugin_that_cannot_load_gives_a_readable_message() {
    let (_engine, mut handle) = engine();
    let mut rack = Rack::default();
    let missing = PluginInfo {
        id: "dev.example.gone".into(),
        name: "Gone".into(),
        vendor: String::new(),
        path: "/nowhere/Gone.clap".into(),
    };
    let message = rack
        .choose(&mut handle, 0, &Choice::Plugin(missing), SR)
        .unwrap_err();
    assert!(message.contains("Gone.clap"), "{message}");
    assert_eq!(rack.loaded(), 0);
}
