//! The provider of the mounted volumes for the managed file dialogs (the
//! port of `LinuxMountedVolumeInfoProvider.cs`).

use crate::linux_mounted_volume_info_listener::LinuxMountedVolumeInfoListener;
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::platform::{IMountedVolumeInfoProvider, MountedVolumeInfo};
use std::rc::Rc;

#[derive(Default)]
pub struct LinuxMountedVolumeInfoProvider;

impl LinuxMountedVolumeInfoProvider {
    pub fn new() -> Self {
        Self
    }
}

impl IMountedVolumeInfoProvider for LinuxMountedVolumeInfoProvider {
    fn listen(&self, on_changed: Rc<dyn Fn(Vec<MountedVolumeInfo>)>) -> Rc<dyn IDisposable> {
        LinuxMountedVolumeInfoListener::new(on_changed)
    }
}
