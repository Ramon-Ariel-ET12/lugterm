//! Resolution of configuration, cache, data, state, and socket paths.
//!
//! Paths follow the XDG Base Directory specification where available and can
//! be overridden with `LUGTERM_*` environment variables. Resolution reads the
//! environment through an injected lookup function so tests are deterministic
//! and no global state is mutated.

use std::fmt;
use std::path::{Path, PathBuf};

/// Error returned when required environment variables are missing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathError {
    /// Neither `HOME` nor a platform equivalent was set.
    MissingHome,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingHome => {
                f.write_str("cannot determine home directory: set HOME (or USERPROFILE on Windows)")
            }
        }
    }
}

impl std::error::Error for PathError {}

/// Resolved filesystem locations used by Lugterm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LugtermPaths {
    config_dir: PathBuf,
    data_dir: PathBuf,
    cache_dir: PathBuf,
    state_dir: PathBuf,
    runtime_dir: PathBuf,
    socket_path: PathBuf,
}

impl LugtermPaths {
    /// Resolves paths from the process environment.
    pub fn resolve() -> Result<Self, PathError> {
        Self::resolve_with(|key| std::env::var(key).ok())
    }

    /// Resolves paths using `lookup` as the environment source.
    ///
    /// Empty variable values are treated as unset, matching XDG conventions.
    /// `LUGTERM_*_DIR` overrides take precedence over the corresponding XDG
    /// variable, which takes precedence over the home-directory default.
    pub fn resolve_with<F>(lookup: F) -> Result<Self, PathError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let get = |key: &str| lookup(key).filter(|value| !value.is_empty());

        let home = get("HOME").or_else(|| get("USERPROFILE"));
        let home = home.ok_or(PathError::MissingHome)?;
        let home = PathBuf::from(home);

        let config_dir = override_or_xdg(
            &get,
            "LUGTERM_CONFIG_DIR",
            "XDG_CONFIG_HOME",
            &home,
            ".config",
        );
        let data_dir = override_or_xdg(
            &get,
            "LUGTERM_DATA_DIR",
            "XDG_DATA_HOME",
            &home,
            ".local/share",
        );
        let cache_dir =
            override_or_xdg(&get, "LUGTERM_CACHE_DIR", "XDG_CACHE_HOME", &home, ".cache");
        let state_dir = override_or_xdg(
            &get,
            "LUGTERM_STATE_DIR",
            "XDG_STATE_HOME",
            &home,
            ".local/state",
        );

        let runtime_dir = get("LUGTERM_RUNTIME_DIR")
            .or_else(|| get("XDG_RUNTIME_DIR"))
            .map(PathBuf::from)
            .map(|dir| dir.join("lugterm"))
            .unwrap_or_else(|| state_dir.clone());

        let socket_path = get("LUGTERM_SOCKET")
            .map(PathBuf::from)
            .unwrap_or_else(|| default_socket_path(&runtime_dir));

        Ok(Self {
            config_dir,
            data_dir,
            cache_dir,
            state_dir,
            runtime_dir,
            socket_path,
        })
    }

    /// Directory for the main configuration file and modular imports.
    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    /// Directory for persistent data such as session snapshots.
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    /// Directory for disposable caches.
    pub fn cache_dir(&self) -> &Path {
        &self.cache_dir
    }

    /// Directory for runtime state and logs.
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// Directory holding the control socket (or pipe namespace).
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    /// Path of the client/server control socket.
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Overrides the resolved control socket path.
    pub fn override_socket(&mut self, path: impl Into<PathBuf>) {
        self.socket_path = path.into();
    }
}

fn override_or_xdg<F>(
    get: &F,
    override_key: &str,
    xdg_key: &str,
    home: &Path,
    fallback: &str,
) -> PathBuf
where
    F: Fn(&str) -> Option<String>,
{
    get(override_key)
        .map(PathBuf::from)
        .or_else(|| {
            get(xdg_key)
                .map(PathBuf::from)
                .map(|base| base.join("lugterm"))
        })
        .unwrap_or_else(|| home.join(fallback).join("lugterm"))
}

#[cfg(unix)]
fn default_socket_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("lugterm.sock")
}

#[cfg(windows)]
fn default_socket_path(_runtime_dir: &Path) -> PathBuf {
    PathBuf::from(r"\\.\pipe\lugterm")
}

#[cfg(not(any(unix, windows)))]
fn default_socket_path(runtime_dir: &Path) -> PathBuf {
    runtime_dir.join("lugterm.sock")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn paths_from(pairs: &[(&str, &str)]) -> Result<LugtermPaths, PathError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        LugtermPaths::resolve_with(|key| map.get(key).cloned())
    }

    #[test]
    fn falls_back_to_xdg_defaults_under_home() {
        let paths = paths_from(&[("HOME", "/home/ada")]).unwrap();
        assert_eq!(paths.config_dir(), Path::new("/home/ada/.config/lugterm"));
        assert_eq!(
            paths.data_dir(),
            Path::new("/home/ada/.local/share/lugterm")
        );
        assert_eq!(paths.cache_dir(), Path::new("/home/ada/.cache/lugterm"));
        assert_eq!(
            paths.state_dir(),
            Path::new("/home/ada/.local/state/lugterm")
        );
        assert_eq!(
            paths.runtime_dir(),
            Path::new("/home/ada/.local/state/lugterm")
        );
    }

    #[test]
    fn xdg_variables_are_used_when_set() {
        let paths = paths_from(&[
            ("HOME", "/home/ada"),
            ("XDG_CONFIG_HOME", "/xdg/config"),
            ("XDG_DATA_HOME", "/xdg/data"),
            ("XDG_CACHE_HOME", "/xdg/cache"),
            ("XDG_STATE_HOME", "/xdg/state"),
            ("XDG_RUNTIME_DIR", "/run/user/1000"),
        ])
        .unwrap();
        assert_eq!(paths.config_dir(), Path::new("/xdg/config/lugterm"));
        assert_eq!(paths.data_dir(), Path::new("/xdg/data/lugterm"));
        assert_eq!(paths.cache_dir(), Path::new("/xdg/cache/lugterm"));
        assert_eq!(paths.state_dir(), Path::new("/xdg/state/lugterm"));
        assert_eq!(paths.runtime_dir(), Path::new("/run/user/1000/lugterm"));
    }

    #[test]
    fn lugterm_overrides_take_precedence() {
        let paths = paths_from(&[
            ("HOME", "/home/ada"),
            ("XDG_CONFIG_HOME", "/xdg/config"),
            ("LUGTERM_CONFIG_DIR", "/custom/config"),
            ("LUGTERM_SOCKET", "/custom/sock"),
        ])
        .unwrap();
        assert_eq!(paths.config_dir(), Path::new("/custom/config"));
        assert_eq!(paths.socket_path(), Path::new("/custom/sock"));
    }

    #[test]
    fn empty_values_are_treated_as_unset() {
        let paths = paths_from(&[("HOME", "/home/ada"), ("LUGTERM_CONFIG_DIR", "")]).unwrap();
        assert_eq!(paths.config_dir(), Path::new("/home/ada/.config/lugterm"));
    }

    #[test]
    fn missing_home_is_an_error() {
        assert_eq!(paths_from(&[]), Err(PathError::MissingHome));
    }

    #[test]
    fn socket_override_replaces_resolved_path() {
        let mut paths = paths_from(&[("HOME", "/home/ada")]).unwrap();
        let before = paths.socket_path().to_path_buf();
        paths.override_socket("/custom/server.sock");
        assert_ne!(paths.socket_path(), before);
        assert_eq!(paths.socket_path(), Path::new("/custom/server.sock"));
    }

    #[test]
    fn userprofile_is_accepted_as_home_fallback() {
        let paths = paths_from(&[("USERPROFILE", r"C:\Users\ada")]).unwrap();
        assert!(paths.config_dir().ends_with("lugterm"));
    }

    #[cfg(unix)]
    #[test]
    fn default_socket_lives_under_runtime_dir() {
        let paths =
            paths_from(&[("HOME", "/home/ada"), ("XDG_RUNTIME_DIR", "/run/user/1000")]).unwrap();
        assert_eq!(
            paths.socket_path(),
            Path::new("/run/user/1000/lugterm/lugterm.sock")
        );
    }

    #[cfg(unix)]
    #[test]
    fn runtime_dir_falls_back_to_state_dir() {
        let paths = paths_from(&[("HOME", "/home/ada")]).unwrap();
        assert_eq!(
            paths.socket_path(),
            Path::new("/home/ada/.local/state/lugterm/lugterm.sock")
        );
    }
}
