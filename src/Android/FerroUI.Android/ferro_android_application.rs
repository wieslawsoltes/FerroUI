//! The application of the system: where the platform (or full UI application) is set up.
//!
//! The reference is a generic class an application derives its application
//! class from, with two overridable members that make the application
//! builder. Here the application class is a class of the Java layer
//! (`FerroApplication`), which loads the library of the application, and
//! the initializer is registered via [`on_load_standalone`](crate::on_load_standalone)
//! (or via `ferroui_platform_integration::android::android_application!`).

use crate::interop::java::JavaObject;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static APPLICATION: OnceLock<JavaObject> = OnceLock::new();
static INITIALIZER: OnceLock<fn()> = OnceLock::new();
static INITIALIZED: AtomicBool = AtomicBool::new(false);

/// The application of the system.
pub struct FerroAndroidApplication;

impl FerroAndroidApplication {
    /// Registers the callback invoked when `FerroApplication.onCreate` runs.
    ///
    /// Standalone applications register a function that initializes [`AndroidPlatform`](crate::AndroidPlatform)
    /// directly; full FerroUI applications use `ferroui_platform_integration::android::android_application!`
    /// which sets up `AppBuilder` and `ApplicationLifetime`.
    pub fn set_initializer(init: fn()) {
        let _ = INITIALIZER.set(init);
    }

    /// Whether `FerroApplication.onCreate` has initialized the application.
    pub fn is_initialized() -> bool {
        INITIALIZED.load(Ordering::Acquire)
    }

    /// The application object of the system, which is its application
    /// context (`Application.Context`).
    ///
    /// # Panics
    /// Panics before the application was created.
    pub fn context() -> JavaObject {
        match APPLICATION.get() {
            Some(application) => application.clone(),
            None => panic!("The application of the system was not created yet."),
        }
    }

    /// The application context; `None` before the application was created.
    pub fn try_context() -> Option<JavaObject> {
        APPLICATION.get().cloned()
    }

    /// `onCreate` of the application class.
    pub(crate) fn on_create(application: JavaObject) {
        let _ = APPLICATION.set(application);
        let Some(init) = INITIALIZER.get() else {
            panic!(
                "The library has no application initializer: write \
                 `ferroui_platform_integration::android_application!(build)` or \
                 `ferroui_android::android_standalone_application!(init)`."
            );
        };
        init();
        INITIALIZED.store(true, Ordering::Release);
    }
}
