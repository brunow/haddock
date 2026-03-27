//! Runtime path resolution from the process environment.

use std::env;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub(crate) struct RuntimePaths {
    /// Base home directory used for `~` expansion in config values.
    pub(crate) home_dir: PathBuf,
    /// Path to the `haddock` config file.
    pub(crate) config_path: PathBuf,
    /// Directory where launcher scripts are written.
    pub(crate) bin_dir: PathBuf,
    /// Shell snippet containing the generated aliases.
    pub(crate) aliases_path: PathBuf,
    /// Fish shell snippet containing generated functions.
    pub(crate) fish_aliases_path: PathBuf,
    /// Nushell snippet containing generated defs.
    pub(crate) nushell_aliases_path: PathBuf,
}

impl RuntimePaths {
    /// Builds the runtime path set from supported environment overrides.
    pub(crate) fn from_env() -> Result<Self, String> {
        let home_dir = detect_home_dir()?;

        let haddock_home = env::var_os("HADDOCK_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home_dir.join(".haddock"));

        let config_path = env::var_os("HADDOCK_CONFIG")
            .map(PathBuf::from)
            .unwrap_or_else(|| haddock_home.join("config.toml"));

        let bin_dir = env::var_os("HADDOCK_BIN_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| haddock_home.join("bin"));

        let aliases_path = env::var_os("HADDOCK_ALIASES_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| haddock_home.join("aliases.sh"));

        let fish_aliases_path = env::var_os("HADDOCK_FISH_ALIASES_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| haddock_home.join("aliases.fish"));

        let nushell_aliases_path = env::var_os("HADDOCK_NUSHELL_ALIASES_FILE")
            .map(PathBuf::from)
            .unwrap_or_else(|| haddock_home.join("aliases.nu"));

        Ok(Self {
            home_dir,
            config_path,
            bin_dir,
            aliases_path,
            fish_aliases_path,
            nushell_aliases_path,
        })
    }
}

/// Resolves the current user's home directory from common environment
/// variables.
fn detect_home_dir() -> Result<PathBuf, String> {
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| "could not determine the home directory".to_string())
}
