use ferroui_platform_core::IDisposable;
use ferroui_platform_core::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_windowing_contracts::platform::{IMountedVolumeInfoProvider, MountedVolumeInfo};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

/// Keeps a collection of mounted volumes equal to the directories of
/// `/Volumes/`, which it reads once a second.
pub(crate) struct MacOSMountedVolumeInfoListener {
    // The timer is not stopped when the listener is disposed, as in the
    // reference: the field is held and never disposed.
    #[allow(dead_code)]
    disposable: Rc<dyn IDisposable>,
    been_disposed: Cell<bool>,
}

impl MacOSMountedVolumeInfoListener {
    pub(crate) fn new(on_changed: Rc<dyn Fn(Vec<MountedVolumeInfo>)>) -> Self {
        let last_volumes: Rc<RefCell<Option<Vec<MountedVolumeInfo>>>> = Rc::new(RefCell::new(None));
        let poll_cb = on_changed.clone();
        let poll_last = last_volumes.clone();
        let disposable = DispatcherTimer::run(
            move || Self::poll(&poll_cb, &poll_last),
            Duration::from_secs(1),
            DispatcherPriority::default(),
        )
        .detach();

        Self::poll(&on_changed, &last_volumes);

        Self { disposable, been_disposed: Cell::new(false) }
    }

    fn poll(
        on_changed: &Rc<dyn Fn(Vec<MountedVolumeInfo>)>,
        last_volumes: &RefCell<Option<Vec<MountedVolumeInfo>>>,
    ) -> bool {
        let mount_vol_infos: Vec<MountedVolumeInfo> = directories("/Volumes/")
            .into_iter()
            .map(|p| MountedVolumeInfo {
                volume_label: Path::new(&p).file_name().map(|name| name.to_string_lossy().into_owned()),
                volume_path: Some(p),
                volume_size_bytes: 0,
            })
            .collect();

        let unchanged = last_volumes.borrow().as_ref() == Some(&mount_vol_infos);
        if !unchanged {
            *last_volumes.borrow_mut() = Some(mount_vol_infos.clone());
            on_changed(mount_vol_infos);
        }
        true
    }
}

/// The directories directly inside `path`, as full paths. A directory that
/// cannot be read has none.
fn directories(path: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .map(|path| path.to_string_lossy().into_owned())
        .collect()
}

impl IDisposable for MacOSMountedVolumeInfoListener {
    fn dispose(&self) {
        if !self.been_disposed.get() {
            self.been_disposed.set(true);
        }
    }
}

/// Lists the mounted volumes of macOS.
#[derive(Default)]
pub(crate) struct MacOSMountedVolumeInfoProvider;

impl IMountedVolumeInfoProvider for MacOSMountedVolumeInfoProvider {
    fn listen(&self, on_changed: Rc<dyn Fn(Vec<MountedVolumeInfo>)>) -> Rc<dyn IDisposable> {
        Rc::new(MacOSMountedVolumeInfoListener::new(on_changed))
    }
}
