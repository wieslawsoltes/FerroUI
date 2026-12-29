//! The contracts of the file dialogs of a platform.

mod managed_storage_fallback;

pub use ferroui_windowing_contracts::storage::{
    IMountedVolumeInfoProvider, IStorageProviderFactory, ManagedSystemDialogsPreference, MountedVolumeInfo,
    MANAGED_STORAGE_FALLBACK_KEY,
};
pub use managed_storage_fallback::{managed_storage_fallback, ManagedStorageFallbackFactory};

#[cfg(test)]
mod tests {
    use super::*;

    // --- not from upstream ---

    #[test]
    fn mounted_volume_info_compares_by_value_and_treats_a_missing_label_as_empty() {
        let volume = |label: Option<&str>, path: Option<&str>, size| MountedVolumeInfo {
            volume_label: label.map(str::to_owned),
            volume_path: path.map(str::to_owned),
            volume_size_bytes: size,
        };

        assert_eq!(volume(Some("Data"), Some("/mnt/data"), 10), volume(Some("Data"), Some("/mnt/data"), 10));
        assert_eq!(volume(None, Some("/mnt/data"), 10), volume(Some(""), Some("/mnt/data"), 10));
        assert_ne!(volume(Some("Data"), Some("/mnt/data"), 10), volume(Some("Data"), Some("/mnt/data"), 11));
        assert_ne!(volume(Some("Data"), Some("/mnt/data"), 10), volume(Some("Data"), None, 10));
        assert_ne!(volume(Some("Data"), Some("/mnt/data"), 10), volume(Some("Other"), Some("/mnt/data"), 10));
        assert_eq!(MountedVolumeInfo::default(), volume(None, None, 0));
    }
}
