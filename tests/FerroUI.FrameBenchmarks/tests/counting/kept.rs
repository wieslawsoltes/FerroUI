//! What a process keeps for its next start: the pipelines the device made for it, which the framework
//! writes into a folder of the application (`FERROUI_SHADER_CACHE_DIR`; without it, one among the caches
//! of the user). A count must not depend on the programs that ran before it, and must not leave
//! anything among those caches, so every process of the benchmarks has a folder of its own, empty when
//! it starts, unless the environment names one. What a second start finds in it is a benchmark of its
//! own (`frames.rs`, `measure_starts_again`). The system keeps shaders as well, for all programs, and
//! nobody can take those away from a process.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The variable that names the folder.
pub const FOLDER: &str = "FERROUI_SHADER_CACHE_DIR";

/// A folder that is empty when it is made and gone when this is dropped.
pub struct Folder(PathBuf);

impl Folder {
    pub fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("ferroui-gate-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap_or_else(|error| panic!("no folder for what a process keeps, {}: {error}", path.display()));
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Gives this process a folder of its own, before it has a device, when the environment names none. It
/// stays until [`take_away`].
pub fn own_folder() {
    static OWN: OnceLock<()> = OnceLock::new();
    OWN.get_or_init(|| {
        if std::env::var_os(FOLDER).is_none() {
            let folder = Folder::new("kept");
            std::env::set_var(FOLDER, folder.path());
            // The threads of the device write into it until the process ends.
            *OWNED.lock().unwrap_or_else(|error| error.into_inner()) = Some(folder);
        }
    });
}

static OWNED: std::sync::Mutex<Option<Folder>> = std::sync::Mutex::new(None);

/// Waits, between the frames of the warm-up and those that are measured, until the pipelines the
/// warm-up made are written: that is work of a start, done once and a moment after the last pipeline,
/// on a thread of its own. In the frames of a small scene it would be most of what they count, in
/// those of a large one it is over before them.
pub fn wait_until_written() {
    if super::draws_on_a_gpu() {
        std::thread::sleep(WRITTEN_AFTER);
    }
}

/// The framework writes them four tenths of a second after the last one was made.
const WRITTEN_AFTER: std::time::Duration = std::time::Duration::from_millis(700);

/// Takes the folder of this process away, after the last frame.
pub fn take_away() {
    drop(OWNED.lock().unwrap_or_else(|error| error.into_inner()).take());
}
