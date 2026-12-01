use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result};
use gpui::Window;
#[cfg(windows)]
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};
use serde::Serialize;

use crate::config::{Config, app_dir};

#[derive(Clone, Copy)]
pub(super) enum Folder {
    Project,
    Export,
    /// The project file last opened or saved, reopened on launch.
    LastProject,
}

impl Folder {
    fn preference(self, root: &Path) -> PathBuf {
        root.join(match self {
            Self::Project => "project-folder.json",
            Self::Export => "export-folder.json",
            Self::LastProject => "last-project.json",
        })
    }

    pub(super) fn load(self) -> Option<PathBuf> {
        self.read(&app_dir())
    }

    fn read(self, root: &Path) -> Option<PathBuf> {
        let path: PathBuf = serde_json::from_slice(&fs::read(self.preference(root)).ok()?).ok()?;
        path.is_absolute().then_some(path)
    }

    pub(super) fn remember(self, folder: &Path) -> Result<()> {
        self.store(&app_dir(), folder)
    }

    fn store(self, root: &Path, folder: &Path) -> Result<()> {
        fs::create_dir_all(root)?;
        write_json(&self.preference(root), &folder)
    }
}

pub(super) fn read_project(path: &Path) -> Result<Config> {
    let data = fs::read(path).with_context(|| format!("Read {}", path.display()))?;
    let mut config: Config =
        serde_json::from_slice(&data).with_context(|| format!("Read {}", path.display()))?;
    config.resolve_pack_paths();
    config.validated()
}

pub(super) fn write_project(path: &Path, config: Config) -> Result<()> {
    write_json(path, &config.validated()?).with_context(|| format!("Save {}", path.display()))
}

pub(super) fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let directory = path.parent().context("Missing file directory")?;
    let data = serde_json::to_vec_pretty(value)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(&data)?;
    file.persist(path)?;
    Ok(())
}

// GPUI 0.2 provides an HWND but does not implement display_handle() on Windows.
#[cfg(windows)]
struct DialogOwner<'a>(&'a Window);

#[cfg(windows)]
impl HasWindowHandle for DialogOwner<'_> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        HasWindowHandle::window_handle(self.0)
    }
}

#[cfg(windows)]
impl HasDisplayHandle for DialogOwner<'_> {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}

pub(super) fn dialog(_window: &Window, title: &str, folder: Option<&Path>) -> rfd::AsyncFileDialog {
    let dialog = rfd::AsyncFileDialog::new().set_title(title);
    #[cfg(windows)]
    let dialog = dialog.set_parent(&DialogOwner(_window));
    #[cfg(target_os = "macos")]
    let dialog = dialog.set_parent(_window);
    if let Some(folder) = folder {
        // Pass the user's shell path directly. Canonicalizing a mapped drive can turn it
        // into a verbatim UNC path that the Windows shell cannot use as an initial folder.
        #[cfg(windows)]
        let folder = shell_folder(folder);
        return dialog.set_directory(folder);
    }
    dialog
}

#[cfg(windows)]
fn shell_folder(path: &Path) -> std::borrow::Cow<'_, Path> {
    if let Some(share) = path.to_str().and_then(|p| p.strip_prefix(r"\\?\UNC\")) {
        return PathBuf::from(format!(r"\\{share}")).into();
    }
    path.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_round_trips_after_replacing_an_existing_file() -> Result<()> {
        let root = tempfile::tempdir()?;
        let file = root.path().join("白蓮 project.json");
        let mut project: Config =
            serde_json::from_str(include_str!("../../configs/white_lotus.json"))?;
        write_project(&file, project.clone())?;
        project.sect_name = "Orchid Sisterhood".into();
        write_project(&file, project.clone())?;
        let loaded = read_project(&file)?;
        assert_eq!(
            serde_json::to_value(loaded)?,
            serde_json::to_value(project.validated()?)?
        );
        Ok(())
    }

    #[cfg(windows)]
    #[test]
    fn windows_dialogs_keep_unc_shares_and_mapped_drive_letters() {
        for (source, expected) in [
            (r"Z:\My projects", r"Z:\My projects"),
            (r"\\Mac\Home\My projects", r"\\Mac\Home\My projects"),
            (r"\\?\UNC\Mac\Home\My projects", r"\\Mac\Home\My projects"),
            (r"\\?\UNC\Mac\Home", r"\\Mac\Home"),
        ] {
            assert_eq!(
                shell_folder(Path::new(source)).as_ref(),
                Path::new(expected)
            );
        }
    }

    #[test]
    fn folder_preferences_survive_reopen_independently() -> Result<()> {
        let root = tempfile::tempdir()?;
        let root = root.path();
        let projects = root.join("Shared projects");
        let packs = root.join("Mod exports");
        assert_eq!(Folder::Project.read(root), None);
        Folder::Project.store(root, &projects)?;
        Folder::Export.store(root, &packs)?;
        let other_projects = projects.join("New faction");
        Folder::Project.store(root, &other_projects)?;
        assert_eq!(Folder::Export.read(root), Some(packs.clone()));
        assert_eq!(Folder::Project.read(root), Some(other_projects));
        fs::write(Folder::Project.preference(root), b"malformed")?;
        assert_eq!(Folder::Project.read(root), None);
        assert_eq!(Folder::Export.read(root), Some(packs));
        Ok(())
    }
}
