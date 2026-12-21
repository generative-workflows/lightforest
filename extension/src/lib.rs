//! An extension is a directory described by an extension.toml manifest.
//! Opening it never compiles or runs any code.

use std::fs;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, ensure};
use serde::Deserialize;

pub const MANIFEST: &str = "extension.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    #[serde(default)]
    pub name: String,
    pub app: Option<AppModule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppModule {
    /// Resolved module directory containing init.luau.
    pub path: PathBuf,
}

impl Extension {
    pub fn open(directory: &Path) -> Result<Self> {
        let path = directory.join(MANIFEST);
        let source =
            fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
        let mut extension: Self =
            toml::from_str(&source).with_context(|| format!("parsing {}", path.display()))?;
        if extension.name.trim().is_empty() {
            extension.name = directory
                .file_name()
                .unwrap_or(directory.as_os_str())
                .to_string_lossy()
                .into_owned();
        }
        if let Some(app) = &mut extension.app {
            ensure!(
                !app.path.as_os_str().is_empty()
                    && app
                        .path
                        .components()
                        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir)),
                "app.path must be relative to the extension directory"
            );
            let root = directory.canonicalize()?;
            let module = root
                .join(&app.path)
                .canonicalize()
                .with_context(|| format!("resolving app.path {}", app.path.display()))?;
            ensure!(
                module.starts_with(root) && module.is_dir(),
                "app.path must be a directory within the extension"
            );
            app.path = module;
        }
        Ok(extension)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn opening_a_package_does_not_require_executable_code() -> Result<()> {
        let root = tempdir()?;
        let path = root.path().join(MANIFEST);
        fs::write(&path, "name = 'Brushes'")?;
        let package = Extension::open(root.path())?;
        assert_eq!(package.name, "Brushes");
        assert!(package.app.is_none());

        fs::create_dir(root.path().join("app"))?;
        fs::write(path, "[app]\npath = 'app'")?;
        let package = Extension::open(root.path())?;
        assert_eq!(
            package.name,
            root.path().file_name().unwrap().to_string_lossy()
        );
        assert_eq!(
            package.app.unwrap().path,
            root.path().canonicalize()?.join("app")
        );
        Ok(())
    }

    #[test]
    fn rejects_malformed_manifests_and_invalid_module_paths() -> Result<()> {
        let root = tempdir()?;
        let path = root.path().join(MANIFEST);
        for contents in [
            "[",
            "[app]",
            "[app]\npath = ''",
            "[app]\npath = '..'",
            "[app]\npath = '/'",
            "[app]\npath = 'extension.toml'",
        ] {
            fs::write(&path, contents)?;
            assert!(Extension::open(root.path()).is_err(), "{contents}");
        }
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn app_symlinks_must_stay_in_the_package() -> Result<()> {
        use std::os::unix::fs::symlink;

        let root = tempdir()?;
        let outside = tempdir()?;
        symlink(outside.path(), root.path().join("app"))?;
        fs::write(root.path().join(MANIFEST), "[app]\npath = 'app'")?;
        assert!(Extension::open(root.path()).is_err());
        Ok(())
    }
}
