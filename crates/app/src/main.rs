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
    match parse_args(&args) {
        Some(Mode::Gui) => run_gui(),
        Some(Mode::Smoke { plugin }) => smoke::run(plugin.as_deref()),
        None => {
            eprintln!("usage: loomwave-app [--smoke [PLUGIN_ID]]");
            ExitCode::from(2)
        }
    }
}

/// What the command line asks for.
#[derive(Debug, PartialEq)]
enum Mode {
    Gui,
    /// Play the demo briefly; with a plugin id, on the Keys track.
    Smoke {
        plugin: Option<String>,
    },
}

fn parse_args(args: &[String]) -> Option<Mode> {
    match args {
        [] => Some(Mode::Gui),
        [flag] if flag == "--smoke" => Some(Mode::Smoke { plugin: None }),
        [flag, id] if flag == "--smoke" && !id.starts_with('-') => Some(Mode::Smoke {
            plugin: Some(id.clone()),
        }),
        _ => None,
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_owned()).collect()
    }

    #[test]
    fn no_arguments_open_the_window() {
        assert_eq!(parse_args(&[]), Some(Mode::Gui));
    }

    #[test]
    fn smoke_alone_plays_the_built_in_demo() {
        assert_eq!(
            parse_args(&args(&["--smoke"])),
            Some(Mode::Smoke { plugin: None })
        );
    }

    #[test]
    fn smoke_with_an_id_plays_that_plugin() {
        assert_eq!(
            parse_args(&args(&["--smoke", "dev.loomwave.test-tone"])),
            Some(Mode::Smoke {
                plugin: Some("dev.loomwave.test-tone".into())
            })
        );
    }

    #[test]
    fn anything_else_is_a_usage_error() {
        assert_eq!(parse_args(&args(&["--smoke", "--x"])), None);
        assert_eq!(parse_args(&args(&["--play"])), None);
        assert_eq!(parse_args(&args(&["--smoke", "a", "b"])), None);
    }
}
