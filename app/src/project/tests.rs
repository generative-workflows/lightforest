use std::{fs, io};

use tempfile::tempdir;

use super::{Directories, Project};

#[test]
fn new_projects_default_to_lightforest_in_documents() {
    match Project::default_dir() {
        Some(path) => {
            assert!(path.ends_with("Lightforest"));
            assert_eq!(path.parent(), dirs::document_dir().as_deref());
        }
        None => assert!(dirs::document_dir().is_none()),
    }
}

#[test]
fn global_data_lives_under_local_application_data() {
    let actual = Directories::global().map(|dirs| (dirs.models, dirs.extensions));
    let expected = dirs::data_local_dir().map(|data| {
        (
            data.join("lightforest/models"),
            data.join("lightforest/extensions"),
        )
    });
    assert_eq!(actual, expected);
}

#[test]
fn opening_a_project_requires_an_existing_directory() -> io::Result<()> {
    let folder = tempdir()?;
    let path = folder.path().join("missing");
    assert_eq!(
        Project::open(&path).unwrap_err().kind(),
        io::ErrorKind::NotFound
    );
    fs::write(&path, "")?;
    assert_eq!(
        Project::open(&path).unwrap_err().kind(),
        io::ErrorKind::NotADirectory
    );
    Ok(())
}

#[test]
fn opening_a_folder_locates_project_data_without_creating_it() -> io::Result<()> {
    let folder = tempdir()?;
    let project = Project::open(folder.path())?;
    let root = folder.path().canonicalize()?;
    assert_eq!(project.root(), root);
    assert_eq!(
        project.directories().models,
        root.join(".lightforest/models")
    );
    assert_eq!(
        project.directories().extensions,
        root.join(".lightforest/extensions")
    );
    assert!(folder.path().read_dir()?.next().is_none());
    Ok(())
}
