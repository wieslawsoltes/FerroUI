use crate::i_activity_result_handler::IActivityResultHandler;
use crate::i_android_navigation_service::IActivityNavigationService;
use ferroui_platform_core::IDisposable;
use ferroui_platform_core::BoxedValue;
use ferroui_windowing_contracts::platform::ActivatedEventArgs;
use std::rc::Rc;

/// An activity that shows content of the framework.
pub trait IFerroActivity: IActivityResultHandler + IActivityNavigationService {
    /// The content of the view of the activity.
    fn content(&self) -> Option<BoxedValue>;

    /// Sets the content of the view of the activity.
    fn set_content(&self, value: Option<BoxedValue>);

    /// Raised when the activity is started or receives an intent.
    ///
    /// Disposing the returned value removes the handler.
    fn activated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable>;

    /// Raised when the activity is stopped.
    ///
    /// Disposing the returned value removes the handler.
    fn deactivated(&self, handler: Rc<dyn Fn(&ActivatedEventArgs)>) -> Rc<dyn IDisposable>;

    /// `(activity as Activity)?.MoveTaskToBack(nonRoot)`: moves the task of
    /// the activity to the back of the activity stack, when the object
    /// behind the contract is an activity of the system.
    fn move_task_to_back(&self, _non_root: bool) -> bool {
        false
    }

    /// The number of the activity object of this backend, when the object
    /// behind the contract is one: what tells two activities apart (the
    /// reference compares the objects).
    fn as_ferro_activity_handle(&self) -> Option<i64> {
        None
    }
}
