//! The dialogs for files that FerroUI draws itself, for .NET (Avalonia.Dialogs): FerroUI.Dialogs shows them for whoever asks a window for its
//! storage. What an application can have of its own there is what a dialog is in, and where the volumes come from.

use ferroui_base::collections::FerroList;
use ferroui_base::reactive::{Disposable, IDisposable};
use ferroui_base::FerroLocator;
use ferroui_capi::shim;
use ferroui_capi::{object_of, FerroHandle, FerroStatus};
use ferroui_controls::platform::{IMountedVolumeInfoProvider, MountedVolumeInfo};
use ferroui_controls::{AppBuilder, Application, ContentControl};
use ferroui_dialogs::{ManagedFileDialogExtensions, ManagedFileDialogOptions};
use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// Makes what a dialog is in: a window, or another control with content.
type Root = unsafe extern "C" fn(owner: *mut c_void) -> FerroHandle;

/// The volumes .NET knows, and the lists of the dialogs that show them.
#[derive(Default)]
struct Volumes {
    mounted: RefCell<Vec<MountedVolumeInfo>>,
    shown: RefCell<Vec<FerroList<MountedVolumeInfo>>>,
}

thread_local! {
    static VOLUMES: Rc<Volumes> = Rc::default();
}

struct ManagedVolumes(Rc<Volumes>);

impl IMountedVolumeInfoProvider for ManagedVolumes {
    fn listen(&self, mounted_drives: FerroList<MountedVolumeInfo>) -> Rc<dyn IDisposable> {
        mounted_drives.add_range(self.0.mounted.borrow().iter().cloned());
        self.0.shown.borrow_mut().push(mounted_drives.clone());
        let volumes = self.0.clone();
        Disposable::create(move || volumes.shown.borrow_mut().retain(|shown| shown != &mounted_drives))
    }
}

/// Has FerroUI draw the dialogs for files, in what `root` makes unless `owner` is null. With `has_volumes` the volumes are those .NET tells
/// ([`ferro_avalonia_mounted_volumes`]). UI thread only.
///
/// # Safety
/// `root` takes `owner` for as long as the application runs.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_managed_dialogs(is_directory_allowed: bool, has_volumes: bool, root: Root, owner: *mut c_void) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        let mut options = ManagedFileDialogOptions::new();
        options.set_allow_directory_selection(is_directory_allowed);
        if has_volumes {
            // Those of a provider before are not those of this one.
            VOLUMES.with(|volumes| volumes.mounted.take());
            options.set_custom_volume_info_provider(Some(Rc::new(ManagedVolumes(VOLUMES.with(Rc::clone)))));
        }
        if !owner.is_null() {
            options.set_content_root_factory(Some(Rc::new(move || {
                // SAFETY: the caller's.
                let made = object_of(unsafe { root(owner) }).and_then(|made| made.cast::<ContentControl>());
                made.unwrap_or_else(ContentControl::new)
            })));
        }
        FerroLocator::current_mutable().bind::<ManagedFileDialogOptions>().to_constant(Rc::new(options));
        // The application runs already: what the builder has for the end of its setup is done now.
        let builder = AppBuilder::configure::<Application>().use_managed_system_dialogs();
        (builder.after_setup_callback())(&builder);
        Ok(())
    })
}

/// The volumes of the dialogs: of each its label, its path and the number of its bytes, with a zero between. UI thread only.
///
/// # Safety
/// `volumes` has `length` bytes of UTF-8.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_mounted_volumes(volumes: *const c_char, length: i64) -> FerroStatus {
    shim::run(|| {
        shim::ui()?;
        // SAFETY: the caller's.
        let texts: Vec<&str> = unsafe { shim::text(volumes, length) }?.split('\0').collect();
        let mounted: Vec<_> = texts
            .chunks_exact(3)
            .map(|one| MountedVolumeInfo { volume_label: Some(one[0].to_owned()), volume_path: Some(one[1].to_owned()), volume_size_bytes: one[2].parse().unwrap_or_default() })
            .collect();
        VOLUMES.with(|volumes| {
            volumes.mounted.replace(mounted.clone());
            // A dialog hears of its list, and may close by it.
            for shown in volumes.shown.borrow().clone() {
                shown.clear();
                shown.add_range(mounted.iter().cloned());
            }
        });
        Ok(())
    })
}
