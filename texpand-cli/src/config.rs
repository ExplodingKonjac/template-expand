use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;

#[derive(Deserialize, Default)]
pub struct TexpandConfig {
    #[serde(default)]
    pub include_paths: Vec<String>,
    #[serde(default)]
    pub default_compress: bool,
}

impl TexpandConfig {
    pub fn load(path: Option<&Path>) -> Result<Self> {
        let config_path = match path {
            Some(p) => p.to_path_buf(),
            None => default_config_path(),
        };

        if !config_path.exists() {
            return Ok(Self::default());
        }

        let content = std::fs::read_to_string(&config_path)
            .with_context(|| format!("failed to read config '{}'", config_path.display()))?;

        toml::from_str(&content)
            .with_context(|| format!("failed to parse config '{}'", config_path.display()))
    }
}

fn default_config_path() -> PathBuf {
    if let Ok(xdg_home) = std::env::var("XDG_CONFIG_HOME") {
        PathBuf::from(xdg_home).join("texpand.toml")
    } else {
        let home = home_dir();
        if home.as_os_str().is_empty() {
            "texpand.toml".into()
        } else {
            home.join(".config").join("texpand.toml")
        }
    }
}

/// The user's home directory: `HOME` on Unix, falling back to `USERPROFILE`
/// on Windows (where `HOME` is usually unset).
fn home_dir() -> PathBuf {
    std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

/// Expand a leading `~` (or `~/...`) to the user's home directory. Paths that
/// do not start with `~` are returned unchanged.
pub(crate) fn expand_tilde(path: &str) -> PathBuf {
    let rest = match path {
        "~" => Some(""),
        _ => path.strip_prefix("~/"),
    };

    let Some(rest) = rest else {
        return PathBuf::from(path);
    };

    let home = home_dir();
    if home.as_os_str().is_empty() {
        return PathBuf::from(path);
    }
    home.join(rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    /// Serializes tests that mutate process-global environment variables.
    static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// Saves an environment variable on construction and restores it on drop.
    struct EnvVar {
        key: &'static str,
        value: Option<OsString>,
    }

    impl EnvVar {
        fn save(key: &'static str) -> Self {
            Self {
                key,
                value: std::env::var_os(key),
            }
        }
    }

    impl Drop for EnvVar {
        fn drop(&mut self) {
            match &self.value {
                Some(v) => unsafe { std::env::set_var(self.key, v) },
                None => unsafe { std::env::remove_var(self.key) },
            }
        }
    }

    fn clear(key: &'static str) {
        unsafe { std::env::remove_var(key) }
    }

    fn set(key: &'static str, value: &str) {
        unsafe { std::env::set_var(key, value) }
    }

    #[test]
    fn default_config_path_uses_xdg_config_home() {
        let _guard = ENV_LOCK.lock().unwrap();
        let _xdg = EnvVar::save("XDG_CONFIG_HOME");
        let _home = EnvVar::save("HOME");
        let _up = EnvVar::save("USERPROFILE");

        set("XDG_CONFIG_HOME", "/custom/xdg");
        clear("HOME");
        clear("USERPROFILE");

        assert_eq!(
            default_config_path(),
            PathBuf::from("/custom/xdg").join("texpand.toml")
        );
    }

    #[test]
    fn default_config_path_uses_home() {
        let _guard = ENV_LOCK.lock().unwrap();
        let _xdg = EnvVar::save("XDG_CONFIG_HOME");
        let _home = EnvVar::save("HOME");
        let _up = EnvVar::save("USERPROFILE");

        clear("XDG_CONFIG_HOME");
        set("HOME", "/home/tester");
        clear("USERPROFILE");

        assert_eq!(
            default_config_path(),
            PathBuf::from("/home/tester")
                .join(".config")
                .join("texpand.toml")
        );
    }

    #[test]
    fn default_config_path_falls_back_to_userprofile() {
        let _guard = ENV_LOCK.lock().unwrap();
        let _xdg = EnvVar::save("XDG_CONFIG_HOME");
        let _home = EnvVar::save("HOME");
        let _up = EnvVar::save("USERPROFILE");

        clear("XDG_CONFIG_HOME");
        clear("HOME");
        set("USERPROFILE", "C:\\Users\\tester");

        assert_eq!(
            default_config_path(),
            PathBuf::from("C:\\Users\\tester")
                .join(".config")
                .join("texpand.toml")
        );
    }

    #[test]
    fn default_config_path_falls_back_to_cwd() {
        let _guard = ENV_LOCK.lock().unwrap();
        let _xdg = EnvVar::save("XDG_CONFIG_HOME");
        let _home = EnvVar::save("HOME");
        let _up = EnvVar::save("USERPROFILE");

        clear("XDG_CONFIG_HOME");
        clear("HOME");
        clear("USERPROFILE");

        assert_eq!(default_config_path(), PathBuf::from("texpand.toml"));
    }

    #[test]
    fn expand_tilde_uses_home() {
        let _guard = ENV_LOCK.lock().unwrap();
        let _home = EnvVar::save("HOME");
        let _up = EnvVar::save("USERPROFILE");

        set("HOME", "/home/tester");
        clear("USERPROFILE");

        assert_eq!(
            expand_tilde("~/algo/cpp_lib"),
            PathBuf::from("/home/tester").join("algo/cpp_lib")
        );
        assert_eq!(expand_tilde("~"), PathBuf::from("/home/tester"));
        assert_eq!(expand_tilde("./templates"), PathBuf::from("./templates"));
        assert_eq!(expand_tilde("/abs/path"), PathBuf::from("/abs/path"));
    }

    #[test]
    fn expand_tilde_falls_back_to_userprofile() {
        let _guard = ENV_LOCK.lock().unwrap();
        let _home = EnvVar::save("HOME");
        let _up = EnvVar::save("USERPROFILE");

        clear("HOME");
        set("USERPROFILE", "C:\\Users\\tester");

        assert_eq!(
            expand_tilde("~/lib"),
            PathBuf::from("C:\\Users\\tester").join("lib")
        );
    }
}
