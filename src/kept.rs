//! Atomic JSON file repository with optional DPAPI user-account encryption.

use std::io;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::clipboard::secret::protect;
use crate::log;
use crate::store::STORE;

const SEALED_PREFIX: &[u8] = b"sealed:";

/// OOP generic repository for safely reading and atomically persisting JSON state.
pub struct JsonRepository<T> {
    path: PathBuf,
    _marker: PhantomData<T>,
}

impl<T: Serialize + DeserializeOwned + Default> JsonRepository<T> {
    /// Creates a repository bound to `path`.
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into(), _marker: PhantomData }
    }

    /// Loads the stored entity, or quarantines corrupted files as `.bad` and returns `Default`.
    pub fn load(&self) -> T {
        load(&self.path)
    }

    /// Atomically persists `entity` to disk.
    pub fn save(&self, entity: &T) -> io::Result<()> {
        save(&self.path, entity)
    }

    /// Returns the underlying file path.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Atomically writes `bytes` to `file`, sealing with DPAPI when `STORE` is enabled.
pub fn write(file: &Path, bytes: Vec<u8>) -> io::Result<()> {
    let bytes = if STORE {
        sealed(&bytes).ok_or_else(|| io::Error::other("not encrypted"))?
    } else {
        bytes
    };
    let mut temp = file.as_os_str().to_owned();
    temp.push(".tmp");
    std::fs::write(&temp, bytes)?;
    std::fs::rename(&temp, file)
}

/// Reads `file`, transparently unsealing DPAPI-protected payloads.
pub fn read(file: &Path) -> io::Result<Vec<u8>> {
    let bytes = std::fs::read(file)?;
    match bytes.strip_prefix(SEALED_PREFIX) {
        Some(cipher) => protect(cipher, false).ok_or_else(|| io::Error::other("another account's")),
        None => Ok(bytes),
    }
}

fn sealed(bytes: &[u8]) -> Option<Vec<u8>> {
    Some([SEALED_PREFIX, &protect(bytes, true)?].concat())
}

/// Deserializes JSON from `file`, quarantining corrupt data as `.bad`.
pub fn load<T: DeserializeOwned + Default>(file: &Path) -> T {
    let bytes = match read(file) {
        Ok(b) => b,
        Err(err) => {
            if err.kind() != io::ErrorKind::NotFound {
                log::debug(&format!("reading {} failed: {err}", file.display()));
                let _ = std::fs::copy(file, file.with_extension("bad"));
            }
            return T::default();
        }
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|err| {
        log::debug(&format!("{} is damaged: {err}", file.display()));
        let _ = std::fs::rename(file, file.with_extension("bad"));
        T::default()
    })
}

/// Serializes `value` as JSON and writes it atomically to `file`.
pub fn save<T: Serialize>(file: &Path, value: &T) -> io::Result<()> {
    write(file, serde_json::to_vec(value)?)
}

#[cfg(test)]
pub fn test_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("pixelperch-{name}-{}.json", std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_file_reads_as_it_was() {
        let file = test_file("sealed");
        std::fs::write(&file, sealed(br#"["secret"]"#).unwrap()).unwrap();
        assert!(!String::from_utf8_lossy(&std::fs::read(&file).unwrap()).contains("secret"));
        assert_eq!(load::<Vec<String>>(&file), ["secret"]);
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn what_is_saved_comes_back_and_a_damaged_file_is_kept() {
        let file = test_file("kept");
        let repo = JsonRepository::<Vec<String>>::new(&file);
        assert_eq!(repo.load(), Vec::<String>::new());
        repo.save(&vec!["চা".into(), "b".into()]).unwrap();
        assert_eq!(repo.load(), ["চা", "b"]);
        std::fs::write(&file, "[\"cut o").unwrap();
        assert_eq!(repo.load(), Vec::<String>::new());
        let bad = file.with_extension("bad");
        assert_eq!(std::fs::read_to_string(&bad).unwrap(), "[\"cut o");
        std::fs::remove_file(&bad).unwrap();
    }
}
