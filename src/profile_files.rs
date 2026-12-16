use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_REPLACE_EXISTING, MoveFileExW};

pub fn prepare_profiles() -> io::Result<()> {
    if std::env::current_exe()?.with_file_name("config.toml").is_file() {
        return Ok(());
    }
    let root = std::env::var_os("APPDATA").ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "APPDATA is unavailable"))?;
    import(Path::new(&root))
}

fn import(root: &Path) -> io::Result<()> {
    let entries = match fs::read_dir(root.join(crate::PREVIOUS_NAME)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    let target = root.join(crate::NAME);
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(s) = name.to_str() else { continue };
        if !(s == "config.toml" || s.starts_with("config-") && s.ends_with(".toml")) || !entry.file_type()?.is_file() {
            continue;
        }
        let dst = target.join(&name);
        if dst.try_exists()? {
            continue;
        }
        let mut source = fs::File::open(entry.path())?;
        write_atomic(&dst, false, |out| io::copy(&mut source, out).map(drop))?;
    }
    Ok(())
}

pub(crate) fn write_atomic(path: &Path, replace: bool, write: impl FnOnce(&mut fs::File) -> io::Result<()>) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let (temp, mut file) = loop {
        let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        match fs::File::create_new(&temp) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            file => break (temp, file?),
        }
    };
    let result = write(&mut file).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| {
        let wide = |p: &Path| p.as_os_str().encode_wide().chain(Some(0)).collect::<Vec<_>>();
        // A migration must not replace a profile created by a concurrent launch.
        if unsafe { MoveFileExW(wide(&temp).as_ptr(), wide(path).as_ptr(), if replace { MOVEFILE_REPLACE_EXISTING } else { 0 }) } == 0 {
            let err = io::Error::last_os_error();
            if replace || err.kind() != io::ErrorKind::AlreadyExists {
                return Err(err);
            }
        }
        Ok(())
    });
    let _ = fs::remove_file(temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_both_original_profiles_and_existing_destination() {
        let root = std::env::temp_dir().join(format!(
            "rr-migrate-{}-{:?}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let old = root.join(crate::PREVIOUS_NAME);
        let new = root.join(crate::NAME);
        fs::create_dir_all(&old).unwrap();
        fs::create_dir_all(&new).unwrap();
        fs::write(old.join("config.toml"), "old default").unwrap();
        fs::write(new.join("config.toml"), "new default").unwrap();
        fs::write(old.join("config-mouse.toml"), b"\xef\xbb\xbf# profile\r\n").unwrap();
        fs::write(old.join("hid.log"), "not a profile").unwrap();
        import(&root).unwrap();
        import(&root).unwrap();
        assert_eq!(fs::read(new.join("config-mouse.toml")).unwrap(), fs::read(old.join("config-mouse.toml")).unwrap());
        assert_eq!(fs::read_to_string(new.join("config.toml")).unwrap(), "new default");
        assert!(!new.join("hid.log").exists());
        assert!(write_atomic(&new.join("config.toml"), true, |_| Err(io::Error::other("disk full"))).is_err());
        assert_eq!(fs::read_to_string(new.join("config.toml")).unwrap(), "new default");
        fs::remove_dir_all(root).unwrap();
    }
}
