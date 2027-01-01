//! The desktop entry of the process: what a desktop knows the application by. The notification
//! server groups the notifications of an application by it, and a dock finds the icon a badge
//! belongs to.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// What the environment says about the desktop entry of the process.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DesktopEntryHints {
    /// `FLATPAK_ID`: the application ID, which is the name of the entry.
    pub(crate) flatpak_id: Option<String>,
    /// The entry the process was started from (`GIO_LAUNCHED_DESKTOP_FILE`), when it was this
    /// process (`GIO_LAUNCHED_DESKTOP_FILE_PID`) and not one that started it.
    pub(crate) launched_file: Option<PathBuf>,
    /// The entry a Snap names for its application (`BAMF_DESKTOP_FILE_HINT`).
    pub(crate) snap_file: Option<PathBuf>,
    /// The name of the executable.
    pub(crate) executable: Option<String>,
    /// The directories of the data of applications (`XDG_DATA_HOME`, `XDG_DATA_DIRS`).
    pub(crate) data_directories: Vec<PathBuf>,
}

impl DesktopEntryHints {
    fn of_process() -> Self {
        let text = |name: &str| std::env::var(name).ok().filter(|value| !value.trim().is_empty());
        let launched_here = text("GIO_LAUNCHED_DESKTOP_FILE_PID").and_then(|pid| pid.parse().ok()) == Some(std::process::id());
        Self {
            flatpak_id: text("FLATPAK_ID"),
            launched_file: text("GIO_LAUNCHED_DESKTOP_FILE").filter(|_| launched_here).map(PathBuf::from),
            snap_file: text("BAMF_DESKTOP_FILE_HINT").map(PathBuf::from),
            executable: std::env::current_exe()
                .ok()
                .and_then(|path| path.file_stem().map(|stem| stem.to_string_lossy().into_owned())),
            data_directories: data_directories(
                std::env::var_os("XDG_DATA_HOME"),
                std::env::var_os("HOME"),
                std::env::var_os("XDG_DATA_DIRS"),
            ),
        }
    }

    /// The name of the entry, without `.desktop`: the one the sandbox or the launcher names, else
    /// the installed entry with the name of the executable.
    pub(crate) fn desktop_entry(&self) -> Option<String> {
        self.flatpak_id
            .clone()
            .or_else(|| self.launched_file.as_deref().and_then(entry_name))
            .or_else(|| self.snap_file.as_deref().and_then(entry_name))
            .or_else(|| {
                let executable = self.executable.as_ref()?;
                let file = format!("{executable}.desktop");
                let installed = self.data_directories.iter().any(|data| data.join("applications").join(&file).is_file());
                installed.then(|| executable.clone())
            })
    }
}

/// The name of the desktop entry of the process, without `.desktop`; `None` for a process the
/// desktop knows no entry of.
pub(crate) fn desktop_entry_of_process() -> Option<String> {
    DesktopEntryHints::of_process().desktop_entry()
}

/// The name of an entry from the path of its file.
fn entry_name(file: &Path) -> Option<String> {
    let name = file.file_name()?.to_str()?.strip_suffix(".desktop")?;
    (!name.is_empty()).then(|| name.to_string())
}

/// The directories of the data of applications, with the defaults of the base directory
/// specification.
fn data_directories(data_home: Option<OsString>, home: Option<OsString>, data_dirs: Option<OsString>) -> Vec<PathBuf> {
    let set = |value: Option<OsString>| value.filter(|value| !value.is_empty());
    let data_home = set(data_home).map(PathBuf::from).or_else(|| set(home).map(|home| Path::new(&home).join(".local/share")));
    let data_dirs = set(data_dirs).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    data_home.into_iter().chain(std::env::split_paths(&data_dirs)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_and_the_launcher_name_the_entry() {
        let hints = DesktopEntryHints {
            launched_file: Some("/usr/share/applications/org.example.Chat.desktop".into()),
            snap_file: Some("/var/lib/snapd/desktop/applications/chat_chat.desktop".into()),
            executable: Some("chat".into()),
            ..DesktopEntryHints::default()
        };
        assert_eq!(hints.desktop_entry().as_deref(), Some("org.example.Chat"));
        let flatpak = DesktopEntryHints { flatpak_id: Some("org.example.Sandbox".into()), ..hints.clone() };
        assert_eq!(flatpak.desktop_entry().as_deref(), Some("org.example.Sandbox"));
        let snap = DesktopEntryHints { launched_file: None, ..hints };
        assert_eq!(snap.desktop_entry().as_deref(), Some("chat_chat"));
    }

    #[test]
    fn an_installed_entry_has_the_name_of_the_executable() {
        let data = std::env::temp_dir().join(format!("ferroui-desktop-entry-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(data.join("applications")).unwrap();
        let hints = DesktopEntryHints {
            executable: Some("chat".into()),
            data_directories: vec!["/nonexistent".into(), data.clone()],
            ..DesktopEntryHints::default()
        };
        assert_eq!(hints.desktop_entry(), None);
        std::fs::write(data.join("applications/chat.desktop"), "[Desktop Entry]\n").unwrap();
        assert_eq!(hints.desktop_entry().as_deref(), Some("chat"));
        std::fs::remove_dir_all(&data).unwrap();
    }

    #[test]
    fn the_data_directories_have_the_defaults_of_the_specification() {
        assert_eq!(
            data_directories(None, Some("/home/user".into()), None),
            [PathBuf::from("/home/user/.local/share"), "/usr/local/share".into(), "/usr/share".into()]
        );
        assert_eq!(
            data_directories(Some("/data".into()), Some("/home/user".into()), Some("/a:/b".into())),
            [PathBuf::from("/data"), "/a".into(), "/b".into()]
        );
        assert_eq!(data_directories(Some("".into()), None, Some("/a".into())), [PathBuf::from("/a")]);
    }
}
