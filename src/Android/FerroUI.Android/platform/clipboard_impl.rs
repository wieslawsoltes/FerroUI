//! The clipboard of the system.

use super::clip_data_to_data_transfer_wrapper::ClipDataToDataTransferWrapper;
use super::specific::helpers::clip_data_helper::{ClipDataHelper, CLIP_DATA};
use crate::interop::java::{
    call_object, call_static_object, call_void, new_object, JavaClass, JavaObject, JavaRef, JavaValue,
};
use crate::interop::java_callback::JavaCallback;
use crate::interop::natives::sdk_int;
use ferroui_windowing_contracts::input::platform::{
    ClipboardError, IClipboardChangeImpl, IClipboardImpl, OwnClipboardChanges, PlatformDataTransfer,
};
use ferroui_windowing_contracts::input::{IAsyncDataTransfer, LocalBoxFuture};
use ferroui_platform_core::{Disposable, Subscription};
use std::panic::{catch_unwind, resume_unwind, AssertUnwindSafe};
use std::rc::Rc;

const CHANGE_LISTENER: &str = "org/ferroui/android/ClipboardChangeListener";
const LISTENER_SIGNATURE: &str = "(Landroid/content/ClipboardManager$OnPrimaryClipChangedListener;)V";

/// Runs `operation` now and returns its outcome as a completed future; a
/// panic (an exception of a call into the system) is raised when the
/// future is awaited, like a faulted task.
fn completed<T: 'static>(
    operation: impl FnOnce() -> Result<T, ClipboardError>,
) -> LocalBoxFuture<Result<T, ClipboardError>> {
    // Boundary (#567): a catch that raises the same panic again when the future is awaited,
    // not an error flow: the errors of the clipboard are values.
    match catch_unwind(AssertUnwindSafe(operation)) {
        Ok(value) => Box::pin(std::future::ready(value)),
        Err(payload) => Box::pin(async move { resume_unwind(payload) }),
    }
}

pub(crate) struct ClipboardImpl {
    clipboard_manager: Option<JavaObject>,
    context: Option<JavaObject>,
    /// The changes this clipboard makes, reported while the application listens: the platform
    /// does not tell this one of the changes of other applications.
    own_changes: OwnClipboardChanges,
}

impl ClipboardImpl {
    /// The clipboard of `context` (`context.GetSystemService(Context.ClipboardService)`).
    pub fn new(context: &JavaObject) -> Rc<ClipboardImpl> {
        let clipboard_manager = call_object(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[JavaValue::String("clipboard")],
        )
        .map(|manager| manager.to_global());
        Rc::new(ClipboardImpl {
            clipboard_manager,
            context: Some(context.clone()),
            own_changes: OwnClipboardChanges::default(),
        })
    }

    fn try_get_data(&self) -> Option<Rc<PlatformDataTransfer>> {
        let clip_data = call_object(
            self.clipboard_manager.as_ref()?,
            "getPrimaryClip",
            "()Landroid/content/ClipData;",
            &[],
        )?;
        Some(ClipDataToDataTransferWrapper::new(clip_data.to_global(), self.context.clone()))
    }

    async fn set_data(
        clipboard_manager: Option<JavaObject>,
        data_transfer: Rc<dyn IAsyncDataTransfer>,
    ) -> Result<(), ClipboardError> {
        let Some(clipboard_manager) = clipboard_manager else {
            return Ok(());
        };

        let Some(clip_data) = ClipDataHelper::get_clip_data(data_transfer).await? else {
            Self::clear(Some(&clipboard_manager));
            return Ok(());
        };

        call_void(
            &clipboard_manager,
            "setPrimaryClip",
            "(Landroid/content/ClipData;)V",
            &[JavaValue::Object(Some(&clip_data))],
        );
        Ok(())
    }

    fn clear(clipboard_manager: Option<&JavaObject>) {
        let Some(clipboard_manager) = clipboard_manager else {
            return;
        };

        if sdk_int() >= 28 {
            call_void(clipboard_manager, "clearPrimaryClip", "()V", &[]);
        } else {
            let empty = crate::interop::java::new_string("");
            let clip_data = call_static_object(
                &JavaClass::find(CLIP_DATA),
                "newPlainText",
                "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
                &[JavaValue::Object(None), JavaValue::Object(Some(&empty))],
            );
            call_void(
                clipboard_manager,
                "setPrimaryClip",
                "(Landroid/content/ClipData;)V",
                &[JavaValue::Object(clip_data.as_ref().map(|clip_data| clip_data as &dyn JavaRef))],
            );
        }
    }
}

impl IClipboardChangeImpl for ClipboardImpl {
    // ClipboardManager.addPrimaryClipChangedListener: the system calls the listener on the main
    // thread for every change of the primary clip, this application's own included, while the
    // application is in the foreground (Android 10 and newer). Without the clipboard manager or the
    // listener class the clipboard reports the changes it makes itself (OwnClipboardChanges).
    fn subscribe_content_changed(&self, handler: Rc<dyn Fn()>) -> Subscription {
        let (Some(manager), Some(class)) = (self.clipboard_manager.clone(), JavaClass::try_find(CHANGE_LISTENER)) else {
            return self.own_changes.subscribe(handler);
        };
        let callback = JavaCallback::new(move |_| {
            handler();
            true
        });
        let listener = new_object(&class, "(J)V", &[JavaValue::Long(callback.handle())]).to_global();
        call_void(&manager, "addPrimaryClipChangedListener", LISTENER_SIGNATURE, &[JavaValue::Object(Some(&listener))]);
        Subscription::new(Disposable::create(move || {
            call_void(&manager, "removePrimaryClipChangedListener", LISTENER_SIGNATURE, &[JavaValue::Object(Some(&listener))]);
            drop(callback);
        }))
    }

    fn reports_other_applications(&self) -> bool {
        self.clipboard_manager.is_some() && JavaClass::try_find(CHANGE_LISTENER).is_some()
    }
}

impl IClipboardImpl for ClipboardImpl {
    fn try_get_data_async(&self) -> LocalBoxFuture<Result<Option<Rc<dyn IAsyncDataTransfer>>, ClipboardError>> {
        completed(|| Ok(self.try_get_data().map(|data| data as Rc<dyn IAsyncDataTransfer>)))
    }

    // The reports of `own_changes` reach a handler only when the system listener is not used:
    // the listener reports these changes itself.
    fn set_data_async(&self, data_transfer: Rc<dyn IAsyncDataTransfer>) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.own_changes.report(Box::pin(Self::set_data(self.clipboard_manager.clone(), data_transfer)))
    }

    fn clear_async(&self) -> LocalBoxFuture<Result<(), ClipboardError>> {
        self.own_changes.report(completed(|| {
            Self::clear(self.clipboard_manager.as_ref());
            Ok(())
        }))
    }

    fn as_clipboard_change_impl(&self) -> Option<&dyn IClipboardChangeImpl> {
        Some(self)
    }
}
