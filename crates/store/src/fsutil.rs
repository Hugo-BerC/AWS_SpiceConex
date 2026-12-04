//! Small file helpers shared by the stores. Every directory and file the app creates is
//! owner-only: 0700 and 0600 on Unix (B34). On Windows `std` cannot set an ACL and this crate
//! forbids unsafe, so files inherit the per-user data directory ACL (accepted exception, ADR-0011,
//! backlog B41, owner check in `docs/release/m4-checklist.md`).
use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::Path;
#[cfg(unix)]
const DIR_MODE: u32 = 0o700;
#[cfg(unix)]
const FILE_MODE: u32 = 0o600;
/// Create `dir` and missing parents, owner-only on Unix.
pub(crate) fn create_private_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        fs::DirBuilder::new()
            .recursive(true)
            .mode(DIR_MODE)
            .create(dir)?;
        // A directory that already existed keeps its old mode unless tightened here.
        fs::set_permissions(dir, fs::Permissions::from_mode(DIR_MODE))
    }
    #[cfg(not(unix))]
    {
        fs::create_dir_all(dir)
    }
}
/// Options for a file created owner-only on Unix.
pub(crate) fn private_options() -> OpenOptions {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut o = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(FILE_MODE);
    }
    o
}
/// Open `path` for append, creating it owner-only.
pub(crate) fn open_private_append(path: &Path) -> std::io::Result<File> {
    private_options().create(true).append(true).open(path)
}
/// Tighten a file that may predate this version.
pub(crate) fn ensure_private_file(path: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(FILE_MODE))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}
/// Flush the directory entry so a rename or create survives a crash. A no-op where the OS has no
/// directory fsync (Windows).
pub(crate) fn sync_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::File::open(dir)?.sync_all()
    }
    #[cfg(not(unix))]
    {
        let _ = dir;
        Ok(())
    }
}
/// Write `bytes` to `path` atomically and owner-only: temp file in the same directory,
/// `sync_all`, rename.
pub(crate) fn atomic_write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
    if let Some(dir) = dir {
        create_private_dir(dir)?;
    }
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = Path::new(&tmp_name);
    {
        let mut f = private_options()
            .write(true)
            .create(true)
            .truncate(true)
            .open(tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(tmp, path)?;
    if let Some(dir) = dir {
        sync_dir(dir)?;
    }
    Ok(())
}
#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn private_dir_and_file_modes() {
        let d = std::env::temp_dir().join(format!("spiceconex-fsutil-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        let nested = d.join("a/b");
        create_private_dir(&nested).unwrap();
        assert_eq!(
            fs::metadata(&nested).unwrap().permissions().mode() & 0o777,
            0o700
        );
        let f = nested.join("x.toml");
        atomic_write(&f, b"x").unwrap();
        assert_eq!(
            fs::metadata(&f).unwrap().permissions().mode() & 0o777,
            0o600
        );
        let _ = fs::remove_dir_all(&d);
    }
}
