//! Port of `WindowsMountedVolumeInfoProvider.cs`.

use crate::windows_mounted_volume_info_listener::WindowsMountedVolumeInfoListener;
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::platform::{IMountedVolumeInfoProvider, MountedVolumeInfo};
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct WindowsMountedVolumeInfoProvider;

impl IMountedVolumeInfoProvider for WindowsMountedVolumeInfoProvider {
    fn listen(&self, on_changed: Rc<dyn Fn(Vec<MountedVolumeInfo>)>) -> Rc<dyn IDisposable> {
        Rc::new(WindowsMountedVolumeInfoListener::new(on_changed))
    }
}
