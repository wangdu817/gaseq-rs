
use super::{Database, db, fs, sha256};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Deserialize, Serialize)]
pub(super) struct Import {
    pub id: String,
    pub label: String,
    pub sha256: String,
    ext: String,
    burcat: bool,
}

#[derive(Deserialize, Serialize)]
struct Manifest {
    version: u32,
    entries: Vec<Import>,
}

fn directory() -> Result<PathBuf, String> {
    let data = std::env::var_os("GASEQ_USER_DATA_DIR").filter(|v| !v.is_empty()).map(PathBuf::from)
        .or_else(|| std::env::var_os("APPDATA").filter(|v| !v.is_empty())
            .map(|v| PathBuf::from(v).join("Gaseq-RS")))
        .ok_or("Thermo persistence disabled: no user data directory")?;
    if !data.is_absolute() { return Err("Thermo persistence requires an absolute user data directory".into()); }
    Ok(data.join("thermo_dbs"))
}

fn redirected(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    { meta.file_type().is_symlink() }
}

fn check_dirs(dir: &Path) -> Result<(), String> {
    for path in dir.ancestors() {
        match fs::symlink_metadata(path) {
            Ok(meta) if !meta.is_dir() || redirected(&meta) =>
                return Err(format!("Unsafe thermo directory: {}", path.display())),
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Ok(())
}

fn regular(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_file() && !redirected(&meta) => Ok(true),
        Ok(_) => Err(format!("Expected a regular file: {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    if !regular(path)? { return Err(format!("Missing {}", path.display())); }
    fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

impl Import {
    fn path(&self, dir: &Path) -> Result<PathBuf, String> {
        let hash = &self.sha256;
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
            || !matches!(self.ext.as_str(), "dat" | "thr")
            || self.id != format!("import:{}", &hash[..16])
            || self.label.is_empty() || self.label.contains(['/', '\\', ':']) || matches!(self.label.as_str(), "." | "..")
        {
            return Err(format!("Invalid thermo manifest record: {}", self.id));
        }
        Ok(dir.join(format!("{hash}.{}", self.ext)))
    }

    fn parse(&self, bytes: &[u8]) -> Result<db::ParsedCatalog, String> {
        if sha256::hex_digest(bytes) != self.sha256 {
            return Err(format!("SHA-256 mismatch for {}", self.label));
        }
        let license = if self.burcat { "Burcat" } else { "Local Import" };
        let catalog = db::parse_nasa7_chemkin(
            db::CatalogSource::new(&self.id, &self.label, license, false, &self.sha256, false),
            bytes, self.burcat, 101325.0,
        ).map_err(|e| e.to_string())?;
        if !catalog.entries.iter().any(|e| e.status != db::EntryStatus::ParseError) {
            return Err("No readable NASA-7 records in the selected file".into());
        }
        Ok(catalog)
    }
}

pub(super) fn read_import(path: &Path) -> Result<(Import, db::ParsedCatalog, Vec<u8>), String> {
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !matches!(ext.as_str(), "dat" | "thr") { return Err("Select a local NASA-7 .dat or .thr file".into()); }
    check_dirs(path.parent().ok_or("Missing source directory")?)?;
    let bytes = read(path)?;
    let sha256 = sha256::hex_digest(&bytes);
    let label = path.file_name().and_then(|s| s.to_str()).ok_or("Invalid source filename")?.to_owned();
    let burcat = label.to_ascii_lowercase().contains("burcat") || label.eq_ignore_ascii_case("therm.dat")
        || bytes.windows(6).any(|b| b.eq_ignore_ascii_case(b"burcat"));
    let record = Import { id: format!("import:{}", &sha256[..16]), label, sha256, ext, burcat };
    let catalog = record.parse(&bytes)?;
    Ok((record, catalog, bytes))
}

fn manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join("manifest.json");
    if !regular(&path)? { return Ok(Manifest { version: 1, entries: vec![] }); }
    let result: Manifest = serde_json::from_slice(&read(&path)?).map_err(|e| format!("Corrupt thermo manifest: {e}"))?;
    if result.version != 1 { return Err("Unsupported thermo manifest version".into()); }
    Ok(result)
}

pub(super) fn load(db: &mut Database) {
    let result = (|| {
        let dir = directory()?;
        check_dirs(&dir)?;
        let manifest = manifest(&dir)?;
        let mut seen = std::collections::BTreeSet::new();
        for record in manifest.entries {
            if !seen.insert(record.id.clone()) {
                db.warnings.push(format!("Duplicate thermo manifest ID: {}", record.id));
                continue;
            }
            match record.path(&dir).and_then(|path| read(&path)).and_then(|bytes| record.parse(&bytes)) {
                Ok(catalog) => db.sources.push(catalog),
                Err(e) => db.warnings.push(format!("{}: {e}", record.label)),
            }
            db.imports.push(record);
        }
        Ok::<_, String>(())
    })();
    if let Err(e) = result { db.warnings.push(e); }
}

pub(super) fn reload(db: &mut Database) {
    db.sources.retain(|source| !source.source.id.starts_with("import:"));
    db.imports.clear();
    db.warnings.clear();
    load(db);
}

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn temporary(dir: &Path) -> PathBuf {
    dir.join(format!(".w14-{}-{}.tmp", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)))
}

#[cfg(windows)]
fn replace(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" { fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32; }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain(std::iter::once(0)).collect::<Vec<_>>();
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 1 | 8) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(not(windows))]
fn replace(from: &Path, to: &Path) -> std::io::Result<()> { fs::rename(from, to) }

fn write(dir: &Path, path: &Path, bytes: &[u8]) -> Result<(), String> {
    regular(path)?;
    let staging = temporary(dir);
    let mut file = fs::OpenOptions::new().create_new(true).write(true).open(&staging)
        .map_err(|e| format!("Write thermo directory {}: {e}", dir.display()))?;
    let result = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    let result = result.and_then(|_| replace(&staging, path));
    if let Err(e) = result {
        let cleanup = fs::remove_file(&staging).err();
        return Err(format!("Write {}: {e}{}", path.display(),
            cleanup.map_or(String::new(), |e| format!("; temporary cleanup: {e}"))));
    }
    Ok(())
}

fn lock(dir: &Path) -> Result<fs::File, String> {
    check_dirs(dir)?;
    fs::create_dir_all(dir).map_err(|e| format!("Create {}: {e}", dir.display()))?;
    check_dirs(dir)?;
    let path = dir.join(".write.lock");
    regular(&path)?;
    let mut options = fs::OpenOptions::new();
    options.read(true).write(true).create(true).truncate(false);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.share_mode(0).custom_flags(0x00200000);
        for _ in 0..100 {
            match options.open(&path) {
                Ok(file) if !redirected(&file.metadata().map_err(|e| e.to_string())?) => return Ok(file),
                Ok(_) => return Err("Unsafe thermo lock file".into()),
                Err(e) if e.raw_os_error() == Some(32) => std::thread::sleep(std::time::Duration::from_millis(25)),
                Err(e) => return Err(format!("Lock thermo directory: {e}")),
            }
        }
        Err("Thermo directory is busy".into())
    }
    #[cfg(unix)]
    {
        use std::os::fd::AsRawFd;
        unsafe extern "C" { fn flock(fd: i32, operation: i32) -> i32; }
        let file = options.open(path).map_err(|e| e.to_string())?;
        if unsafe { flock(file.as_raw_fd(), 2 | 4) } != 0 {
            return Err(format!("Lock thermo directory: {}", std::io::Error::last_os_error()));
        }
        Ok(file)
    }
}

fn commit(dir: &Path, manifest: &Manifest) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(manifest).map_err(|e| e.to_string())?;
    write(dir, &dir.join("manifest.json"), &bytes)
}

pub(super) fn persist(record: &Import, bytes: &[u8]) -> Result<(), String> {
    let dir = directory()?;
    let _guard = lock(&dir)?;
    let mut manifest = manifest(&dir)?;
    if manifest.entries.iter().any(|e| e.sha256 == record.sha256) {
        return Err("This thermodynamic library is already imported".into());
    }
    if manifest.entries.iter().any(|e| e.id == record.id) { return Err("Import ID collision".into()); }
    let path = record.path(&dir)?;
    let present = regular(&path)?;
    if present {
        if read(&path)? != bytes { return Err("Managed thermo data has unexpected contents".into()); }
    } else {
        write(&dir, &path, bytes)?;
    }
    manifest.entries.push(record.clone());
    if let Err(e) = commit(&dir, &manifest) {
        if !present {
            fs::remove_file(&path).map_err(|rollback| format!("{e}; rollback failed: {rollback}"))?;
        }
        return Err(e);
    }
    Ok(())
}

pub(super) fn remove(id: &str) -> Result<(), String> {
    let dir = directory()?;
    let _guard = lock(&dir)?;
    let mut manifest = manifest(&dir)?;
    let staged = dir.join(format!(".removed-{}.tmp", id.strip_prefix("import:")
        .filter(|hash| hash.len() == 16 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Only managed user libraries can be removed")?));
    let Some(i) = manifest.entries.iter().position(|e| e.id == id) else {
        if regular(&staged)? { return fs::remove_file(staged).map_err(|e| e.to_string()); }
        return Err("No managed user library with this ID".into());
    };
    let record = manifest.entries.remove(i);
    let path = record.path(&dir)?;
    if regular(&staged)? && !regular(&path)? { replace(&staged, &path).map_err(|e| e.to_string())?; }
    let exists = regular(&path)?;
    if exists { replace(&path, &staged).map_err(|e| e.to_string())?; }
    if let Err(e) = commit(&dir, &manifest) {
        if exists { replace(&staged, &path).map_err(|rollback| format!("{e}; rollback failed: {rollback}"))?; }
        return Err(e);
    }
    if exists {
        fs::remove_file(&staged).map_err(|e| format!("Library removed; retry removal to clean up {}: {e}", staged.display()))?;
    }
    Ok(())
}

