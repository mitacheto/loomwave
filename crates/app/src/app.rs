//! The window: transport bar and clip grid.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText, Vec2};
use loomwave_engine::{
    BEATS_PER_BAR, Command, EngineHandle, MAX_TEMPO, MIN_TEMPO, Pending, Project, Status,
    demo_project,
};

use crate::audio::{self, AudioOutput};
use crate::picker::{self, Choice};
use crate::rack::Rack;
use crate::view_state::{Notice, TempoField};

const TEAL: Color32 = Color32::from_rgb(32, 160, 150);
const AMBER: Color32 = Color32::from_rgb(214, 148, 40);
const IDLE_GREY: Color32 = Color32::from_rgb(66, 70, 78);
const DIM: Color32 = Color32::from_rgb(34, 36, 42);
const ERROR_RED: Color32 = Color32::from_rgb(230, 100, 90);
const CELL_SIZE: Vec2 = Vec2::new(130.0, 34.0);
const REPAINT_EVERY: Duration = Duration::from_millis(16);
const PULSE_HZ: f64 = 1.5;

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Loomwave")
            .with_inner_size([900.0, 540.0])
            .with_min_inner_size([560.0, 360.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Loomwave",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

struct App {
    project: Project,
    audio: Option<(AudioOutput, EngineHandle)>,
    /// Why audio is not running, when it is not.
    audio_error: Option<String>,
    status: Option<Status>,
    tempo: TempoField,
    tempo_in_use: bool,
    notice: Notice,
    /// Built-ins and scanned plugins, for every track's menu.
    choices: Vec<Choice>,
    /// What each track plays now, as its menu shows it.
    selected: Vec<String>,
    rack: Rack,
    /// Plugins the scan could not load; shown until the window closes.
    scan_message: Option<String>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        let project = demo_project();
        let mut app = Self {
            tempo: TempoField::new(project.tempo),
            project,
            audio: None,
            audio_error: None,
            status: None,
            tempo_in_use: false,
            notice: Notice::default(),
            choices: Vec::new(),
            selected: Vec::new(),
            rack: Rack::default(),
            scan_message: None,
        };
        app.scan_plugins();
        app.start_audio();
        app
    }

    /// Lists the CLAP instruments installed in the standard places.
    fn scan_plugins(&mut self) {
        let report = loomwave_clap_host::scan(&loomwave_clap_host::standard_search_paths());
        self.choices = picker::choices(&report.plugins);
        self.scan_message = report.errors.first().map(|first| {
            let others = report.errors.len() - 1;
            let more = if others > 0 {
                format!(" (and {others} more)")
            } else {
                String::new()
            };
            format!("Plugin skipped: {first}{more}")
        });
    }

    fn start_audio(&mut self) {
        // Any old engine is gone with its stream, so its plugins can go too.
        debug_assert!(self.audio.is_none(), "plugins must outlive the engine");
        self.rack.clear();
        self.selected = self
            .project
            .tracks
            .iter()
            .map(|t| picker::builtin_label(t.instrument).to_owned())
            .collect();
        match audio::start(&self.project) {
            Ok(pair) => {
                self.audio = Some(pair);
                self.audio_error = None;
                self.status = None;
            }
            Err(error) => self.audio_error = Some(format!("Audio stopped: {error}")),
        }
    }

    fn send(&mut self, command: Command) {
        let Some((_, handle)) = self.audio.as_mut() else {
            return;
        };
        match handle.send(command) {
            Ok(()) => self.notice.clear(),
            Err(error) => self.notice.show(error.to_string(), Instant::now()),
        }
    }

    fn poll_status(&mut self) {
        let Some((output, handle)) = self.audio.as_mut() else {
            return;
        };
        if let Some(status) = handle.latest_status() {
            self.status = Some(status);
        }
        for problem in self.rack.collect_retired(handle) {
            self.notice.show(problem, Instant::now());
        }
        self.rack.poll();
        if let Some(reason) = output.health.last_error() {
            // Dropping the stream stops it; the user can restart from the top bar.
            self.audio = None;
            self.audio_error = Some(format!("Audio stopped: {reason}"));
        }
    }

    fn is_playing(&self) -> bool {
        self.status.is_some_and(|s| s.playing)
    }

    fn toggle_transport(&mut self) {
        let command = if self.is_playing() {
            Command::Stop
        } else {
            Command::Play
        };
        self.send(command);
    }

    /// Space toggles playback unless a widget has keyboard focus.
    fn space_pressed(ui: &egui::Ui) -> bool {
        ui.ctx().memory(|m| m.focused()).is_none()
            && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Space))
    }

    fn top_bar(&mut self, ui: &mut egui::Ui) {
        let enabled = self.audio.is_some();
        ui.horizontal(|ui| {
            let label = if self.is_playing() { "Stop" } else { "Play" };
            let toggle =
                ui.add_enabled(enabled, egui::Button::new(label).min_size(CELL_SIZE / 2.0));
            if toggle.clicked() || (enabled && Self::space_pressed(ui)) {
                self.toggle_transport();
            }
            self.tempo_control(ui, enabled);
            ui.label(RichText::new(self.position_text()).monospace());
        });
        self.info_line(ui);
    }

    fn tempo_control(&mut self, ui: &mut egui::Ui, enabled: bool) {
        if let Some(status) = self.status {
            self.tempo
                .sync(status.tempo, self.tempo_in_use, Instant::now());
        }
        ui.label("Tempo");
        let drag = egui::DragValue::new(&mut self.tempo.value)
            .range(MIN_TEMPO..=MAX_TEMPO)
            .suffix(" BPM");
        let response = ui.add_enabled(enabled, drag);
        self.tempo_in_use = response.dragged() || response.has_focus();
        if response.changed() {
            self.tempo.sent(Instant::now());
            self.send(Command::SetTempo(self.tempo.value));
        }
    }

    fn position_text(&self) -> String {
        let beat = self.status.map_or(0.0, |s| s.beat);
        let bar = (beat / BEATS_PER_BAR).floor() as u64 + 1;
        let in_bar = (beat % BEATS_PER_BAR).floor() as u64 + 1;
        format!("Bar {bar} \u{b7} Beat {in_bar}")
    }

    fn info_line(&mut self, ui: &mut egui::Ui) {
        let mut restart = false;
        ui.horizontal(|ui| {
            if let Some((output, _)) = &self.audio {
                let text = format!("{} \u{b7} {} Hz", output.device_name, output.sample_rate);
                ui.label(RichText::new(text).weak());
            }
            if let Some(error) = &self.audio_error {
                ui.colored_label(ERROR_RED, error);
                restart = ui.button("Restart audio").clicked();
            }
            if let Some(text) = self.notice.text(Instant::now()) {
                ui.colored_label(ERROR_RED, text);
            }
            if let Some(text) = &self.scan_message {
                ui.label(RichText::new(text).weak());
            }
        });
        if restart {
            self.start_audio();
        }
    }

    fn grid(&mut self, ui: &mut egui::Ui) {
        let enabled = self.audio.is_some();
        let rows = self.project.slot_count();
        let pulse = pulse_amount(ui.input(|i| i.time));
        let mut commands = Vec::new();
        let mut picks = Vec::new();
        ui.add_enabled_ui(enabled, |ui| {
            egui::Grid::new("clips").spacing([8.0, 8.0]).show(ui, |ui| {
                self.header_row(ui);
                self.instrument_row(ui, &mut picks);
                for row in 0..rows {
                    self.clip_row(ui, row, pulse, &mut commands);
                }
                self.stop_row(ui, &mut commands);
            });
        });
        for command in commands {
            self.send(command);
        }
        for (track, choice) in picks {
            self.pick_instrument(track, &choice);
        }
    }

    /// One menu per track to choose what it plays.
    fn instrument_row(&self, ui: &mut egui::Ui, picks: &mut Vec<(usize, Choice)>) {
        for (track, current) in self.selected.iter().enumerate() {
            egui::ComboBox::from_id_salt(("instrument", track))
                .selected_text(current)
                .width(CELL_SIZE.x)
                .show_ui(ui, |ui| {
                    for choice in &self.choices {
                        let label = choice.label();
                        if ui.selectable_label(&label == current, label).clicked() {
                            picks.push((track, choice.clone()));
                        }
                    }
                });
        }
        ui.end_row();
    }

    fn pick_instrument(&mut self, track: usize, choice: &Choice) {
        let Some((output, handle)) = self.audio.as_mut() else {
            return;
        };
        let sample_rate = f64::from(output.sample_rate);
        match self.rack.choose(handle, track, choice, sample_rate) {
            Ok(()) => {
                if let Some(slot) = self.selected.get_mut(track) {
                    *slot = choice.label();
                }
                self.notice.clear();
            }
            Err(message) => self.notice.show(message, Instant::now()),
        }
    }

    fn header_row(&self, ui: &mut egui::Ui) {
        for track in &self.project.tracks {
            ui.label(RichText::new(&track.name).strong());
        }
        ui.end_row();
    }

    fn clip_row(&self, ui: &mut egui::Ui, row: usize, pulse: f32, out: &mut Vec<Command>) {
        for (index, track) in self.project.tracks.iter().enumerate() {
            let clip = track.slots.get(row).and_then(Option::as_ref);
            let state = self.status.map(|s| s.tracks[index]).unwrap_or_default();
            let (fill, text) = match clip {
                None => (DIM, String::new()),
                Some(_) if state.playing == Some(row) => (TEAL, clip_name(clip)),
                Some(_) if state.pending == Pending::Clip(row) => {
                    (mix(IDLE_GREY, AMBER, 0.55 + 0.45 * pulse), clip_name(clip))
                }
                Some(_) => (IDLE_GREY, clip_name(clip)),
            };
            let button = egui::Button::new(text).fill(fill).min_size(CELL_SIZE);
            if ui.add(button).clicked() {
                out.push(match clip {
                    Some(_) => Command::Launch {
                        track: index,
                        slot: row,
                    },
                    None => Command::StopTrack(index),
                });
            }
        }
        if ui.button(format!("Row {} \u{25b6}", row + 1)).clicked() {
            out.push(Command::LaunchScene(row));
        }
        ui.end_row();
    }

    fn stop_row(&self, ui: &mut egui::Ui, out: &mut Vec<Command>) {
        for index in 0..self.project.tracks.len() {
            let stopping = self
                .status
                .is_some_and(|s| s.tracks[index].pending == Pending::Stop);
            let fill = if stopping { AMBER } else { DIM };
            let button = egui::Button::new("Stop").fill(fill).min_size(CELL_SIZE);
            if ui.add(button).clicked() {
                out.push(Command::StopTrack(index));
            }
        }
        ui.end_row();
    }
}

fn clip_name(clip: Option<&loomwave_engine::ClipDef>) -> String {
    clip.map(|c| c.name.clone()).unwrap_or_default()
}

/// 0.0 to 1.0, rising and falling smoothly with time.
fn pulse_amount(time: f64) -> f32 {
    (0.5 + 0.5 * (time * PULSE_HZ * std::f64::consts::TAU).sin()) as f32
}

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let channel = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t) as u8;
    Color32::from_rgb(
        channel(a.r(), b.r()),
        channel(a.g(), b.g()),
        channel(a.b(), b.b()),
    )
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.poll_status();
        egui::Panel::top("top_bar").show(ui, |ui| self.top_bar(ui));
        egui::CentralPanel::default().show(ui, |ui| self.grid(ui));
        ui.ctx().request_repaint_after(REPAINT_EVERY);
    }

    fn on_exit(&mut self) {
        if let Some((output, mut handle)) = self.audio.take() {
            audio::shutdown(output, &mut handle);
        }
        self.rack.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pulse_stays_between_zero_and_one() {
        for step in 0..200 {
            let p = pulse_amount(f64::from(step) * 0.037);
            assert!((0.0..=1.0).contains(&p));
        }
    }

    #[test]
    fn mix_blends_endpoints() {
        assert_eq!(mix(IDLE_GREY, AMBER, 0.0), IDLE_GREY);
        assert_eq!(mix(IDLE_GREY, AMBER, 1.0), AMBER);
    }
}
