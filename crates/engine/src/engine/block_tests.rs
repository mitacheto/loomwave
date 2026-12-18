//! Block-based rendering: output must not depend on how the device slices time.

use super::*;
use crate::command::MAX_BLOCK;
use crate::demo::demo_project;

const SR: f64 = 48_000.0;
/// Two bars of the demo at 122 BPM, plus change.
const FRAMES: usize = 192_000;

/// Stereo output of the demo, launched before the first block, in blocks of `block`.
fn demo_stereo(block: usize) -> Vec<f32> {
    let (mut engine, mut handle) = create(&demo_project(), SR).unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    let mut out = vec![0.0f32; 2 * FRAMES];
    for chunk in out.chunks_mut(2 * block) {
        engine.process(chunk, 2);
    }
    out
}

fn max_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

/// Samples of the M1 (per-sample) engine at frames `k * 1999 + 7`, left channel.
const M1_PICKS: [f32; 96] = [
    1.2234382e-3,
    -1.0997244e-2,
    1.1113243e-1,
    6.856696e-2,
    3.6506694e-2,
    2.0051433e-2,
    7.446894e-2,
    8.791178e-3,
    -6.50265e-2,
    -4.3336604e-2,
    1.07790485e-1,
    -4.474343e-2,
    -2.4018224e-1,
    1.4794256e-1,
    4.81399e-2,
    1.5967805e-2,
    -1.0199317e-2,
    -1.3576361e-2,
    -2.0066172e-1,
    9.47396e-2,
    7.4973844e-2,
    -8.1709675e-2,
    -3.0954177e-2,
    7.863797e-3,
    -3.2770094e-1,
    -8.3891764e-2,
    -1.09602876e-1,
    -7.318809e-2,
    1.09960465e-2,
    8.501774e-3,
    -3.924829e-2,
    1.22141026e-1,
    -1.4265966e-1,
    3.1637397e-2,
    1.1712344e-1,
    2.1630913e-2,
    2.7604428e-1,
    -1.0512555e-1,
    -9.993405e-3,
    -5.908166e-3,
    -4.2235274e-3,
    -1.862638e-2,
    -1.4083911e-1,
    -5.7485156e-2,
    -9.529181e-3,
    1.0210018e-1,
    -9.653675e-2,
    2.0451671e-3,
    -2.6167303e-1,
    9.806561e-2,
    3.8467027e-2,
    1.621709e-2,
    2.3704007e-2,
    6.3715354e-3,
    1.2174358e-1,
    1.1993353e-1,
    -1.0398818e-1,
    -4.719391e-2,
    8.74537e-3,
    5.893004e-4,
    9.23331e-2,
    1.0438915e-1,
    7.077928e-2,
    5.5892165e-3,
    -7.066779e-3,
    -3.9439492e-2,
    1.2852201e-1,
    -1.265045e-1,
    1.0457549e-1,
    1.275469e-1,
    5.3232927e-3,
    -5.264744e-2,
    9.232091e-2,
    -8.0442324e-2,
    -3.4283377e-2,
    -1.4845637e-3,
    -2.821557e-2,
    -1.606384e-1,
    -2.1963358e-2,
    7.802378e-3,
    7.3125094e-2,
    -1.20578386e-1,
    1.0616942e-2,
    -3.5746518e-1,
    -1.5860212e-1,
    -4.6063706e-2,
    -4.3031175e-2,
    -1.950096e-2,
    -4.6924106e-4,
    1.4769487e-1,
    1.1109001e-1,
    -1.13674395e-1,
    -2.5158191e-2,
    1.5961256e-2,
    7.861507e-3,
    2.3442416e-1,
];
const M1_ENERGY: f64 = 1.8996608997905616e3;

#[test]
fn output_matches_the_m1_engine() {
    let out = demo_stereo(512);
    for (k, expected) in M1_PICKS.iter().enumerate() {
        let got = out[2 * (k * 1999 + 7)];
        assert!(
            (got - expected).abs() < 1e-5,
            "pick {k}: {got} vs {expected}"
        );
    }
    let energy: f64 = out.iter().step_by(2).map(|s| f64::from(*s).powi(2)).sum();
    assert!(
        (energy - M1_ENERGY).abs() / M1_ENERGY < 1e-5,
        "energy {energy}"
    );
}

#[test]
fn output_is_identical_at_every_block_size() {
    let reference = demo_stereo(1);
    for block in [7, 64, 512, MAX_BLOCK, MAX_BLOCK + 1, 2 * MAX_BLOCK + 333] {
        let diff = max_diff(&reference, &demo_stereo(block));
        assert!(diff < 1e-6, "block {block}: max diff {diff}");
    }
}

#[test]
fn a_buffer_bigger_than_max_block_is_fully_rendered() {
    let (mut engine, mut handle) = create(&demo_project(), SR).unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    let frames = 3 * MAX_BLOCK + 17;
    let mut out = vec![9.0f32; 2 * frames];
    engine.process(&mut out, 2);
    assert_eq!(engine.frame, frames as u64);
    assert!(out.iter().all(|s| s.abs() <= 1.0));
    let tail = &out[2 * (frames - 17)..];
    assert!(
        tail.iter().any(|s| s.abs() > 1e-4),
        "the ragged tail is rendered"
    );
}

#[test]
fn extra_channels_are_silent() {
    let (mut engine, mut handle) = create(&demo_project(), SR).unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    let mut out = vec![9.0f32; 4 * 4000];
    engine.process(&mut out, 4);
    let (frames, rest) = out.as_chunks::<4>();
    assert!(rest.is_empty());
    assert!(
        frames
            .iter()
            .any(|f| f[0].abs() > 1e-3 && f[1].abs() > 1e-3)
    );
    assert!(frames.iter().all(|f| f[2] == 0.0 && f[3] == 0.0));
}

#[test]
fn mono_gets_the_average_of_left_and_right() {
    let stereo = demo_stereo(256);
    let (mut engine, mut handle) = create(&demo_project(), SR).unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    let mut mono = vec![0.0f32; FRAMES];
    for chunk in mono.chunks_mut(256) {
        engine.process(chunk, 1);
    }
    let (pairs, _) = stereo.as_chunks::<2>();
    let averaged: Vec<f32> = pairs.iter().map(|p| 0.5 * (p[0] + p[1])).collect();
    assert!(max_diff(&averaged, &mono) < 1e-6);
}
