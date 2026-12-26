use super::MountedVolumeInfo;
use ferroui_platform_core::IDisposable;
use std::rc::Rc;

/// Defines a platform-specific mount volumes info provider implementation.
///
/// Decoupled from `FerroList`: invokes `on_changed` with the updated list of
/// mounted volumes until the returned disposable handle is disposed.
pub trait IMountedVolumeInfoProvider {
    /// Listens to any changes in volume mounts and forwards snapshots of the
    /// mounted volumes to `on_changed`, until the returned handle is disposed.
    fn listen(&self, on_changed: Rc<dyn Fn(Vec<MountedVolumeInfo>)>) -> Rc<dyn IDisposable>;
}
