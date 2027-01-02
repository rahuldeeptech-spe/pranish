use std::io::Write;
use std::path::{Path, PathBuf};

fn folder() -> Option<PathBuf> {
    let home = std::env::var_os("PRANISH_HOME").map(PathBuf::from).or_else(|| {
        let user = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
        Some(PathBuf::from(user).join(".pranish"))
    })?;
    Some(home.join("recover"))
}

fn place(file: &str) -> std::io::Result<PathBuf> {
    let full = std::fs::canonicalize(file)?;
    let mut mark: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in full.to_string_lossy().bytes() {
        mark = (mark ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
    }
    let folder = folder().ok_or_else(|| std::io::Error::other("there is no home folder"))?;
    Ok(folder.join(format!("{mark:016x}")))
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let mut part = path.as_os_str().to_owned();
    part.push(".part");
    let mut file = std::fs::File::create(&part)?;
    file.write_all(text.as_bytes())?;
    if let Ok(old) = std::fs::metadata(path) {
        file.set_permissions(old.permissions())?;
    }
    file.sync_all()?;
    drop(file);
    std::fs::rename(&part, path)
}

pub fn replace(file: &str, old: &str, new: &str) -> std::io::Result<()> {
    let kept = place(file)?;
    if let Some(parent) = kept.parent() {
        std::fs::create_dir_all(parent)?;
    }
    write(&kept, old)?;
    write(&std::fs::canonicalize(file)?, new)
}

pub fn swap(file: &str) -> std::io::Result<bool> {
    let Ok(kept) = place(file) else { return Ok(false) };
    let Ok(before) = std::fs::read_to_string(&kept) else { return Ok(false) };
    let now = std::fs::read_to_string(file)?;
    replace(file, &now, &before)?;
    Ok(true)
}
