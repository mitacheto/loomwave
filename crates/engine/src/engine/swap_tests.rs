//! Swapping a track's instrument while audio runs.

use std::any::Any;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;
use crate::command::MAX_BLOCK;
use crate::demo::demo_project;
use crate::event::{NoteAction, TimedEvent};
use crate::external::{ExternalInstrument, RETIRED_CAPACITY, SWAP_CAPACITY};
use crate::instrument::InstrumentKind;

const SR: f64 = 48_000.0;
/// One beat at the demo's 122 BPM, in frames, rounded up.
const BEAT: u64 = 23_607;

/// Frames and actions a fake instrument heard.
type Heard = Arc<Mutex<Vec<(u64, NoteAction)>>>;

/// Records what it hears, plays a constant, and counts its own drops.
struct Fake {
    id: usize,
    frames: u64,
    heard: Heard,
    stopped: bool,
    drops: Arc<AtomicUsize>,
}

impl Fake {
    fn new(id: usize) -> (Box<Self>, Heard, Arc<AtomicUsize>) {
        let heard = Arc::new(Mutex::new(Vec::new()));
        let drops = Arc::new(AtomicUsize::new(0));
        let fake = Self {
            id,
            frames: 0,
            heard: Arc::clone(&heard),
            stopped: false,
            drops: Arc::clone(&drops),
        };
        (Box::new(fake), heard, drops)
    }
}

impl ExternalInstrument for Fake {
    fn process(&mut self, events: &[TimedEvent], left: &mut [f32], right: &mut [f32]) {
        let mut heard = self.heard.lock().unwrap();
        for e in events {
            heard.push((self.frames + e.offset as u64, e.action));
        }
        left.fill(0.1);
        right.fill(-0.1);
        self.frames += left.len() as u64;
    }

    fn stop(&mut self) {
        self.stopped = true;
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any + Send> {
        self
    }
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.drops.fetch_add(1, Ordering::SeqCst);
    }
}

fn demo() -> (Engine, EngineHandle) {
    create(&demo_project(), SR).unwrap()
}

fn run(engine: &mut Engine, frames: usize, block: usize) -> Vec<f32> {
    let mut out = vec![0.0; 2 * frames];
    for chunk in out.chunks_mut(2 * block) {
        engine.process(chunk, 2);
    }
    out
}

fn retired_fake(handle: &mut EngineHandle) -> Box<Fake> {
    let retired = handle
        .take_retired()
        .expect("an external instrument was retired");
    retired.into_any().downcast::<Fake>().expect("it is a Fake")
}

#[test]
fn an_external_instrument_hears_notes_at_exact_frames() {
    let (mut engine, mut handle) = demo();
    let (fake, heard, _) = Fake::new(1);
    handle.set_external(1, fake).ok().unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    run(&mut engine, 2 * BEAT as usize, 333);
    let heard = heard.lock().unwrap();
    let on_frames: Vec<u64> = heard
        .iter()
        .filter(|(_, a)| matches!(a, NoteAction::On { .. }))
        .map(|(f, _)| *f)
        .collect();
    let logged: Vec<u64> = engine
        .note_log
        .iter()
        .filter(|l| l.track == 1 && matches!(l.event.kind, crate::clip::EventKind::NoteOn { .. }))
        .map(|l| l.frame)
        .collect();
    assert!(!on_frames.is_empty());
    assert_eq!(
        on_frames, logged,
        "the plugin hears what the scheduler fired"
    );
}

#[test]
fn external_output_reaches_both_channels_separately() {
    let (mut engine, mut handle) = demo();
    for track in 0..handle.track_count() {
        handle.set_external(track, Fake::new(track).0).ok().unwrap();
    }
    let out = run(&mut engine, 4096, 512);
    let last = &out[out.len() - 2..];
    assert!(
        last[0] > 0.05 && last[1] < -0.05,
        "left {} right {}",
        last[0],
        last[1]
    );
}

#[test]
fn the_old_instrument_is_stopped_and_returned_not_dropped() {
    let (mut engine, mut handle) = demo();
    let (first, _, first_drops) = Fake::new(1);
    handle.set_external(0, first).ok().unwrap();
    run(&mut engine, 64, 64);
    assert!(
        handle.take_retired().is_none(),
        "the built-in is not handed back"
    );
    handle.set_external(0, Fake::new(2).0).ok().unwrap();
    run(&mut engine, 64, 64);
    assert_eq!(
        first_drops.load(Ordering::SeqCst),
        0,
        "not dropped on the audio thread"
    );
    let old = retired_fake(&mut handle);
    assert_eq!(old.id, 1);
    assert!(old.stopped);
    drop(old);
    assert_eq!(first_drops.load(Ordering::SeqCst), 1);
}

#[test]
fn a_swap_waits_while_the_retired_ring_is_full() {
    let (mut engine, mut handle) = demo();
    for id in 0..RETIRED_CAPACITY {
        handle.set_external(0, Fake::new(id).0).ok().unwrap();
        run(&mut engine, 64, 64);
    }
    // The ring now holds the built-in and fakes 0..14; fake 15 is playing.
    let (late, heard, _) = Fake::new(99);
    handle.set_external(0, late).ok().unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    run(&mut engine, 4096, 512);
    assert!(heard.lock().unwrap().is_empty(), "the swap is held back");
    let mut ids = Vec::new();
    while let Some(old) = handle.take_retired() {
        ids.push(old.into_any().downcast::<Fake>().unwrap().id);
    }
    assert_eq!(ids, (0..RETIRED_CAPACITY - 1).collect::<Vec<_>>());
    run(&mut engine, 4096, 512);
    assert_eq!(retired_fake(&mut handle).id, RETIRED_CAPACITY - 1);
    assert!(
        !heard.lock().unwrap().is_empty(),
        "the held swap went through"
    );
}

#[test]
fn swaps_are_checked_before_they_are_queued() {
    let (_engine, mut handle) = demo();
    let rejected = handle.set_external(42, Fake::new(7).0).unwrap_err();
    assert_eq!(rejected.reason, SendError::NoSuchTrack(42));
    assert_eq!(
        rejected
            .instrument
            .into_any()
            .downcast::<Fake>()
            .unwrap()
            .id,
        7
    );
    for id in 0..SWAP_CAPACITY {
        handle.set_external(0, Fake::new(id).0).ok().unwrap();
    }
    let full = handle.set_external(0, Fake::new(100).0).unwrap_err();
    assert_eq!(full.reason, SendError::QueueFull);
    assert_eq!(
        handle.set_builtin(0, InstrumentKind::Keys),
        Err(SendError::QueueFull)
    );
}

#[test]
fn a_track_can_go_back_to_a_built_in() {
    let (mut engine, mut handle) = demo();
    handle.set_external(0, Fake::new(1).0).ok().unwrap();
    run(&mut engine, 64, 64);
    handle.set_builtin(0, InstrumentKind::Drums).unwrap();
    handle.send(Command::LaunchScene(0)).unwrap();
    let out = run(&mut engine, 8192, 512);
    assert_eq!(retired_fake(&mut handle).id, 1);
    assert!(out.iter().any(|s| s.abs() > 1e-3));
    assert!(
        out.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]),
        "only built-ins play"
    );
}

#[test]
fn blocks_handed_to_an_external_never_exceed_max_block() {
    struct Sizes(Arc<Mutex<Vec<usize>>>);
    impl ExternalInstrument for Sizes {
        fn process(&mut self, _: &[TimedEvent], left: &mut [f32], _: &mut [f32]) {
            self.0.lock().unwrap().push(left.len());
        }
        fn stop(&mut self) {}
        fn into_any(self: Box<Self>) -> Box<dyn Any + Send> {
            self
        }
    }
    let (mut engine, mut handle) = demo();
    let sizes = Arc::new(Mutex::new(Vec::new()));
    handle
        .set_external(0, Box::new(Sizes(Arc::clone(&sizes))))
        .ok()
        .unwrap();
    run(&mut engine, 3000, 3000);
    assert_eq!(
        *sizes.lock().unwrap(),
        vec![MAX_BLOCK, MAX_BLOCK, 3000 - 2 * MAX_BLOCK]
    );
}
