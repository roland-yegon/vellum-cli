//! Vellum command-line entry point.

use std::{env, io, path::PathBuf, process::ExitCode, time::Duration};

use anyhow::{Context, Result, bail};
use log::{LevelFilter, Metadata, Record};
use vellum::{
    app::App,
    config,
    editor::Buffer,
    file::{self, FileError},
    terminal::{self, InputEvent, Terminal, events, rendering::Renderer, signals},
};

const HELP: &str = "\
Vellum - a modal terminal text editor

Usage: vellum [OPTIONS] [FILE]

Arguments:
  FILE                    File to open (created on first save if absent)

Options:
  --config <PATH>         Use a specific configuration file
  -h, --help              Print help
  -V, --version           Print version

Configuration is read from ~/.config/vellum/config.toml (or
$XDG_CONFIG_HOME/vellum/config.toml) when present.
";

struct StderrLogger;

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Error
            || env::var_os("VELLUM_DEBUG").is_some_and(|value| !value.is_empty())
    }

    fn log(&self, record: &Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("vellum [{}]: {}", record.level(), record.args());
        }
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("vellum: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let mut config_path: Option<PathBuf> = None;
    let mut file_path: Option<PathBuf> = None;
    let mut args = env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_string_lossy().as_ref() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("Vellum {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--config" => {
                let value = args.next().context("--config requires a path")?;
                config_path = Some(PathBuf::from(value));
            }
            value if value.starts_with('-') && value != "-" => {
                bail!("unknown option '{value}' (try --help)");
            }
            value => {
                if file_path.is_some() {
                    bail!("only one file may be opened at a time");
                }
                file_path = Some(PathBuf::from(value));
            }
        }
    }

    let _ = log::set_logger(&LOGGER);
    log::set_max_level(
        if env::var_os("VELLUM_DEBUG").is_some_and(|value| !value.is_empty()) {
            LevelFilter::Trace
        } else {
            LevelFilter::Error
        },
    );

    let config = config::load(config_path.as_deref()).context("cannot load configuration")?;
    let default_ending = config.default_ending();
    let buffer = match file_path.as_deref() {
        Some(path) => match file::read(path) {
            Ok(buffer) => buffer,
            Err(FileError::Read { source, .. }) if source.kind() == io::ErrorKind::NotFound => {
                Buffer::new()
                    .with_default_ending(default_ending)
                    .with_path(path)
            }
            Err(error) => return Err(error.into()),
        },
        None => Buffer::new().with_default_ending(default_ending),
    };

    terminal::install_panic_hook();
    signals::install().context("cannot install signal handlers")?;
    let terminal = Terminal::new().context("cannot initialise the terminal")?;
    let mut terminal = terminal;
    let mut app = App::new(config, buffer);
    let mut renderer = Renderer::new();
    renderer.draw(&mut app)?;

    while !app.should_quit() {
        match events::poll(Duration::from_millis(100))? {
            Some(InputEvent::Key(key)) => app.handle_key(key),
            Some(InputEvent::Paste(text)) => app.handle_paste(&text),
            Some(InputEvent::Resize) => {}
            Some(InputEvent::Shutdown) => app.request_quit(),
            None => {}
        }
        if let Some(text) = app.take_clipboard_request() {
            terminal.copy_to_clipboard(&text)?;
        }
        if !app.should_quit() {
            renderer.draw(&mut app)?;
        }
    }
    Ok(())
}
