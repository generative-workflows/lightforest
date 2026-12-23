use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use lightforest_extension::{Extension, MANIFEST};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ExtensionId(pub Uuid);

pub enum Contents {
    Executable,
    Assets,
    Invalid(String),
}

pub struct ExtensionEntry {
    pub name: String,
    pub path: PathBuf,
    pub contents: Contents,
}

impl ExtensionEntry {
    fn read(path: PathBuf) -> Self {
        let (name, contents) = match Extension::open(&path) {
            Ok(extension) => {
                let contents = if extension.app.is_some() || extension.compute.is_some() {
                    Contents::Executable
                } else {
                    Contents::Assets
                };
                (extension.name, contents)
            }
            Err(error) => (
                path.file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned(),
                Contents::Invalid(format!("{error:#}")),
            ),
        };
        Self {
            name,
            path,
            contents,
        }
    }
}

/// A directory index. Scanning it never starts or stops an application.
pub struct Registry {
    root: PathBuf,
    paths: BTreeMap<PathBuf, ExtensionId>,
    entries: HashMap<ExtensionId, ExtensionEntry>,
}

impl Registry {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            paths: BTreeMap::new(),
            entries: HashMap::new(),
        }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn entries(&self) -> impl Iterator<Item = (ExtensionId, &ExtensionEntry)> {
        self.paths.values().map(|&id| (id, &self.entries[&id]))
    }

    pub fn get(&self, id: ExtensionId) -> Option<&ExtensionEntry> {
        self.entries.get(&id)
    }

    pub fn refresh(&mut self, id: ExtensionId, name: &str) {
        if let Some(entry) = self.entries.get_mut(&id) {
            name.clone_into(&mut entry.name);
            entry.contents = Contents::Executable;
        }
    }

    pub fn register(&mut self, path: PathBuf) -> ExtensionId {
        let id = *self
            .paths
            .entry(path.clone())
            .or_insert_with(|| ExtensionId(Uuid::new_v4()));
        self.entries.insert(id, ExtensionEntry::read(path));
        id
    }

    pub fn unregister(&mut self, id: ExtensionId) {
        if let Some(entry) = self.entries.remove(&id) {
            self.paths.remove(&entry.path);
        }
    }

    /// Finish enumeration before changing the index. A failed scan must not
    /// mistake an I/O error for a mass removal.
    pub fn scan(&mut self) -> io::Result<HashSet<ExtensionId>> {
        let mut found = Vec::new();
        match fs::read_dir(&self.root) {
            Ok(children) => {
                for child in children {
                    let path = child?.path();
                    match fs::metadata(path.join(MANIFEST)) {
                        Ok(metadata) if metadata.is_file() => found.push(path),
                        Ok(_) => {}
                        Err(error)
                            if matches!(
                                error.kind(),
                                ErrorKind::NotFound | ErrorKind::NotADirectory
                            ) => {}
                        Err(error) => return Err(error),
                    }
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }

        let mut missing: HashSet<_> = self.entries.keys().copied().collect();
        for path in found {
            missing.remove(&self.register(path));
        }
        for &id in &missing {
            self.unregister(id);
        }
        Ok(missing)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn scans_only_direct_children_and_preserves_registration_across_edits() -> io::Result<()> {
        let dir = tempdir()?;
        let root = dir.path().join("extensions");
        let mut registry = Registry::new(root.clone());
        assert!(registry.scan()?.is_empty());
        let path = root.join("counter");
        fs::create_dir_all(path.join("app"))?;
        fs::create_dir_all(root.join("other/nested"))?;
        fs::write(root.join("other/nested/extension.toml"), "")?;
        fs::write(root.join(MANIFEST), "")?;
        fs::write(path.join(MANIFEST), "name = 'Counter'\n[app]\npath = 'app'")?;
        registry.scan()?;
        assert_eq!(registry.entries().count(), 1);
        let (id, entry) = registry.entries().next().unwrap();
        assert_eq!(entry.name, "Counter");
        assert!(matches!(entry.contents, Contents::Executable));

        fs::write(path.join(MANIFEST), "[")?;
        assert!(registry.scan()?.is_empty());
        let broken = registry.get(id).unwrap();
        assert_eq!(broken.name, "counter");
        assert!(matches!(broken.contents, Contents::Invalid(_)));

        fs::write(path.join(MANIFEST), "name = 'Renamed'")?;
        registry.scan()?;
        assert_eq!(registry.get(id).unwrap().name, "Renamed");
        assert!(matches!(
            registry.get(id).unwrap().contents,
            Contents::Assets
        ));

        fs::remove_file(path.join(MANIFEST))?;
        assert_eq!(registry.scan()?, HashSet::from([id]));
        assert!(registry.get(id).is_none());
        assert_ne!(registry.register(path), id);
        Ok(())
    }

    #[test]
    fn names_never_determine_identity_within_or_across_registries() -> io::Result<()> {
        let dir = tempdir()?;
        let mut global = Registry::new(dir.path().join("global"));
        let mut local = Registry::new(dir.path().join("local"));
        for folder in ["global/a", "global/b", "local/a"] {
            let path = dir.path().join(folder);
            fs::create_dir_all(&path)?;
            fs::write(path.join(MANIFEST), "name = 'Counter'")?;
        }
        global.scan()?;
        local.scan()?;
        let id = local.register(dir.path().join("local/a"));
        assert_eq!(local.entries().count(), 1);
        assert_eq!(global.entries().count(), 2);
        assert!(global.get(id).is_none());
        Ok(())
    }

    #[test]
    fn failed_scan_keeps_the_previous_index() -> io::Result<()> {
        let dir = tempdir()?;
        let root = dir.path().join("extensions");
        let mut registry = Registry::new(root.clone());
        let id = registry.register(root.join("app"));
        fs::write(root, "")?;
        assert!(registry.scan().is_err());
        assert!(registry.get(id).is_some());
        Ok(())
    }
}
