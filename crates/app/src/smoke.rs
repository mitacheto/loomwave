//! `--smoke`: plays the demo for a moment and checks the audio path works.
//! `--smoke PLUGIN_ID`: the same, with that CLAP instrument on the Keys
//! track for a while and the built-in Keys back after it, picked through
//! the same rack the window uses.

use std::process::ExitCode;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

use loomwave_engine::{Command, EngineHandle, InstrumentKind, Project, demo_project};

use crate::audio;
use crate::picker::Choice;
use crate::rack::Rack;

const PLAY_TIME: Duration = Duration::from_millis(1500);
/// How long the plugin plays before the built-in Keys come back.
const PLUGIN_TIME: Duration = Duration::from_millis(4000);
/// How long the built-in Keys play after the swap back.
const BUILTIN_TIME: Duration = Duration::from_millis(2000);
const SMOKE_GAIN: f32 = 0.15;

pub fn run(plugin: Option<&str>) -> ExitCode {
    let result = match plugin {
        None => check(),
        Some(id) => check_plugin(id),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            eprintln!("smoke test failed: {reason}");
            ExitCode::FAILURE
        }
    }
}

fn check() -> Result<(), String> {
    let (output, mut handle) = audio::start(&demo_project()).map_err(|e| e.to_string())?;
    handle
        .send(Command::SetMasterGain(SMOKE_GAIN))
        .map_err(|e| e.to_string())?;
    handle
        .send(Command::LaunchScene(0))
        .map_err(|e| e.to_string())?;
    sleep(PLAY_TIME);

    let status = handle.latest_status();
    let health = &output.health;
    let (callbacks, frames) = (health.callbacks(), health.frames());
    let beat = status.map_or(0.0, |s| s.beat);
    println!(
        "device={} rate={} channels={} callbacks={callbacks} frames={frames} beat={beat:.2}",
        output.device_name, output.sample_rate, output.channels
    );
    let health = Arc::clone(health);
    audio::shutdown(output, &mut handle);

    if let Some(error) = health.last_error() {
        return Err(format!("stream error: {error}"));
    }
    if callbacks == 0 || frames == 0 {
        return Err("the audio callback never ran".to_owned());
    }
    match status {
        Some(s) if s.playing && s.beat > 0.0 => Ok(()),
        Some(_) => Err("the transport was not playing or did not move".to_owned()),
        None => Err("the engine published no status".to_owned()),
    }
}

/// Plays the demo with plugin `id` on the Keys track, then swaps the
/// built-in Keys back and retires the plugin.
fn check_plugin(id: &str) -> Result<(), String> {
    let info = find_plugin(id)?;
    let project = demo_project();
    let keys = keys_track(&project)?;
    let (output, mut handle) = audio::start(&project).map_err(|e| e.to_string())?;
    let sample_rate = f64::from(output.sample_rate);
    let mut rack = Rack::default();
    let picked = play_with_plugin(&mut rack, &mut handle, keys, &info, sample_rate);
    let retired = rack.collect_retired(&mut handle);
    let beat = handle.latest_status().map_or(0.0, |s| s.beat);
    let health = Arc::clone(&output.health);
    println!(
        "device={} plugin={} track=Keys callbacks={} frames={} beat={beat:.2}",
        output.device_name,
        info.name,
        health.callbacks(),
        health.frames()
    );
    audio::shutdown(output, &mut handle);
    rack.clear();
    picked?;
    if let Some(problem) = retired.first() {
        return Err(format!("retiring the plugin: {problem}"));
    }
    match health.last_error() {
        Some(error) => Err(format!("stream error: {error}")),
        None => Ok(()),
    }
}

fn play_with_plugin(
    rack: &mut Rack,
    handle: &mut EngineHandle,
    keys: usize,
    info: &loomwave_clap_host::PluginInfo,
    sample_rate: f64,
) -> Result<(), String> {
    let send = |handle: &mut EngineHandle, command| handle.send(command).map_err(|e| e.to_string());
    send(handle, Command::SetMasterGain(SMOKE_GAIN))?;
    rack.choose(handle, keys, &Choice::Plugin(info.clone()), sample_rate)?;
    send(handle, Command::LaunchScene(0))?;
    sleep(PLUGIN_TIME);
    rack.choose(
        handle,
        keys,
        &Choice::BuiltIn(InstrumentKind::Keys),
        sample_rate,
    )?;
    sleep(BUILTIN_TIME);
    Ok(())
}

fn find_plugin(id: &str) -> Result<loomwave_clap_host::PluginInfo, String> {
    let report = loomwave_clap_host::scan(&loomwave_clap_host::standard_search_paths());
    report
        .plugins
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| format!("no installed CLAP instrument has the id {id}"))
}

fn keys_track(project: &Project) -> Result<usize, String> {
    project
        .tracks
        .iter()
        .position(|t| t.instrument == InstrumentKind::Keys)
        .ok_or_else(|| "the demo has no Keys track".to_owned())
}
