use gaseq_domain::{Error, ErrorKind};
use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const SCHEMA: &str = "1.0";

/// JSON codecs live at the application boundary. The pure application crate
/// owns the schema/hash gates and the file transaction.
pub trait ProjectCodec {
    type Document;
    fn decode(&self, utf8: &str) -> Result<Self::Document, Error>;
    fn encode(&self, document: &Self::Document) -> Result<Vec<u8>, Error>;
    fn schema<'a>(&self, document: &'a Self::Document) -> &'a str;
    fn catalog_hash<'a>(&self, document: &'a Self::Document) -> Option<&'a str>;
}

pub struct OpenProject<D> {
    pub document: D,
    pub read_only: bool,
}

pub fn load<C: ProjectCodec>(
    path: &Path,
    catalog_hash: &str,
    codec: &C,
) -> Result<OpenProject<C::Document>, Error> {
    let document = codec.decode(&std::fs::read_to_string(path).map_err(io_error)?)?;
    let read_only = schema_mode(codec.schema(&document))?;
    if (codec.catalog_hash(&document).is_some() || !read_only)
        && codec.catalog_hash(&document) != Some(catalog_hash)
    {
        return Err(Error::new(
            ErrorKind::DataMismatch,
            "project and active catalog hashes differ",
        ));
    }
    Ok(OpenProject {
        document,
        read_only,
    })
}

fn schema_mode(schema: &str) -> Result<bool, Error> {
    if schema == SCHEMA {
        return Ok(false);
    }
    if let Some((major, minor)) = schema.split_once('.') {
        if major.parse::<u32>().is_ok_and(|n| n >= 1) && minor.parse::<u32>().is_ok() {
            return Ok(true);
        }
    }
    Err(Error::new(
        ErrorKind::Unsupported,
        format!("unsupported project schema {schema}"),
    ))
}

fn io_error(error: std::io::Error) -> Error {
    Error::new(ErrorKind::BackendFailure, format!("project file: {error}"))
}

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

struct TempFile(PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn create_temp(parent: &Path) -> Result<(TempFile, File), Error> {
    loop {
        let sequence = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = parent.join(format!(".gaseq-{}-{sequence}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((TempFile(path), file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(io_error(error)),
        }
    }
}

pub fn save<C: ProjectCodec>(
    path: &Path,
    catalog_hash: &str,
    codec: &C,
    document: &C::Document,
) -> Result<(), Error> {
    if schema_mode(codec.schema(document))? {
        return Err(Error::new(
            ErrorKind::Unsupported,
            "project schema is read-only",
        ));
    }
    if codec.catalog_hash(document) != Some(catalog_hash) {
        return Err(Error::new(
            ErrorKind::DataMismatch,
            "project and active catalog hashes differ",
        ));
    }
    match std::fs::read_to_string(path) {
        Ok(previous) => {
            let previous = codec.decode(&previous)?;
            if schema_mode(codec.schema(&previous))? {
                return Err(Error::new(
                    ErrorKind::Unsupported,
                    "destination project schema is read-only",
                ));
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(io_error(error)),
    }
    let bytes = codec.encode(document)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let (temp, mut file) = create_temp(parent)?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    written.map_err(io_error)?;
    std::fs::rename(&temp.0, path).map_err(io_error)?;
    Ok(())
}
