use directories::BaseDirs;
use ersatzrs_core::scheduling::ScriptedScheduleCommand;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Legacy Docker/runtime environment variable for the startup database URL.
pub const DATABASE_URL_ENV_VAR: &str = "DATABASE_URL";
/// Repository configuration environment variable for the startup database URL.
pub const ERSATZRS_DATABASE_URL_ENV_VAR: &str = "ErsatzRS_DATABASE__URL";
/// Uppercase variant commonly exported by shells and orchestrators.
pub const ERSATZRS_DATABASE_URL_ENV_VAR_UPPER: &str = "ERSATZRS_DATABASE__URL";

/// Plex discovery includes shared servers only after an explicit opt-in.
pub(crate) fn allow_shared_plex_servers() -> bool {
    allow_shared_plex_servers_from(environment_variable)
}

fn allow_shared_plex_servers_from(read: impl Fn(&str) -> Option<OsString>) -> bool {
    read("ERS_ALLOW_SHARED_PLEX_SERVERS")
        .as_deref()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|value| {
            let value = value.trim();
            value == "1" || value.eq_ignore_ascii_case("true")
        })
}

/// Optional directory containing the ErsatzTV Next channel executable.
/// Preserves the upstream runtime override without a developer-specific path.
#[must_use]
pub fn next_folder() -> Option<PathBuf> {
    environment_variable("ETV_NEXT_FOLDER")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// Read a browser sign-in setting without exposing the process environment.
#[must_use]
pub fn oidc_setting(name: &str) -> Option<OsString> {
    oidc_setting_from(name, environment_variable)
}

fn oidc_setting_from(name: &str, read: impl Fn(&str) -> Option<OsString>) -> Option<OsString> {
    // All-uppercase deployment variables must not silently disable management login
    // on systems with case-sensitive environment names.
    let key = format!("OIDC__{name}");
    read(&key).or_else(|| read(&key.to_ascii_uppercase()))
}

/// Resolve the operator-configured interpreter and trusted Python script.
///
/// # Errors
/// Returns path-free diagnostics suitable for validation and health reports.
pub(crate) fn python_paths(
    command: &ScriptedScheduleCommand,
) -> Result<(PathBuf, PathBuf), &'static str> {
    let root = environment_variable("ERSATZRS_PYTHON_SCHEDULES")
        .ok_or("Set ERSATZRS_PYTHON_SCHEDULES to enable Python schedules")?;
    let interpreter = environment_variable("ERSATZRS_PYTHON")
        .ok_or("Set ERSATZRS_PYTHON to the absolute interpreter path")?;
    command.python_paths_in(Path::new(&root), Path::new(&interpreter))
}

/// Check a schedule before saving it in the admin editor.
///
/// # Errors
/// Reports a missing file or an unavailable Python runtime configuration.
pub fn validate_scripted_schedule(command: &ScriptedScheduleCommand) -> Result<(), &'static str> {
    if command.is_python() {
        python_paths(command).map(|_| ())
    } else if Path::new(&command.file).is_file() {
        Ok(())
    } else {
        Err("Scripted schedule does not exist!")
    }
}

/// Startup configuration needed before the database-backed settings table is
/// available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupConfig {
    pub database_url: Option<OsString>,
    pub home_dir: Option<PathBuf>,
}

impl StartupConfig {
    /// Load startup configuration from the repository configuration boundary.
    #[must_use]
    pub fn load() -> Self {
        Self {
            database_url: startup_database_url(),
            home_dir: BaseDirs::new().map(|base_dirs| base_dirs.home_dir().to_path_buf()),
        }
    }
}

#[must_use]
pub fn startup_database_url_from_vars(
    variables: impl IntoIterator<Item = (&'static str, Option<OsString>)>,
) -> Option<OsString> {
    variables
        .into_iter()
        .find_map(|(_key, value)| value.filter(|value| !value.is_empty()))
}

fn startup_database_url() -> Option<OsString> {
    startup_database_url_from_vars([
        (
            ERSATZRS_DATABASE_URL_ENV_VAR,
            environment_variable(ERSATZRS_DATABASE_URL_ENV_VAR),
        ),
        (
            ERSATZRS_DATABASE_URL_ENV_VAR_UPPER,
            environment_variable(ERSATZRS_DATABASE_URL_ENV_VAR_UPPER),
        ),
        (
            DATABASE_URL_ENV_VAR,
            environment_variable(DATABASE_URL_ENV_VAR),
        ),
    ])
}

/// Read one process environment value through the startup/configuration
/// boundary. Callers remain responsible for parsing and redacting it.
#[must_use]
#[allow(clippy::disallowed_methods)]
pub(crate) fn environment_variable(key: &str) -> Option<OsString> {
    std::env::var_os(key)
}

#[cfg(test)]
mod tests {
    use super::{
        startup_database_url_from_vars, DATABASE_URL_ENV_VAR, ERSATZRS_DATABASE_URL_ENV_VAR,
        ERSATZRS_DATABASE_URL_ENV_VAR_UPPER,
    };
    use std::ffi::OsString;

    #[test]
    fn shared_plex_servers_require_an_explicit_ers_opt_in() {
        use super::allow_shared_plex_servers_from;
        let enabled = |value: &str| {
            allow_shared_plex_servers_from(|key| {
                (key == "ERS_ALLOW_SHARED_PLEX_SERVERS").then(|| OsString::from(value))
            })
        };
        for value in ["true", " TrUe ", "1"] {
            assert!(enabled(value));
        }
        for value in ["", "  ", "false", "0", "invalid"] {
            assert!(!enabled(value));
        }
        assert!(!allow_shared_plex_servers_from(|_| None));
        assert!(!allow_shared_plex_servers_from(|key| {
            (key == "ETV_ALLOW_SHARED_PLEX_SERVERS").then(|| OsString::from("1"))
        }));
    }

    #[test]
    fn oidc_uppercase_deployment_keys_enable_the_same_config_as_mixed_case() {
        for name in [
            "Authority",
            "ClientId",
            "ClientSecret",
            "PublicOrigin",
            "LogoutUri",
        ] {
            let key = format!("OIDC__{name}");
            let value = super::oidc_setting_from(name, |k| {
                (k == key.to_ascii_uppercase()).then(|| OsString::from("set"))
            });
            assert_eq!(value, Some(OsString::from("set")));
            let value = super::oidc_setting_from(name, |k| Some(OsString::from(k)));
            assert_eq!(value, Some(OsString::from(key)));
        }
    }

    #[test]
    fn startup_database_url_prefers_repository_key() {
        let resolved = startup_database_url_from_vars([
            (
                ERSATZRS_DATABASE_URL_ENV_VAR,
                Some(OsString::from("sqlite:/config.db")),
            ),
            (
                ERSATZRS_DATABASE_URL_ENV_VAR_UPPER,
                Some(OsString::from("sqlite:/upper.db")),
            ),
            (
                DATABASE_URL_ENV_VAR,
                Some(OsString::from("sqlite:/docker.db")),
            ),
        ]);

        assert_eq!(resolved, Some(OsString::from("sqlite:/config.db")));
    }

    #[test]
    fn startup_database_url_keeps_docker_legacy_fallback() {
        let resolved = startup_database_url_from_vars([
            (ERSATZRS_DATABASE_URL_ENV_VAR, None),
            (ERSATZRS_DATABASE_URL_ENV_VAR_UPPER, None),
            (
                DATABASE_URL_ENV_VAR,
                Some(OsString::from("sqlite:///data/.ersatzrs/ErsatzRS.db")),
            ),
        ]);

        assert_eq!(
            resolved,
            Some(OsString::from("sqlite:///data/.ersatzrs/ErsatzRS.db"))
        );
    }

    #[test]
    fn startup_database_url_ignores_empty_values() {
        let resolved = startup_database_url_from_vars([
            (ERSATZRS_DATABASE_URL_ENV_VAR, Some(OsString::new())),
            (
                ERSATZRS_DATABASE_URL_ENV_VAR_UPPER,
                Some(OsString::from("sqlite:/upper.db")),
            ),
            (
                DATABASE_URL_ENV_VAR,
                Some(OsString::from("sqlite:/docker.db")),
            ),
        ]);

        assert_eq!(resolved, Some(OsString::from("sqlite:/upper.db")));
    }
}
