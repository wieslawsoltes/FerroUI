//! What the application reads of the system: the memory it uses
//! (`Windows.System.MemoryManager`) and the folders of its data
//! (`Windows.Storage.ApplicationData`).

/// Mebibytes of a number of bytes, rounded down.
pub fn mebibytes(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

/// Suggested GPU resource cache size in bytes, one sixteenth of the current
/// application memory limit. A zero or unavailable limit leaves the choice to
/// the renderer. Applications can supply their own renderer options instead.
pub fn suggested_gpu_cache_bytes(limit: Option<u64>) -> Option<i64> {
    limit
        .map(|bytes| bytes / 16)
        .filter(|&cache| cache > 0)
        .map(|cache| cache as i64)
}

#[cfg(windows)]
pub(crate) use imp::{local_cache_folder, local_folder};
#[cfg(windows)]
pub use imp::{app_memory_usage, app_memory_usage_limit, log_app_memory};

#[cfg(windows)]
mod imp {
    use super::mebibytes;
    use crate::interop::win_rt::{factory, take_string};
    use crate::interop::{
        IApplicationDataStatics, IInspectable, IMemoryManagerStatics, IStorageItem,
    };
    use ferroui_microcom::ComPtr;
    use std::path::PathBuf;

    fn memory_manager() -> Option<ComPtr<IMemoryManagerStatics>> {
        factory::<IMemoryManagerStatics>("Windows.System.MemoryManager").ok()
    }

    /// `MemoryManager.AppMemoryUsage`: the bytes of memory the application
    /// uses, as the system counts them against its limit.
    pub fn app_memory_usage() -> Option<u64> {
        memory_manager()?.app_memory_usage().ok()
    }

    /// `MemoryManager.AppMemoryUsageLimit`.
    pub fn app_memory_usage_limit() -> Option<u64> {
        memory_manager()?.app_memory_usage_limit().ok()
    }

    /// Writes a single usage and limit sample to the host's log.
    pub fn log_app_memory(activity: &str) {
        let sample = memory_manager();
        let usage = sample
            .as_ref()
            .and_then(|manager| manager.app_memory_usage().ok());
        let limit = sample
            .as_ref()
            .and_then(|manager| manager.app_memory_usage_limit().ok());
        let display = |bytes: Option<u64>| {
            bytes.map_or_else(
                || "unavailable".to_owned(),
                |bytes| format!("{} MiB", mebibytes(bytes)),
            )
        };
        crate::uwp_log::info(&format!(
            "memory [{activity}]: usage {}, limit {}",
            display(usage),
            display(limit)
        ));
    }

    fn path_of(folder: Option<ComPtr<IInspectable>>) -> Option<PathBuf> {
        let item = folder?.cast::<IStorageItem>().ok()?;
        let path = take_string(item.path().ok()?);
        (!path.is_empty()).then(|| PathBuf::from(path))
    }

    fn application_data() -> Option<ComPtr<crate::interop::IApplicationData>> {
        factory::<IApplicationDataStatics>("Windows.Storage.ApplicationData")
            .ok()?
            .current()
            .ok()
            .flatten()
    }

    /// `ApplicationData.Current.LocalFolder`: the `LocalState` folder of the
    /// package, which Device Portal's file explorer shows.
    pub(crate) fn local_folder() -> Option<PathBuf> {
        path_of(application_data()?.local_folder().ok().flatten())
    }

    /// `ApplicationData.Current.LocalCacheFolder`: the writable cache folder of
    /// the package (`LocalCache`), suitable for shader and pipeline caches.
    pub(crate) fn local_cache_folder() -> Option<PathBuf> {
        let data = application_data()?;
        let data2 = data.cast::<crate::interop::IApplicationData2>().ok()?;
        path_of(data2.local_cache_folder().ok().flatten())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_cache_follows_the_reported_limit() {
        assert_eq!(None, suggested_gpu_cache_bytes(None));
        assert_eq!(None, suggested_gpu_cache_bytes(Some(0)));
        assert_eq!(None, suggested_gpu_cache_bytes(Some(15)));
        assert_eq!(Some(64 << 20), suggested_gpu_cache_bytes(Some(1 << 30)));
        assert_eq!(Some(320 << 20), suggested_gpu_cache_bytes(Some(5 << 30)));
    }

    #[test]
    fn mebibytes_round_down() {
        assert_eq!(0, mebibytes(1024 * 1024 - 1));
        assert_eq!(1, mebibytes(1024 * 1024));
        assert_eq!(1024, mebibytes(1 << 30));
    }
}
