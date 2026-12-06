//! Data directory resolution and the Windows owner-only warning (ADR-0011).
//! Follows the OS conventions of the `directories` crate without depending on it: the paths are
//! derived from environment variables and nothing is created here.
use std::path::{Path, PathBuf};

const APP_DIR: &str = "SpiceConex";

/// Environment values the resolver reads, injected so tests need no real environment.
#[derive(Debug, Clone, Default)]
pub struct DirEnv {
    pub local_app_data: Option<PathBuf>,
    pub xdg_data_home: Option<PathBuf>,
    pub home: Option<PathBuf>,
    pub user_profile: Option<PathBuf>,
}

impl DirEnv {
    pub fn from_process() -> Self {
        let var = |k: &str| {
            std::env::var_os(k)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        Self {
            local_app_data: var("LOCALAPPDATA"),
            xdg_data_home: var("XDG_DATA_HOME"),
            home: var("HOME"),
            user_profile: var("USERPROFILE"),
        }
    }
}

/// Which operating system convention to follow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    MacOs,
    Linux,
}

impl Os {
    pub const fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }
}

/// The per-user data directory (settings, favourites, audit, logs live under it).
/// `None` when the environment gives no absolute base: the caller must not guess a path.
pub fn data_dir(os: Os, env: &DirEnv) -> Option<PathBuf> {
    let base = match os {
        Os::Windows => env.local_app_data.clone()?,
        Os::MacOs => env
            .home
            .as_ref()?
            .join("Library")
            .join("Application Support"),
        Os::Linux => env
            .xdg_data_home
            .clone()
            .or_else(|| env.home.as_ref().map(|h| h.join(".local").join("share")))?,
    };
    Some(base.join(APP_DIR))
}

/// ADR-0011: on Windows the store cannot set an owner-only ACL itself. It relies on the default
/// ACL of the user profile. Returns a warning when the data directory is outside the profile.
pub fn owner_only_warning(os: Os, data_dir: &Path, env: &DirEnv) -> Option<String> {
    if os != Os::Windows {
        return None;
    }
    let inside = env
        .user_profile
        .as_ref()
        .is_some_and(|p| lower(data_dir).starts_with(&lower(p)));
    if inside {
        None
    } else {
        Some(
            "The data directory is not under the user profile, so its access list may allow \
             other users. Move it or check it with icacls (see ADR-0011)."
                .to_owned(),
        )
    }
}

fn lower(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> DirEnv {
        DirEnv {
            local_app_data: Some(PathBuf::from("C:/Users/ann/AppData/Local")),
            xdg_data_home: None,
            home: Some(PathBuf::from("/home/ann")),
            user_profile: Some(PathBuf::from("C:/Users/ann")),
        }
    }

    #[test]
    fn data_dir_per_os() {
        let e = env();
        assert_eq!(
            data_dir(Os::Windows, &e),
            Some(PathBuf::from("C:/Users/ann/AppData/Local/SpiceConex"))
        );
        assert_eq!(
            data_dir(Os::MacOs, &e),
            Some(PathBuf::from(
                "/home/ann/Library/Application Support/SpiceConex"
            ))
        );
        assert_eq!(
            data_dir(Os::Linux, &e),
            Some(PathBuf::from("/home/ann/.local/share/SpiceConex"))
        );
        let xdg = DirEnv {
            xdg_data_home: Some(PathBuf::from("/data")),
            ..e
        };
        assert_eq!(
            data_dir(Os::Linux, &xdg),
            Some(PathBuf::from("/data/SpiceConex"))
        );
    }

    #[test]
    fn no_base_means_no_directory() {
        let none = DirEnv::default();
        for os in [Os::Windows, Os::MacOs, Os::Linux] {
            assert_eq!(data_dir(os, &none), None);
        }
    }

    #[test]
    fn windows_warns_outside_the_profile_only() {
        let e = env();
        let inside = data_dir(Os::Windows, &e).unwrap_or_default();
        assert_eq!(owner_only_warning(Os::Windows, &inside, &e), None);
        let outside = PathBuf::from("D:/shared/SpiceConex");
        assert!(owner_only_warning(Os::Windows, &outside, &e).is_some());
        let no_profile = DirEnv::default();
        assert!(owner_only_warning(Os::Windows, &inside, &no_profile).is_some());
        assert_eq!(owner_only_warning(Os::Linux, &outside, &e), None);
    }
}
