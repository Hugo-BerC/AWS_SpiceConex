//! `favourites.toml`: named tunnel definitions per profile and region (docs/10 section 8).
//! Holds no credentials. Every entry is rebuilt through `TunnelSpec::new` on load, so a hand-edited
//! file cannot smuggle an invalid port or host into the app.
use crate::fsutil::atomic_write;
use core::domain::region::Region;
use core::domain::tunnel::{LocalPort, TunnelMode, TunnelSpec};
use core::domain::validate::{check_favourite_capacity, validate_favourite_name};
use core::error::AppError;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u32 = 1;

/// One saved tunnel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Favourite {
    pub profile: String,
    pub region: String,
    pub name: String,
    pub spec: TunnelSpec,
}

/// On-disk shape. Only these keys are ever written.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    profile: String,
    region: String,
    name: String,
    node_id: String,
    mode: String,
    remote_host: Option<String>,
    remote_port: u16,
    local_port: Option<u16>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    schema_version: u32,
    #[serde(default)]
    favourite: Vec<Entry>,
}

pub struct FileFavouritesStore {
    path: PathBuf,
}

fn to_entry(f: &Favourite) -> Entry {
    Entry {
        profile: f.profile.clone(),
        region: f.region.clone(),
        name: f.name.clone(),
        node_id: f.spec.node_id().to_owned(),
        mode: match f.spec.mode() {
            TunnelMode::Port => "port",
            TunnelMode::RemoteHost => "remote_host",
        }
        .to_owned(),
        remote_host: f.spec.remote_host().map(str::to_owned),
        remote_port: f.spec.remote_port(),
        local_port: match f.spec.local_port() {
            LocalPort::Auto => None,
            LocalPort::Fixed(p) => Some(p),
        },
    }
}

fn from_entry(e: Entry) -> Result<Favourite, AppError> {
    let mode = match e.mode.as_str() {
        "port" => TunnelMode::Port,
        "remote_host" => TunnelMode::RemoteHost,
        _ => {
            return Err(AppError::store(
                "favourites file has an unknown tunnel mode",
            ))
        }
    };
    Region::parse(&e.region)?;
    let spec = TunnelSpec::new(
        &e.node_id,
        mode,
        e.remote_host.as_deref(),
        u32::from(e.remote_port),
        e.local_port.map(u32::from),
    )?;
    Ok(Favourite {
        profile: e.profile,
        region: e.region,
        name: validate_favourite_name(&e.name)?,
        spec,
    })
}

impl FileFavouritesStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// All favourites. A missing file is an empty list. An invalid file is an error, never silently
    /// dropped.
    pub fn load(&self) -> Result<Vec<Favourite>, AppError> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(AppError::store(&format!("cannot read favourites: {e}"))),
        };
        let file: File = toml::from_str(&text)
            .map_err(|e| AppError::store(&format!("invalid favourites file: {e}")))?;
        if file.schema_version != SCHEMA_VERSION {
            return Err(AppError::store("unsupported favourites schema version"));
        }
        file.favourite.into_iter().map(from_entry).collect()
    }

    /// Favourites of one profile and region.
    pub fn list(&self, profile: &str, region: &str) -> Result<Vec<Favourite>, AppError> {
        Ok(self
            .load()?
            .into_iter()
            .filter(|f| f.profile == profile && f.region == region)
            .collect())
    }

    /// Add a favourite, or replace the one with the same profile, region and name. At most 200 in
    /// total.
    pub fn save_favourite(
        &self,
        profile: &str,
        region: &str,
        name: &str,
        spec: TunnelSpec,
    ) -> Result<(), AppError> {
        Region::parse(region)?;
        let new = Favourite {
            profile: profile.to_owned(),
            region: region.to_owned(),
            name: validate_favourite_name(name)?,
            spec,
        };
        let mut all = self.load()?;
        let same = |f: &Favourite| {
            f.profile == new.profile && f.region == new.region && f.name == new.name
        };
        if let Some(slot) = all.iter_mut().find(|f| same(f)) {
            *slot = new;
        } else {
            check_favourite_capacity(all.len())?;
            all.push(new);
        }
        self.write(&all)
    }

    /// Remove a favourite. Removing one that does not exist is not an error.
    pub fn delete_favourite(
        &self,
        profile: &str,
        region: &str,
        name: &str,
    ) -> Result<(), AppError> {
        let name = validate_favourite_name(name)?;
        let mut all = self.load()?;
        all.retain(|f| !(f.profile == profile && f.region == region && f.name == name));
        self.write(&all)
    }

    fn write(&self, all: &[Favourite]) -> Result<(), AppError> {
        let file = File {
            schema_version: SCHEMA_VERSION,
            favourite: all.iter().map(to_entry).collect(),
        };
        let text = toml::to_string_pretty(&file)
            .map_err(|e| AppError::store(&format!("cannot encode favourites: {e}")))?;
        atomic_write(&self.path, text.as_bytes())
            .map_err(|e| AppError::store(&format!("cannot write favourites: {e}")))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("spiceconex-fav-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        p
    }

    fn spec(local: Option<u32>) -> TunnelSpec {
        TunnelSpec::new("i-0123456789abcdef0", TunnelMode::Port, None, 22, local).unwrap()
    }

    #[test]
    fn round_trip_and_allowed_keys_only() {
        let d = dir("rt");
        let store = FileFavouritesStore::new(d.join("favourites.toml"));
        let remote = TunnelSpec::new(
            "mi-0123456789abcdef0",
            TunnelMode::RemoteHost,
            Some("db.internal"),
            5432,
            Some(15432),
        )
        .unwrap();
        store
            .save_favourite("dev", "us-east-1", "ssh", spec(None))
            .unwrap();
        store
            .save_favourite("dev", "us-east-1", "db", remote.clone())
            .unwrap();
        let listed = store.list("dev", "us-east-1").unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[1].spec, remote);
        assert!(store.list("dev", "eu-west-1").unwrap().is_empty());
        let text = fs::read_to_string(store.path()).unwrap();
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            let key = line.split('=').next().unwrap().trim();
            assert!(
                [
                    "schema_version",
                    "[[favourite]]",
                    "profile",
                    "region",
                    "name",
                    "node_id",
                    "mode",
                    "remote_host",
                    "remote_port",
                    "local_port"
                ]
                .contains(&key),
                "unexpected key {key}"
            );
        }
        assert!(!text.to_lowercase().contains("secret"));
        store.delete_favourite("dev", "us-east-1", "ssh").unwrap();
        assert_eq!(store.load().unwrap().len(), 1);
    }

    #[test]
    fn same_name_replaces_and_201st_is_rejected() {
        let d = dir("cap");
        let store = FileFavouritesStore::new(d.join("favourites.toml"));
        for i in 0..200 {
            store
                .save_favourite("dev", "us-east-1", &format!("f{i}"), spec(None))
                .unwrap();
        }
        assert!(store
            .save_favourite("dev", "us-east-1", "one-too-many", spec(None))
            .is_err());
        // Replacing an existing name is allowed at capacity.
        store
            .save_favourite("dev", "us-east-1", "f0", spec(Some(2222)))
            .unwrap();
        assert_eq!(store.load().unwrap().len(), 200);
    }

    #[test]
    fn long_name_and_bad_file_rejected() {
        let d = dir("bad");
        let store = FileFavouritesStore::new(d.join("favourites.toml"));
        assert!(store
            .save_favourite("dev", "us-east-1", &"x".repeat(65), spec(None))
            .is_err());
        assert!(store
            .save_favourite("dev", "not a region", "ok", spec(None))
            .is_err());
        fs::create_dir_all(&d).unwrap();
        fs::write(
            store.path(),
            "schema_version = 1\n[[favourite]]\nprofile=\"p\"\nregion=\"us-east-1\"\nname=\"n\"\nnode_id=\"i-0123456789abcdef0\"\nmode=\"port\"\nremote_port=0\n",
        )
        .unwrap();
        assert!(
            store.load().is_err(),
            "port 0 in a hand-edited file is refused"
        );
    }

    #[cfg(unix)]
    #[test]
    fn favourites_file_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("mode");
        let store = FileFavouritesStore::new(d.join("favourites.toml"));
        store
            .save_favourite("dev", "us-east-1", "a", spec(None))
            .unwrap();
        let mode = fs::metadata(store.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
}
