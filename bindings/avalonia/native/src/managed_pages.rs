//! Pages: FerroUI navigates, and tells the pages of .NET what happens to them.

use crate::managed::{peer_data, status_of};
use crate::managed_media::transition_from;
use crate::managed_object::{Form, ManagedObject};
use ferroui_base::animation::IPageTransition;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{BoxedValue, FerroObject, Ref, Upcast};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE};
use ferroui_controls::{NavigationPage, NavigationType, Page};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Display;
use std::future::{poll_fn, Future};
use std::rc::Rc;
use std::task::{Poll, Waker};

/// What happens to a page of .NET. `what`: 0 it is shown, 1 it is about to be left (the answer tells whether it stays), 2 it was left, 3 its
/// navigation is another; for a page that navigates: 4 pushed, 5 popped, 6 popped to the root, 7 inserted, 8 removed, 9 pushed over all,
/// 10 popped from there. `page` and `before` are the .NET objects of other pages.
#[repr(C)]
pub struct FerroPageEvent {
    pub what: i32,
    pub kind: i32,
    pub page: *mut c_void,
    pub before: *mut c_void,
    /// The number .NET answers with later ([`ferro_avalonia_page_answer`]).
    pub question: i64,
    pub parameter_number: u64,
    pub parameter_serial: u64,
}

#[derive(Default)]
struct Answer {
    stays: Cell<Option<bool>>,
    waker: RefCell<Option<Waker>>,
}

ferroui_base::ferro_thread_local! {
    static QUESTIONS: RefCell<HashMap<i64, Rc<Answer>>> = RefCell::new(HashMap::new());
    static LAST: Cell<i64> = const { Cell::new(0) };
}

fn data_of(page: &Ref<Page>) -> *mut c_void {
    let object: &FerroObject = (**page).upcast();
    peer_data(object).unwrap_or(std::ptr::null_mut())
}

fn event(what: i32, kind: NavigationType, page: Option<Ref<Page>>, parameter: Option<BoxedValue>) -> FerroPageEvent {
    let form = parameter.as_ref().and_then(|value| value.downcast_ref::<ManagedObject>()).map_or(Form::default(), ManagedObject::form);
    FerroPageEvent {
        what,
        kind: kind as i32,
        page: page.as_ref().map_or(std::ptr::null_mut(), data_of),
        before: std::ptr::null_mut(),
        question: 0,
        parameter_number: form.number,
        parameter_serial: form.serial,
    }
}

/// Tells .NET what happens to a page: `event` gets `data` and answers 1 for a page that stays, and 2 for one that answers later. UI thread
/// only.
///
/// # Safety
/// `event` can be called with `data` as long as the page lives.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_page_watch(page: FerroHandle, data: *mut c_void, event: unsafe extern "C" fn(*mut c_void, *const FerroPageEvent) -> i32) -> FerroStatus {
    let Some(page) = object_of(page).and_then(|object| object.cast::<Page>()) else {
        return FERRO_BAD_HANDLE;
    };
    // SAFETY: the caller's.
    let tell = move |what: FerroPageEvent| unsafe { event(data, &what) };
    status_of(|| watch(&page, tell))
}

fn watch(page: &Ref<Page>, tell: impl Fn(FerroPageEvent) -> i32 + Copy + 'static) {
    page.navigated_to(move |args| {
        tell(event(0, args.navigation_type(), args.previous_page(), args.parameter()));
    })
    .detach();
    page.navigated_from(move |args| {
        tell(event(2, args.navigation_type(), args.destination_page(), args.parameter()));
    })
    .detach();
    page.navigating(move |args| {
        let args = args.clone();
        Box::pin(async move {
            let answer = Rc::new(Answer::default());
            let question = LAST.with(|last| last.replace(last.get() + 1)) + 1;
            QUESTIONS.with(|all| all.borrow_mut().insert(question, answer.clone()));
            let mut what = event(1, args.navigation_type(), args.destination_page(), args.parameter());
            what.question = question;
            let now = tell(what);
            let stays = if now == 2 {
                poll_fn(|context| match answer.stays.get() {
                    Some(stays) => Poll::Ready(stays),
                    None => {
                        answer.waker.replace(Some(context.waker().clone()));
                        Poll::Pending
                    }
                })
                .await
            } else {
                now == 1
            };
            QUESTIONS.with(|all| all.borrow_mut().remove(&question));
            if stays {
                args.set_cancel(true);
            }
        })
    })
    .detach();
    page.property_changed(move |change| {
        if change.property() == Page::navigation_property().as_property() {
            tell(event(3, NavigationType::Push, None, None));
        }
    })
    .detach();
    let Some(owner) = page.cast_ref::<NavigationPage>() else { return };
    owner.pushed(move |args| { tell(event(4, args.navigation_type(), Some(args.page()), args.parameter())); }).detach();
    owner.popped(move |args| { tell(event(5, args.navigation_type(), Some(args.page()), args.parameter())); }).detach();
    owner.popped_to_root(move |args| { tell(event(6, args.navigation_type(), Some(args.page()), args.parameter())); }).detach();
    owner
        .page_inserted(move |args| {
            let mut what = event(7, NavigationType::Insert, Some(args.page()), None);
            what.before = data_of(&args.before());
            tell(what);
        })
        .detach();
    owner.page_removed(move |args| { tell(event(8, NavigationType::Remove, Some(args.page()), None)); }).detach();
    owner.modal_pushed(move |args| { tell(event(9, NavigationType::Push, Some(args.modal()), None)); }).detach();
    owner.modal_popped(move |args| { tell(event(10, NavigationType::Pop, Some(args.modal()), None)); }).detach();
}

/// Answers a question of [`FerroPageEvent`]: whether the page stays. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_page_answer(question: i64, stays: bool) {
    let Some(answer) = QUESTIONS.with(|all| all.borrow().get(&question).cloned()) else { return };
    answer.stays.set(Some(stays));
    if let Some(waker) = answer.waker.take() {
        waker.wake();
    }
}

/// Navigates. `what`: 0 pushes `page`, 1 pops, 2 pops to the root, 3 pops to `page`, 4 pushes `page` over all, 5 pops the top one from there,
/// 6 pops all from there, 7 replaces the top by `page`, 8 inserts `page` before `before`, 9 removes `page`. With `animates` the transition is
/// the one of `text` (the lines of `ferro_avalonia_set_transition`), none for an empty one; else it is that of the owner. `done` gets `state`,
/// the .NET object of the page that was popped, and the text of an error. UI thread only.
///
/// # Safety
/// `text` has `length` bytes; `done` can be called with `state` once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_page_go(
    owner: FerroHandle,
    what: i32,
    page: FerroHandle,
    before: FerroHandle,
    animates: bool,
    text: *const u8,
    length: i64,
    parameter_number: u64,
    parameter_serial: u64,
    state: *mut c_void,
    done: unsafe extern "C" fn(*mut c_void, *mut c_void, *const u8, i64),
) -> FerroStatus {
    let Some(owner) = object_of(owner).and_then(|object| object.cast::<NavigationPage>()) else {
        return FERRO_BAD_HANDLE;
    };
    let page_of = |handle| object_of(handle).and_then(|object| object.cast::<Page>());
    let (page, before) = (page_of(page), page_of(before));
    // SAFETY: the caller's.
    let given = animates.then(|| unsafe { transition_from(text, length) });
    let parameter = (parameter_number != 0).then(|| {
        let value: BoxedValue = Rc::new(ManagedObject::new(Form { number: parameter_number, serial: parameter_serial }));
        value
    });
    let end = move |popped: Option<Ref<Page>>, error: &str| {
        // SAFETY: the caller's.
        unsafe { done(state, popped.as_ref().map_or(std::ptr::null_mut(), data_of), error.as_ptr(), error.len() as i64) }
    };
    let own = || given.clone().unwrap_or_else(|| owner.page_transition());
    let over: fn(&NavigationPage) -> Option<Rc<dyn IPageTransition>> = NavigationPage::modal_transition;
    let own_over = || given.clone().unwrap_or_else(|| over(&owner));
    status_of(|| match (what, page, before) {
        (0, Some(page), _) => after(owner.push_async_with_parameter(page, own(), parameter), |()| None, end),
        (1, ..) => after(owner.pop_async_with_transition(own()), |popped| popped, end),
        (2, ..) => after(owner.pop_to_root_async_with_transition(own()), |()| None, end),
        (3, Some(page), _) => after(owner.pop_to_page_async_with_transition(page, own()), |()| None, end),
        (4, Some(page), _) => after(owner.push_modal_async_with_parameter(page, own_over(), parameter), |()| None, end),
        (5, ..) => after(owner.pop_modal_async_with_transition(own_over()), |popped| popped, end),
        (6, ..) => after(owner.pop_all_modals_async_with_transition(own_over()), |()| None, end),
        (7, Some(page), _) => after(owner.replace_async_with_parameter(page, own(), parameter), |()| None, end),
        (8, Some(page), Some(before)) => {
            owner.insert_page(page, before);
            end(None, "");
        }
        (9, Some(page), _) => {
            owner.remove_page(page);
            end(None, "");
        }
        _ => end(None, "There is no such page."),
    })
}

/// Tells the end of a navigation: at once where there is nothing to wait for.
fn after<T: 'static, E: Display + 'static>(going: impl Future<Output = Result<T, E>> + 'static, popped: fn(T) -> Option<Ref<Page>>, end: impl Fn(Option<Ref<Page>>, &str) + 'static) {
    let told = async move {
        match going.await {
            Ok(result) => end(popped(result), ""),
            Err(error) => end(None, &error.to_string()),
        }
    };
    drop(Dispatcher::current_dispatcher().start_local(told));
}

/// Writes the .NET objects of the pages of a stack, with `over` of those over all: how many there are; without room for them nothing is
/// written. UI thread only.
///
/// # Safety
/// `pages` has room for `capacity`.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_page_stack(owner: FerroHandle, over: bool, pages: *mut *mut c_void, capacity: i32) -> i32 {
    let Some(owner) = object_of(owner).and_then(|object| object.cast::<NavigationPage>()) else {
        return 0;
    };
    let stack = if over { owner.modal_stack() } else { owner.navigation_stack() };
    if usize::try_from(capacity).is_ok_and(|capacity| capacity >= stack.len()) {
        for (at, page) in stack.iter().enumerate() {
            // SAFETY: the caller's.
            unsafe { pages.add(at).write(data_of(page)) };
        }
    }
    stack.len() as i32
}
