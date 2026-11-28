//! TOML configuration with sensible defaults.

pub mod theme;

use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::editor::LineEnding;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("cannot read config {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("cannot parse config {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("invalid configuration: {0}")]
    Validation(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Width of a tab stop, used for display and expansion.
    pub tab_width: usize,
    pub line_numbers: bool,
    pub syntax_highlighting: bool,
    pub theme: String,
    /// Maximum number of undo steps retained.
    pub history_limit: usize,
    pub search: SearchConfig,
    pub editing: EditingConfig,
    pub file: FileConfig,
    /// Action name -> key sequence, e.g. `save = "<C-s>"`.
    pub keymap: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SearchConfig {
    pub ignore_case: bool,
    pub wrap: bool,
    pub highlight: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct EditingConfig {
    pub expand_tabs: bool,
    pub auto_indent: bool,
    pub auto_close_pairs: bool,
    /// `lf`, `crlf` or `none`; only used for newly created files.
    pub default_line_ending: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FileConfig {
    pub atomic_save: bool,
    pub backup_on_save: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tab_width: 4,
            line_numbers: true,
            syntax_highlighting: true,
            theme: "dark".to_owned(),
            history_limit: 1000,
            search: SearchConfig::default(),
            editing: EditingConfig::default(),
            file: FileConfig::default(),
            keymap: BTreeMap::new(),
        }
    }
}

impl Default for SearchConfig {
    fn default() -> Self {
        Self {
            ignore_case: false,
            wrap: true,
            highlight: true,
        }
    }
}

impl Default for EditingConfig {
    fn default() -> Self {
        Self {
            expand_tabs: false,
            auto_indent: true,
            auto_close_pairs: true,
            default_line_ending: "lf".to_owned(),
        }
    }
}

impl Default for FileConfig {
    fn default() -> Self {
        Self {
            atomic_save: true,
            backup_on_save: false,
        }
    }
}

impl Config {
    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(1..=16).contains(&self.tab_width) {
            return Err(ConfigError::Validation(format!(
                "tab_width must be between 1 and 16 (got {})",
                self.tab_width
            )));
        }
        if self.history_limit == 0 {
            return Err(ConfigError::Validation(
                "history_limit must be at least 1".to_owned(),
            ));
        }
        if theme::builtin(&self.theme).is_none() {
            return Err(ConfigError::Validation(format!(
                "unknown theme '{}' (available: {})",
                self.theme,
                theme::THEME_NAMES.join(", ")
            )));
        }
        if LineEnding::parse(&self.editing.default_line_ending).is_none() {
            return Err(ConfigError::Validation(format!(
                "editing.default_line_ending must be lf, crlf or none (got '{}')",
                self.editing.default_line_ending
            )));
        }
        for (action, key) in &self.keymap {
            if key.is_empty() {
                return Err(ConfigError::Validation(format!(
                    "keymap entry '{action}' has an empty key"
                )));
            }
        }
        Ok(())
    }

    pub fn theme(&self) -> theme::Theme {
        theme::builtin(&self.theme).unwrap_or_else(theme::dark)
    }

    pub fn default_ending(&self) -> LineEnding {
        LineEnding::parse(&self.editing.default_line_ending).unwrap_or(LineEnding::Lf)
    }
}

/// Configuration directory following the XDG base directory specification.
pub fn config_dir() -> PathBuf {
    if let Some(dir) = env::var_os("XDG_CONFIG_HOME") {
        if !dir.is_empty() {
            let dir = PathBuf::from(dir);
            if dir.is_absolute() {
                return dir.join("vellum");
            }
        }
    }
    if let Some(home) = env::var_os("HOME") {
        let home = PathBuf::from(home);
        if home.is_absolute() {
            return home.join(".config").join("vellum");
        }
    }
    PathBuf::from(".vellum")
}

pub fn default_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Loads configuration from `path`, or the XDG default when `path` is `None`.
/// A missing file returns defaults; a malformed file is reported to the user.
pub fn load(path: Option<&Path>) -> Result<Config, ConfigError> {
    let path = path.map_or_else(default_path, Path::to_path_buf);
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(source) if source.kind() == io::ErrorKind::NotFound => {
            return Ok(Config::default());
        }
        Err(source) => {
            return Err(ConfigError::Read { path, source });
        }
    };
    let config: Config = toml::from_str(&contents).map_err(|source| ConfigError::Parse {
        path: path.clone(),
        source,
    })?;
    config.validate()?;
    Ok(config)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ffi::{OsStr, OsString},
        sync::{
            Mutex,
            atomic::{AtomicUsize, Ordering},
        },
    };

    static DIR_COUNTER: AtomicUsize = AtomicUsize::new(0);
    static ENV_LOCK: Mutex<()> = Mutex::new(());

    struct EnvGuard {
        key: &'static str,
        previous: Option<OsString>,
    }

    impl EnvGuard {
        fn set(key: &'static str, value: &OsStr) -> Self {
            let previous = env::var_os(key);
            unsafe { env::set_var(key, value) };
            Self { key, previous }
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            unsafe {
                match &self.previous {
                    Some(value) => env::set_var(self.key, value),
                    None => env::remove_var(self.key),
                }
            }
        }
    }

    fn test_dir() -> PathBuf {
        let sequence = DIR_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = env::temp_dir().join(format!(
            "vellum-config-test-{}-{sequence}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn defaults_are_valid() {
        Config::default().validate().unwrap();
    }

    #[test]
    fn invalid_values_are_rejected() {
        let config = Config {
            tab_width: 0,
            ..Config::default()
        };
        assert!(config.validate().is_err());
        let config = Config {
            theme: "neon".to_owned(),
            ..Config::default()
        };
        assert!(config.validate().is_err());
    }

    #[test]
    fn parses_a_real_config_file() {
        let dir = test_dir();
        let path = dir.join("config.toml");
        fs::write(
            &path,
            "tab_width = 2\nline_numbers = false\ntheme = \"ansi\"\n[search]\nignore_case = true\n[editing]\nauto_close_pairs = false\nauto_indent = false\nexpand_tabs = true\n",
        )
        .unwrap();
        let config = load(Some(&path)).unwrap();
        assert_eq!(config.tab_width, 2);
        assert!(!config.line_numbers);
        assert!(config.search.ignore_case);
        assert!(!config.editing.auto_close_pairs);
        assert!(!config.editing.auto_indent);
        assert!(config.editing.expand_tabs);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_config_file_uses_defaults() {
        let dir = test_dir();
        let config = load(Some(&dir.join("missing.toml"))).unwrap();
        assert_eq!(config, Config::default());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn malformed_config_reports_a_parse_error() {
        let dir = test_dir();
        let path = dir.join("invalid.toml");
        fs::write(&path, "tab_width = ").unwrap();
        assert!(matches!(load(Some(&path)), Err(ConfigError::Parse { .. })));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn invalid_config_reports_a_validation_error() {
        let dir = test_dir();
        let path = dir.join("invalid.toml");
        fs::write(&path, "tab_width = 0\n").unwrap();
        assert!(matches!(load(Some(&path)), Err(ConfigError::Validation(_))));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn filesystem_errors_are_not_treated_as_missing() {
        let dir = test_dir();
        let result = load(Some(&dir));
        assert!(matches!(result, Err(ConfigError::Read { .. })));
        fs::remove_dir_all(&dir).ok();
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_config_reports_a_read_error() {
        use std::os::unix::fs::PermissionsExt;

        let dir = test_dir();
        let path = dir.join("private.toml");
        fs::write(&path, "tab_width = 2\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();

        if fs::read(&path).is_ok() {
            eprintln!("skipping unreadable-config test: process can read mode 000 files");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
            fs::remove_dir_all(&dir).ok();
            return;
        }

        assert!(matches!(load(Some(&path)), Err(ConfigError::Read { .. })));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn relative_config_environment_paths_are_ignored() {
        let _lock = ENV_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let dir = test_dir();
        let home = dir.join("home");
        let xdg = dir.join("xdg");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&xdg).unwrap();

        let _xdg_relative = EnvGuard::set("XDG_CONFIG_HOME", OsStr::new("relative/dir"));
        let _home_absolute = EnvGuard::set("HOME", home.as_os_str());
        assert_eq!(config_dir(), home.join(".config").join("vellum"));

        let _xdg_absolute = EnvGuard::set("XDG_CONFIG_HOME", xdg.as_os_str());
        let _home_relative = EnvGuard::set("HOME", OsStr::new("relative/home"));
        assert_eq!(config_dir(), xdg.join("vellum"));

        let _both_relative = EnvGuard::set("XDG_CONFIG_HOME", OsStr::new("relative/config"));
        assert_eq!(config_dir(), PathBuf::from(".vellum"));

        fs::remove_dir_all(&dir).ok();
    }
}
