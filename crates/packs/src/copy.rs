//! Copies the folder of an artifact type to where only Orchard writes, so that nobody changes it there afterwards.

use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

use crate::{Invalid, files::Folder, kind::Kind};

type Files = Vec<(PathBuf, Vec<u8>)>;

impl Kind {
    /// Copies the whole folder to `to`, where nothing may be yet, and reads the artifact type from there. The
    /// folder has the same limits as everywhere. Nothing of it runs. After an error, whatever lies at
    /// `to` is good for nothing.
    pub fn copy(from: &Path, to: &Path) -> Result<Self, Invalid> {
        Self::copy_while(from, to, || {})
    }

    fn copy_while(from: &Path, to: &Path, meanwhile: impl FnOnce()) -> Result<Self, Invalid> {
        let (kind, files) = whole(from)?;
        if kind.has_panel && Self::panel(&files).is_none() {
            return Err(Invalid::new(
                &from.join("panel.html"),
                "is larger than 1 MB",
            ));
        }
        let folder = Folder::open(from)?;
        make_folder(to).map_err(|error| not_kept(to, &error))?;
        for (place, content) in &files {
            let Some(name) = place.to_str() else {
                return Err(Invalid::new(from, "has a file whose name is no text"));
            };
            let runs = folder.runs(name)?;
            write(to, place, content, runs).map_err(|error| not_kept(&to.join(place), &error))?;
        }
        meanwhile();
        // Opened anew, because somebody can also put another folder in its place.
        if whole(from).ok().is_none_or(|(_, now)| now != files) {
            return Err(Invalid::new(
                from,
                "changed while Orchard copied it, so nothing was kept. Try it again once nobody works on it",
            ));
        }
        let copy = Self::load(to)?;
        let copied = copy.files()?;
        // Two names can be one file on this disk.
        if copied != files {
            return Err(Invalid::new(from, "cannot be copied as it is"));
        }
        Ok(copy)
    }
}

fn whole(folder: &Path) -> Result<(Kind, Files), Invalid> {
    let kind = Kind::to_copy(folder)?;
    let files = kind.files_to_copy()?;
    Ok((kind, files))
}

fn not_kept(place: &Path, error: &io::Error) -> Invalid {
    Invalid::new(place, &format!("could not be written: {error}"))
}

fn write(to: &Path, place: &Path, content: &[u8], runs: bool) -> io::Result<()> {
    let mut folder = to.to_owned();
    for step in place.parent().into_iter().flat_map(Path::components) {
        folder.push(step);
        make_folder(&folder)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, if runs { 0o700 } else { 0o600 });
    #[cfg(not(unix))]
    let _ = runs;
    let mut file = options.open(to.join(place))?;
    file.write_all(content)?;
    file.sync_all()
}

fn make_folder(folder: &Path) -> io::Result<()> {
    let mut options = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut options, 0o700);
    match options.create(folder) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        made => made,
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use super::*;

    const KIND: &str = include_str!("../../../contracts/artifact/example/artifact-type.json");

    fn a_folder() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let (from, to) = (dir.path().join("mine"), dir.path().join("copy"));
        fs::create_dir_all(from.join("cases/bin")).unwrap();
        fs::write(
            from.join("artifact-type.json"),
            KIND.replace("\"node\", ", ""),
        )
        .unwrap();
        fs::write(from.join("main.mjs"), "#!/usr/bin/env node\n").unwrap();
        fs::write(from.join("cases/bin/gh"), "#!/bin/sh\n").unwrap();
        for file in ["main.mjs", "cases/bin/gh"] {
            fs::set_permissions(from.join(file), fs::Permissions::from_mode(0o755)).unwrap();
        }
        (dir, from, to)
    }

    #[test]
    fn a_copy_has_the_same_files_and_only_its_owner_can_open_it() {
        let (_dir, from, to) = a_folder();
        fs::create_dir(from.join(".git")).unwrap();
        fs::write(from.join(".git/config"), "secret").unwrap();
        fs::write(from.join(".DS_Store"), "x").unwrap();
        let copy = Kind::copy(&from, &to).unwrap();
        assert_eq!(copy.name, "example/switch-file");
        assert_eq!(copy.files().unwrap(), whole(&from).unwrap().1);
        assert!(!to.join(".git").exists() && !to.join(".DS_Store").exists());
        let mode = |file: &str| fs::metadata(to.join(file)).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            [
                "",
                "cases",
                "main.mjs",
                "cases/bin/gh",
                "artifact-type.json"
            ]
            .map(mode),
            [0o700, 0o700, 0o700, 0o700, 0o600]
        );
    }

    #[test]
    fn a_folder_that_changes_meanwhile_is_refused() {
        type Change = fn(&Path);
        let changes: [Change; 4] = [
            |from| fs::write(from.join("main.mjs"), "other").unwrap(),
            |from| fs::write(from.join("new.txt"), "").unwrap(),
            |from| fs::remove_file(from.join("cases/bin/gh")).unwrap(),
            |from| {
                fs::rename(from, from.with_extension("old")).unwrap();
                fs::create_dir(from).unwrap();
            },
        ];
        for change in changes {
            let (_dir, from, to) = a_folder();
            let refused = Kind::copy_while(&from, &to, || change(&from)).unwrap_err();
            assert!(refused.why.starts_with("changed while"), "{refused:?}");
        }
    }

    #[test]
    fn what_no_kind_can_be_is_not_copied() {
        let (dir, from, to) = a_folder();
        fs::write(dir.path().join("secret"), "mine").unwrap();
        symlink(dir.path().join("secret"), from.join("cases/secret")).unwrap();
        let refused = Kind::copy(&from, &to).unwrap_err();
        assert!(refused.why.contains("is a link"), "{refused:?}");
        fs::remove_file(from.join("cases/secret")).unwrap();
        fs::write(from.join("panel.html"), "x".repeat(1_000_001)).unwrap();
        let refused = Kind::copy(&from, &to).unwrap_err();
        assert!(refused.why.contains("larger than 1 MB"), "{refused:?}");
        fs::remove_file(from.join("artifact-type.json")).unwrap();
        assert!(Kind::copy(&from, &to).is_err());
        assert!(!to.exists(), "nothing was written before all of it fits");
    }
}
