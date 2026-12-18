//! Implementation of `lugterm doctor`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::VERSION;
use crate::config::paths::LugtermPaths;

/// Result of a single doctor check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    /// The check passed.
    Ok,
    /// The check passed with a non-fatal observation.
    Warn,
    /// The check failed and requires attention.
    Fail,
}

impl CheckStatus {
    /// Severity ordering used to aggregate the overall report status.
    const fn severity(self) -> u8 {
        match self {
            Self::Ok => 0,
            Self::Warn => 1,
            Self::Fail => 2,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// One diagnostic check in a [`DoctorReport`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Check {
    /// Stable check name (for example `config_dir`).
    pub name: String,
    /// Check result.
    pub status: CheckStatus,
    /// Human-readable detail.
    pub detail: String,
}

impl Check {
    /// Creates a new check.
    pub fn new(name: impl Into<String>, status: CheckStatus, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            status,
            detail: detail.into(),
        }
    }
}

/// CLI overrides applied to doctor's checks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DoctorOptions {
    /// `--socket` override for the control endpoint.
    pub socket_override: Option<PathBuf>,
    /// `--config` override for the configuration file.
    pub config_override: Option<PathBuf>,
}

/// Aggregated result of `lugterm doctor`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DoctorReport {
    /// Lugterm version.
    pub version: String,
    /// Overall status derived from the checks.
    pub status: CheckStatus,
    /// Individual checks in display order.
    pub checks: Vec<Check>,
}

impl DoctorReport {
    /// Runs all environment checks.
    pub fn run() -> Self {
        Self::run_with_options(&DoctorOptions::default())
    }

    /// Runs environment checks with explicit CLI overrides.
    pub fn run_with_options(options: &DoctorOptions) -> Self {
        let mut checks = Vec::new();

        checks.push(Check::new(
            "version",
            CheckStatus::Ok,
            format!(
                "lugterm {VERSION} (plugin API {})",
                lugterm_sdk::API_VERSION
            ),
        ));

        let mut socket_path = options.socket_override.clone();
        match LugtermPaths::resolve() {
            Ok(mut paths) => {
                if let Some(socket) = &socket_path {
                    paths.override_socket(socket.clone());
                }
                socket_path = Some(paths.socket_path().to_path_buf());
                checks.push(check_directory("config_dir", paths.config_dir()));
                checks.push(check_directory("data_dir", paths.data_dir()));
                checks.push(check_directory("cache_dir", paths.cache_dir()));
                checks.push(check_directory("state_dir", paths.state_dir()));
            }
            Err(err) => {
                checks.push(Check::new("paths", CheckStatus::Fail, err.to_string()));
            }
        }
        if let Some(config) = &options.config_override {
            checks.push(check_config_file(config));
        }
        if let Some(socket) = &socket_path {
            checks.push(check_socket(socket));
        }

        checks.push(check_terminal());
        Self::from_checks(checks)
    }

    /// Builds a report from pre-computed checks, deriving the overall status.
    pub fn from_checks(checks: Vec<Check>) -> Self {
        let status = checks
            .iter()
            .map(|check| check.status)
            .max_by_key(|status| status.severity())
            .unwrap_or(CheckStatus::Ok);
        Self {
            version: VERSION.to_owned(),
            status,
            checks,
        }
    }

    /// Returns `true` when at least one check failed.
    pub fn has_failures(&self) -> bool {
        self.status == CheckStatus::Fail
    }

    /// Renders the report as human-readable text without ANSI styling.
    pub fn render_human(&self) -> String {
        self.render_human_with_color(false)
    }

    /// Renders the report as human-readable text, optionally with ANSI colors.
    pub fn render_human_with_color(&self, color: bool) -> String {
        let mut out = String::new();
        for check in &self.checks {
            let _ = writeln!(
                out,
                "{} {}: {}",
                status_badge(check.status, color),
                check.name,
                check.detail
            );
        }
        let _ = writeln!(
            out,
            "overall: {} (lugterm {})",
            status_badge(self.status, color),
            self.version
        );
        out
    }

    /// Renders the report as JSON.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Renders the report as JSON Lines, one check per line.
    ///
    /// Each line is an envelope object with `schema_version`, `ok`, and
    /// `data`, where `data` is the check and `ok` is `false` only for a failed
    /// check.
    pub fn to_jsonl(&self) -> Result<String, serde_json::Error> {
        let mut out = String::new();
        for check in &self.checks {
            let line = serde_json::json!({
                "schema_version": 1,
                "ok": check.status != CheckStatus::Fail,
                "data": check,
            });
            out.push_str(&serde_json::to_string(&line)?);
            out.push('\n');
        }
        Ok(out)
    }
}

fn status_badge(status: CheckStatus, color: bool) -> String {
    let plain = format!("[{}]", status.label());
    if !color {
        return plain;
    }
    let code = match status {
        CheckStatus::Ok => "32",
        CheckStatus::Warn => "33",
        CheckStatus::Fail => "31",
    };
    format!("\x1b[{code}m{plain}\x1b[0m")
}

fn check_config_file(path: &Path) -> Check {
    if !path.exists() {
        return Check::new(
            "config_file",
            CheckStatus::Warn,
            format!(
                "{} does not exist yet (configuration loading is not implemented)",
                path.display()
            ),
        );
    }
    match fs::metadata(path) {
        Ok(meta) if meta.is_dir() => Check::new(
            "config_file",
            CheckStatus::Fail,
            format!("{} is a directory, expected a file", path.display()),
        ),
        Ok(_) => match fs::File::open(path) {
            Ok(_) => Check::new(
                "config_file",
                CheckStatus::Ok,
                format!("{} exists and is readable", path.display()),
            ),
            Err(err) => Check::new(
                "config_file",
                CheckStatus::Fail,
                format!("cannot read {}: {err}", path.display()),
            ),
        },
        Err(err) => Check::new(
            "config_file",
            CheckStatus::Fail,
            format!("cannot inspect {}: {err}", path.display()),
        ),
    }
}

fn check_directory(name: &str, dir: &Path) -> Check {
    if dir.exists() {
        match fs::metadata(dir) {
            Ok(meta) if !meta.is_dir() => Check::new(
                name,
                CheckStatus::Fail,
                format!("{} exists but is not a directory", dir.display()),
            ),
            Ok(meta) if meta.permissions().readonly() => Check::new(
                name,
                CheckStatus::Warn,
                format!("{} exists but is read-only", dir.display()),
            ),
            Ok(_) => Check::new(name, CheckStatus::Ok, format!("{} exists", dir.display())),
            Err(err) => Check::new(
                name,
                CheckStatus::Fail,
                format!("cannot inspect {}: {err}", dir.display()),
            ),
        }
    } else {
        match nearest_existing_ancestor(dir) {
            Some(ancestor) if is_readonly(ancestor) => Check::new(
                name,
                CheckStatus::Warn,
                format!(
                    "{} does not exist yet and {} is read-only",
                    dir.display(),
                    ancestor.display()
                ),
            ),
            _ => Check::new(
                name,
                CheckStatus::Ok,
                format!(
                    "{} does not exist yet (will be created on demand)",
                    dir.display()
                ),
            ),
        }
    }
}

fn nearest_existing_ancestor(path: &Path) -> Option<&Path> {
    path.ancestors().find(|candidate| candidate.exists())
}

fn is_readonly(path: &Path) -> bool {
    fs::metadata(path)
        .map(|meta| meta.permissions().readonly())
        .unwrap_or(false)
}

fn check_socket(path: &Path) -> Check {
    if !path.exists() {
        return Check::new(
            "socket",
            CheckStatus::Warn,
            format!(
                "no server socket at {} (server not running)",
                path.display()
            ),
        );
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::FileTypeExt as _;
        match fs::metadata(path) {
            Ok(meta) if meta.file_type().is_socket() => Check::new(
                "socket",
                CheckStatus::Ok,
                format!("server socket found at {}", path.display()),
            ),
            Ok(_) => Check::new(
                "socket",
                CheckStatus::Fail,
                format!("{} exists but is not a socket", path.display()),
            ),
            Err(err) => Check::new(
                "socket",
                CheckStatus::Fail,
                format!("cannot inspect {}: {err}", path.display()),
            ),
        }
    }

    #[cfg(not(unix))]
    {
        Check::new(
            "socket",
            CheckStatus::Ok,
            format!("control endpoint found at {}", path.display()),
        )
    }
}

fn check_terminal() -> Check {
    let term = std::env::var("TERM").ok().filter(|value| !value.is_empty());
    let colorterm = std::env::var("COLORTERM")
        .ok()
        .filter(|value| !value.is_empty());
    let program = std::env::var("TERM_PROGRAM")
        .ok()
        .filter(|value| !value.is_empty());

    let mut parts = Vec::new();
    if let Some(term) = &term {
        parts.push(format!("TERM={term}"));
    }
    if let Some(colorterm) = &colorterm {
        parts.push(format!("COLORTERM={colorterm}"));
    }
    if let Some(program) = &program {
        parts.push(format!("TERM_PROGRAM={program}"));
    }

    match term {
        Some(_) => Check::new("terminal", CheckStatus::Ok, parts.join(", ")),
        None => Check::new(
            "terminal",
            CheckStatus::Warn,
            "TERM is not set; interactive terminal features may be limited",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overall_status_uses_highest_severity() {
        let report = DoctorReport::from_checks(vec![
            Check::new("a", CheckStatus::Ok, "fine"),
            Check::new("b", CheckStatus::Warn, "meh"),
            Check::new("c", CheckStatus::Ok, "fine"),
        ]);
        assert_eq!(report.status, CheckStatus::Warn);
        assert!(!report.has_failures());

        let failing = DoctorReport::from_checks(vec![
            Check::new("a", CheckStatus::Warn, "meh"),
            Check::new("b", CheckStatus::Fail, "broken"),
        ]);
        assert_eq!(failing.status, CheckStatus::Fail);
        assert!(failing.has_failures());
    }

    #[test]
    fn empty_report_is_ok() {
        let report = DoctorReport::from_checks(Vec::new());
        assert_eq!(report.status, CheckStatus::Ok);
    }

    #[test]
    fn human_rendering_lists_each_check_and_overall() {
        let report = DoctorReport::from_checks(vec![
            Check::new("version", CheckStatus::Ok, "lugterm 0.1.0"),
            Check::new("socket", CheckStatus::Warn, "not running"),
        ]);
        let text = report.render_human();
        assert!(text.contains("[ok] version: lugterm 0.1.0"));
        assert!(text.contains("[warn] socket: not running"));
        assert!(text.contains("overall: [warn]"));
    }

    #[test]
    fn json_contains_version_status_and_checks() {
        let report =
            DoctorReport::from_checks(vec![Check::new("version", CheckStatus::Ok, "0.1.0")]);
        let value: serde_json::Value = serde_json::from_str(&report.to_json().unwrap()).unwrap();
        assert_eq!(value["version"], VERSION);
        assert_eq!(value["status"], "ok");
        assert_eq!(value["checks"][0]["name"], "version");
        assert_eq!(value["checks"][0]["status"], "ok");
    }

    #[test]
    fn existing_file_where_directory_is_expected_fails() {
        let unique = std::env::temp_dir().join(format!(
            "lugterm-doctor-file-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        fs::write(&unique, b"not a directory").unwrap();
        let check = check_directory("config_dir", &unique);
        let _ = fs::remove_file(&unique);
        assert_eq!(check.status, CheckStatus::Fail);
        assert!(check.detail.contains("not a directory"));
    }

    #[test]
    fn missing_directory_reports_ok_when_parent_is_usable() {
        let unique = std::env::temp_dir().join(format!(
            "lugterm-doctor-missing-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |duration| duration.as_nanos())
        ));
        let check = check_directory("config_dir", &unique);
        assert_eq!(check.status, CheckStatus::Ok);
        assert!(check.detail.contains("does not exist yet"));
    }

    #[test]
    fn socket_and_config_overrides_are_reported() {
        let options = DoctorOptions {
            socket_override: Some(PathBuf::from("/nonexistent/lugterm.sock")),
            config_override: Some(PathBuf::from("/nonexistent/config.kdl")),
        };
        let report = DoctorReport::run_with_options(&options);
        let socket = report.checks.iter().find(|c| c.name == "socket").unwrap();
        assert!(socket.detail.contains("/nonexistent/lugterm.sock"));
        let config = report
            .checks
            .iter()
            .find(|c| c.name == "config_file")
            .unwrap();
        assert_eq!(config.status, CheckStatus::Warn);
        assert!(config.detail.contains("/nonexistent/config.kdl"));
    }

    #[test]
    fn config_file_check_fails_for_directory() {
        let dir = std::env::temp_dir();
        let check = check_config_file(&dir);
        assert_eq!(check.status, CheckStatus::Fail);
    }

    #[test]
    fn colored_rendering_adds_ansi_when_requested() {
        let report = DoctorReport::from_checks(vec![Check::new("version", CheckStatus::Ok, "ok")]);
        assert!(!report.render_human_with_color(false).contains('\x1b'));
        assert!(report.render_human_with_color(true).contains('\x1b'));
        assert!(report.render_human_with_color(true).contains("[ok]"));
    }

    #[test]
    fn jsonl_emits_one_envelope_per_check() {
        let report = DoctorReport::from_checks(vec![
            Check::new("a", CheckStatus::Ok, "fine"),
            Check::new("b", CheckStatus::Fail, "broken"),
        ]);
        let jsonl = report.to_jsonl().unwrap();
        let lines: Vec<&str> = jsonl.lines().collect();
        assert_eq!(lines.len(), 2);
        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        let second: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(first["schema_version"], 1);
        assert_eq!(first["ok"], true);
        assert_eq!(first["data"]["name"], "a");
        assert_eq!(second["ok"], false);
        assert_eq!(second["data"]["status"], "fail");
    }
}
