//! Loomwave: a clip-launching DAW with its own built-in sounds.

mod app;
mod audio;
mod picker;
mod rack;
mod smoke;
mod view_state;

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [] => run_gui(),
        [flag] if flag == "--smoke" => smoke::run(),
        _ => {
            eprintln!("usage: loomwave-app [--smoke]");
            ExitCode::from(2)
        }
    }
}

fn run_gui() -> ExitCode {
    match app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("loomwave: could not open the window: {error}");
            ExitCode::FAILURE
        }
    }
}
