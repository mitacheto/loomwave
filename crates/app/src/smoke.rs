//! `--smoke`: plays the demo for a moment and checks the audio path works.

use std::process::ExitCode;
use std::sync::Arc;
use std::thread::sleep;
use std::time::Duration;

use loomwave_engine::{Command, demo_project};

use crate::audio;

const PLAY_TIME: Duration = Duration::from_millis(1500);
const SMOKE_GAIN: f32 = 0.15;

pub fn run() -> ExitCode {
    match check() {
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
