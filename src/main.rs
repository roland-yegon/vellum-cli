//! Vellum command-line entry point.

use std::{
    env,
    ffi::{OsStr, OsString},
    io,
    path::PathBuf,
    process::ExitCode,
    time::Duration,
};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CliAction {
    Help,
    Version,
    Run,
}

#[derive(Debug, PartialEq, Eq)]
struct CliOptions {
    action: CliAction,
    config_path: Option<PathBuf>,
    file_path: Option<PathBuf>,
}

fn same_arg(arg: &OsStr, flag: &str) -> bool {
    arg == OsStr::new(flag)
}

fn looks_like_option(arg: &OsStr) -> bool {
    arg.as_encoded_bytes().first() == Some(&b'-') && arg != OsStr::new("-")
}

fn parse_args<I>(args: I) -> Result<CliOptions>
where
    I: IntoIterator<Item = OsString>,
{
    let mut config_path = None;
    let mut file_path = None;
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if same_arg(&arg, "-h") || same_arg(&arg, "--help") {
            return Ok(CliOptions {
                action: CliAction::Help,
                config_path,
                file_path,
            });
        }
        if same_arg(&arg, "-V") || same_arg(&arg, "--version") {
            return Ok(CliOptions {
                action: CliAction::Version,
                config_path,
                file_path,
            });
        }
        if same_arg(&arg, "--config") {
            let value = args.next().context("--config requires a path")?;
            config_path = Some(PathBuf::from(value));
            continue;
        }
        if looks_like_option(&arg) {
            bail!("unknown option '{}' (try --help)", arg.to_string_lossy());
        }
        if file_path.is_some() {
            bail!("only one file may be opened at a time");
        }
        // Preserve the original OsString; lossy conversion is only for messages.
        file_path = Some(PathBuf::from(arg));
    }
    Ok(CliOptions {
        action: CliAction::Run,
        config_path,
        file_path,
    })
}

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
    let options = parse_args(env::args_os().skip(1))?;
    match options.action {
        CliAction::Help => {
            print!("{HELP}");
            return Ok(());
        }
        CliAction::Version => {
            println!("Vellum {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        CliAction::Run => {}
    }

    let _ = log::set_logger(&LOGGER);
    log::set_max_level(
        if env::var_os("VELLUM_DEBUG").is_some_and(|value| !value.is_empty()) {
            LevelFilter::Trace
        } else {
            LevelFilter::Error
        },
    );

    let config =
        config::load(options.config_path.as_deref()).context("cannot load configuration")?;
    let default_ending = config.default_ending();
    let buffer = match options.file_path.as_deref() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_flags_and_positional_paths() {
        let options = parse_args([
            OsString::from("--config"),
            OsString::from("v.toml"),
            OsString::from("notes.txt"),
        ])
        .unwrap();
        assert_eq!(options.action, CliAction::Run);
        assert_eq!(options.config_path, Some(PathBuf::from("v.toml")));
        assert_eq!(options.file_path, Some(PathBuf::from("notes.txt")));

        assert_eq!(
            parse_args([OsString::from("--version")]).unwrap().action,
            CliAction::Version
        );
        assert_eq!(
            parse_args([OsString::from("-h")]).unwrap().action,
            CliAction::Help
        );
        assert!(parse_args([OsString::from("--bogus")]).is_err());
        assert!(parse_args([OsString::from("--config")]).is_err());
        assert!(parse_args([OsString::from("a"), OsString::from("b")]).is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn keeps_non_utf8_filenames_on_linux() {
        use std::{
            ffi::OsString,
            fs,
            os::unix::ffi::{OsStrExt, OsStringExt},
        };

        let dir = env::temp_dir().join(format!("vellum-cli-path-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let raw_name = b"vellum-\xff-name.txt";
        let expected = dir.join(OsString::from_vec(raw_name.to_vec()));
        let expected_arg = expected.clone().into_os_string();
        fs::write(&expected, "raw path").unwrap();

        let options = parse_args([
            OsString::from("--config"),
            OsString::from(dir.join("config.toml")),
            expected_arg.clone(),
        ])
        .unwrap();
        assert_eq!(options.action, CliAction::Run);
        assert_eq!(options.config_path, Some(dir.join("config.toml")));
        let file_path = options.file_path.unwrap();
        assert_eq!(file_path.as_os_str().as_bytes(), expected_arg.as_bytes());

        let buffer = vellum::file::read(&file_path).unwrap();
        assert_eq!(buffer.text(), "raw path");
        assert_eq!(buffer.path(), Some(file_path.as_path()));

        fs::remove_dir_all(&dir).unwrap();
    }
}
