//! The main activity of an application: its view shows the main view of
//! the application lifetime.
//!
//! The reference derives the class from the activity class and overrides
//! three members. Here the main activity is an activity that states it is
//! the main one (`FerroMainActivity` of the Java layer), and the three
//! overrides are the functions of this file, which the activity calls
//! where the reference dispatches to the override.

use crate::ferro_activity::FerroActivity;
use crate::ferro_android_application::FerroAndroidApplication;
use crate::ferro_view::FerroView;
use crate::i_ferro_activity::IFerroActivity;
use crate::platform::AndroidActivatableLifetime;
use ferroui_platform_core::{BoxedValue, FerroLocator, LocatorExtensions};
use std::cell::RefCell;
use std::rc::Rc;

/// Factory supplying the initial content for a [`FerroMainActivity`]'s view.
pub type AndroidMainViewFactory = Rc<dyn Fn() -> Option<BoxedValue>>;

ferroui_platform_core::ferro_thread_local! {
    static MAIN_VIEW_FACTORY: RefCell<Option<AndroidMainViewFactory>> = const { RefCell::new(None) };
}

/// Registers (or clears) the factory invoked by [`FerroMainActivity`] to produce initial content.
pub fn register_android_main_view_factory(factory: Option<AndroidMainViewFactory>) {
    MAIN_VIEW_FACTORY.with(|slot| *slot.borrow_mut() = factory);
}

/// The overrides of the main activity.
pub struct FerroMainActivity;

impl FerroMainActivity {
    pub(crate) fn initialize_ferro_view(activity: &Rc<FerroActivity>, initial_content: Option<BoxedValue>) {
        if FerroAndroidApplication::is_initialized() {
            let initial_content = initial_content
                .or_else(|| MAIN_VIEW_FACTORY.with(|slot| slot.borrow().clone()).and_then(|factory| factory()));

            activity.set_view(Some(FerroView::new(activity.java_object())));

            if initial_content.is_some() {
                activity.set_content(initial_content);
            } else {
                activity.attach_content_view();
            }
        }

        if activity.view().is_none() {
            panic!("Unknown error: the initialization of the view has failed.");
        }
    }

    pub(crate) fn on_resume(activity: &Rc<FerroActivity>) {
        if let Some(activatable_lifetime) = FerroLocator::current().get_service::<AndroidActivatableLifetime>() {
            let activity: Rc<dyn IFerroActivity> = activity.clone();
            activatable_lifetime.set_current_main_activity(Some(activity));
        }
    }

    pub(crate) fn on_destroy(activity: &Rc<FerroActivity>) {
        if let Some(activatable_lifetime) = FerroLocator::current().get_service::<AndroidActivatableLifetime>() {
            let is_current = activatable_lifetime.current_main_activity().is_some_and(|current| {
                current.as_ferro_activity_handle().is_some()
                    && current.as_ferro_activity_handle() == activity.as_ferro_activity_handle()
            });
            if is_current {
                activatable_lifetime.set_current_main_activity(None);
            }
        }
    }
}
