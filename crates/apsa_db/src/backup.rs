use std::fs::File;
use std::io;
use std::path::Path;

use redb::{CompactionMode, Database, DatabaseError};

use crate::error::{Error, Result, StorageError};

pub fn backup(source: &Path, destination: &Path) -> Result<()> {
    if destination.exists() {
        return Err(Error::InvalidInput { reason: format!("backup destination `{}` already exists", destination.display()) });
    }
    reflink_copy::reflink(source, destination).map_err(map_reflink)?;
    sync_file(destination)?;
    sync_parent(destination)?;
    Ok(())
}

pub fn compact(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    let mut database = Database::open(path).map_err(StorageError::from)?;
    database.compact(CompactionMode::Maximum).map_err(StorageError::from)?;
    database.close().map_err(StorageError::from)?;
    sync_file(path)?;
    sync_parent(path)?;
    Ok(())
}

pub fn verify(path: impl AsRef<Path>) -> Result<()> {
    let path = path.as_ref();
    let mut database = Database::open(path).map_err(StorageError::from)?;
    database.check_integrity().map_err(|error| map_database_error(&error))?;
    database.close().map_err(StorageError::from)?;
    Ok(())
}

fn map_database_error(error: &DatabaseError) -> Error {
    StorageError::Corruption { reason: error.to_string() }.into()
}

fn map_reflink(error: io::Error) -> Error {
    if is_unsupported(&error) {
        Error::Storage(StorageError::BackupUnsupported)
    } else {
        Error::Storage(StorageError::Backup { reason: error.to_string() })
    }
}

fn is_unsupported(error: &io::Error) -> bool {
    matches!(error.kind(), io::ErrorKind::Unsupported | io::ErrorKind::InvalidInput) || matches!(error.raw_os_error(), Some(95 | 45 | 1))
}

fn sync_file(path: &Path) -> Result<()> {
    let file = File::open(path)?;
    file.sync_all()?;
    Ok(())
}

fn sync_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent()
        && let Ok(directory) = File::open(parent)
    {
        directory.sync_all()?;
    }
    Ok(())
}

pub(crate) fn snapshot(source: &Path, directory: &Path, version: u64) -> Result<std::path::PathBuf> {
    let name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| Error::InvalidInput { reason: "store path has no file name".to_owned() })?;
    std::fs::create_dir_all(directory)?;
    let destination = directory.join(format!("{name}.{version:08}.snapshot"));
    if destination.exists() {
        std::fs::remove_file(&destination)?;
    }
    backup(source, &destination)?;
    Ok(destination)
}
