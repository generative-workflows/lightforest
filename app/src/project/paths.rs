use std::io;
use std::path::{Path, PathBuf};

/// The folder open in a desktop window.
#[derive(Debug)]
pub struct Project {
    root: PathBuf,
    directories: Directories,
}

impl Project {
    /// Resolve an existing folder without creating any project data.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let root = path.as_ref().canonicalize()?;
        if !root.metadata()?.is_dir() {
            return Err(io::ErrorKind::NotADirectory.into());
        }
        let directories = Directories::new(root.join(".lightforest"));
        Ok(Self { root, directories })
    }

    /// Suggested parent for new projects, if the OS provides a Documents folder.
    pub fn default_dir() -> Option<PathBuf> {
        Some(dirs::document_dir()?.join("Lightforest"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn directories(&self) -> &Directories {
        &self.directories
    }
}

/// Locations for model weights and extensions within one scope.
#[derive(Debug)]
pub struct Directories {
    pub models: PathBuf,
    pub extensions: PathBuf,
}

impl Directories {
    /// Per-user data on this machine. Keep model weights out of roaming profiles.
    pub fn global() -> Option<Self> {
        Some(Self::new(dirs::data_local_dir()?.join("lightforest")))
    }

    pub fn new(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref();
        Self {
            models: root.join("models"),
            extensions: root.join("extensions"),
        }
    }
}
