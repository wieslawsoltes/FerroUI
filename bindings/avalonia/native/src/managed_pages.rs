//! Pages: FerroUI navigates, and tells the pages of .NET what happens to them.

use crate::managed::{peer_data, status_of};
use crate::managed_media::transition_from;
use crate::managed_object::{Form, ManagedObject};
use ferroui_base::animation::{IPageTransition, IProgressPageTransition, PageTransitionItem};
use ferroui_base::threading::{CancellationToken, Dispatcher, JoinHandle};
use ferroui_base::{BoxedValue, FerroObject, Ref, Upcast, Visual};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_controls::{INavigation, NavigationPage, NavigationType, Page};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::c_void;
use std::fmt::Display;
use std::future::{poll_fn, Future};
use std::rc::Rc;
use std::task::{Poll, Waker};

/// What happens to a page of .NET. `what`: 0 it is shown, 1 it is about to be left (the answer tells whether it stays), 2 it was left, 3 its
/// navigation is another (`kind` 1) or none, 11 `page` is its current one, 12 the element `page` is a logical child now, 13 not any more; for a page that navigates: 4 pushed, 5 popped, 6 popped to the root, 7 inserted, 8 removed, 9 pushed over all,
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
    static TRANSITIONS: Cell<Option<(StartTransition, CancelTransition, UpdateTransition)>> = const { Cell::new(None) };
    /// The transitions .NET runs.
    static RUNNING: RefCell<HashMap<i64, CancellationToken>> = RefCell::new(HashMap::new());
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

/// Asks .NET: `ask` gets the number of the question and answers at once with 0 or 1, or with 2 for later.
async fn asked(ask: impl FnOnce(i64) -> i32) -> bool {
    let answer = Rc::new(Answer::default());
    let question = LAST.with(|last| last.replace(last.get() + 1)) + 1;
    QUESTIONS.with(|all| all.borrow_mut().insert(question, answer.clone()));
    let now = ask(question);
    let result = if now == 2 {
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
    result
}

type StartTransition = unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32, i64) -> i32;
type CancelTransition = unsafe extern "C" fn(i64);
type UpdateTransition = unsafe extern "C" fn(*mut c_void, *const FerroPageProgress);

/// How far a transition is that follows a drag. With a `count` of -1 the element `from` is given back as it was.
#[repr(C)]
pub struct FerroPageProgress {
    pub progress: f64,
    pub page_length: f64,
    /// The .NET objects of the elements that go and come.
    pub from: *mut c_void,
    pub to: *mut c_void,
    pub forward: i32,
    pub count: i32,
    /// The pages in view.
    pub items: *const FerroPageItem,
}

/// A page in view: its .NET object, its index and how many pages it is from the middle.
#[repr(C)]
pub struct FerroPageItem {
    pub page: *mut c_void,
    pub offset: f64,
    pub index: i64,
}

/// Sets what runs the transitions applications write: `start` gets the weak handle of one, the .NET objects of the elements that go and
/// come, 1 for forwards, and the number .NET answers with ([`ferro_avalonia_page_answer`]) where it returns 2; `cancel` gets that number; `update` gets the
/// progress of one that follows a drag.
/// UI thread only.
///
/// # Safety
/// They can be called as long as the process lives.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transitions(
    start: unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void, i32, i64) -> i32,
    cancel: unsafe extern "C" fn(i64),
    update: unsafe extern "C" fn(*mut c_void, *const FerroPageProgress),
) {
    TRANSITIONS.with(|all| all.set(Some((start, cancel, update))));
}

/// A transition an application wrote, by its weak handle: who has it keeps it there.
pub(crate) struct ManagedTransition {
    pub transition: usize,
    /// Whether it follows a drag.
    pub has_progress: bool,
}

fn data_of_visual(element: Option<&Ref<Visual>>) -> *mut c_void {
    element.map_or(std::ptr::null_mut(), |element| {
        let object: &FerroObject = (**element).upcast();
        peer_data(object).unwrap_or(std::ptr::null_mut())
    })
}

impl ManagedTransition {
    fn tell(&self, progress: &FerroPageProgress) {
        if let Some((_, _, update)) = TRANSITIONS.with(Cell::get) {
            // SAFETY: as `ferro_avalonia_transitions` says; the progress lives through the call.
            unsafe { update(self.transition as *mut c_void, progress) };
        }
    }
}

impl IProgressPageTransition for ManagedTransition {
    fn update(&self, progress: f64, from: Option<&Ref<Visual>>, to: Option<&Ref<Visual>>, forward: bool, page_length: f64, visible_items: &[PageTransitionItem]) {
        let items: Vec<FerroPageItem> = visible_items
            .iter()
            .map(|item| FerroPageItem { page: data_of_visual(Some(&item.visual)), offset: item.viewport_center_offset, index: i64::from(item.index) })
            .collect();
        self.tell(&FerroPageProgress {
            progress,
            page_length,
            from: data_of_visual(from),
            to: data_of_visual(to),
            forward: i32::from(forward),
            count: items.len() as i32,
            items: items.as_ptr(),
        });
    }

    fn reset(&self, visual: &Ref<Visual>) {
        let (from, to) = (data_of_visual(Some(visual)), std::ptr::null_mut());
        self.tell(&FerroPageProgress { progress: 0.0, page_length: 0.0, from, to, forward: 0, count: -1, items: std::ptr::null() });
    }
}

impl IPageTransition for ManagedTransition {
    fn start(&self, from: Option<&Ref<Visual>>, to: Option<&Ref<Visual>>, forward: bool, cancellation_token: CancellationToken) -> JoinHandle<()> {
        let (transition, from, to) = (self.transition as *mut c_void, data_of_visual(from), data_of_visual(to));
        Dispatcher::current_dispatcher().start_local(async move {
            let Some((start, cancel, _)) = TRANSITIONS.with(Cell::get) else { return };
            let mut guard = None;
            asked(|question| {
                // SAFETY: as `ferro_avalonia_transitions` says.
                let now = unsafe { start(transition, from, to, i32::from(forward), question) };
                if now == 2 {
                    guard = Some(cancellation_token.register_local(move || unsafe { cancel(question) }));
                }
                now
            })
            .await;
            drop(guard);
        })
    }

    fn as_progress_page_transition(&self) -> Option<&dyn IProgressPageTransition> {
        self.has_progress.then_some(self)
    }
}

/// Runs the transition of `text` (the lines of `ferro_avalonia_set_text`) for .NET: `done` gets `number` when it is over. UI thread only.
///
/// # Safety
/// `text` has `length` bytes; `done` can be called once.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transition_run(
    text: *const u8,
    length: i64,
    from: FerroHandle,
    to: FerroHandle,
    forward: bool,
    number: i64,
    done: unsafe extern "C" fn(i64),
) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(transition) = (unsafe { transition_from(text, length) }) else { return FERRO_INVALID_ARGUMENT };
    status_of(|| {
        let cancel = CancellationToken::new();
        RUNNING.with(|all| all.borrow_mut().insert(number, cancel.clone()));
        let task = transition.start(visual_of(from).as_ref(), visual_of(to).as_ref(), forward, cancel);
        drop(Dispatcher::current_dispatcher().start_local(async move {
            let _ = task.await;
            drop(transition);
            RUNNING.with(|all| all.borrow_mut().remove(&number));
            // SAFETY: the caller's.
            unsafe { done(number) };
        }));
    })
}

/// Cancels a transition of [`ferro_avalonia_transition_run`], if it still runs. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_transition_stop(number: i64) {
    let running = RUNNING.with(|all| all.borrow().get(&number).cloned());
    if let Some(cancel) = running {
        cancel.cancel();
    }
}

/// Has the transition of `text` follow a drag, or give an element back: `progress` has the handles of elements in place of their objects.
/// UI thread only.
///
/// # Safety
/// `text` has `length` bytes, and `progress` its items.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transition_update(text: *const u8, length: i64, progress: *const FerroPageProgress) -> FerroStatus {
    // SAFETY: the caller's.
    let (transition, progress) = unsafe { (transition_from(text, length), &*progress) };
    let Some(transition) = transition else { return FERRO_INVALID_ARGUMENT };
    let Some(transition) = transition.as_progress_page_transition() else { return FERRO_INVALID_ARGUMENT };
    let visual = |object: *mut c_void| visual_of(object as u64);
    status_of(|| {
        let (from, to) = (visual(progress.from), visual(progress.to));
        let Ok(count) = usize::try_from(progress.count) else {
            from.iter().for_each(|from| transition.reset(from));
            return;
        };
        // SAFETY: the caller's.
        let items = if count == 0 { &[] } else { unsafe { std::slice::from_raw_parts(progress.items, count) } };
        let items: Vec<_> = items.iter().filter_map(|item| Some(PageTransitionItem::new(item.index as i32, visual(item.page)?, item.offset))).collect();
        transition.update(progress.progress, from.as_ref(), to.as_ref(), progress.forward != 0, progress.page_length, &items);
    })
}

fn visual_of(element: FerroHandle) -> Option<Ref<Visual>> {
    object_of(element)?.cast::<Visual>()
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
            let mut what = event(1, args.navigation_type(), args.destination_page(), args.parameter());
            let stays = asked(|question| {
                what.question = question;
                tell(what)
            })
            .await;
            if stays {
                args.set_cancel(true);
            }
        })
    })
    .detach();
    page.property_changed(move |change| {
        if change.property() == Page::navigation_property().as_property() {
            let mut what = event(3, NavigationType::Push, None, None);
            what.kind = i32::from(change.get_new_value::<Option<Rc<dyn INavigation>>>().is_some());
            tell(what);
        } else if change.property() == Page::current_page_property().as_property() {
            tell(event(11, NavigationType::Push, change.get_new_value::<Option<Ref<Page>>>(), None));
        }
    })
    .detach();
    page.logical_children().add_collection_changed(Rc::new(move |change| {
        for (what, children) in [(13, change.old_items), (12, change.new_items)] {
            for data in children.iter().filter_map(|child| peer_data((**child).upcast())) {
                tell(FerroPageEvent { page: data, ..event(what, NavigationType::Push, None, None) });
            }
        }
    }));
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
/// the .NET object of the page that was popped, what failed (0 nothing, 1 the navigation, 2 an argument), and the text of that. UI thread only.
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
    done: unsafe extern "C" fn(*mut c_void, *mut c_void, i32, *const u8, i64),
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
        let failed = if error.is_empty() { 0 } else if what == 3 { 2 } else { 1 };
        // SAFETY: the caller's.
        unsafe { done(state, popped.as_ref().map_or(std::ptr::null_mut(), data_of), failed, error.as_ptr(), error.len() as i64) }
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
            let owner = owner.clone();
            after(Dispatcher::current_dispatcher().start_local(async move { owner.insert_page(page, before) }), |()| None, end);
        }
        (9, Some(page), _) => {
            let owner = owner.clone();
            after(Dispatcher::current_dispatcher().start_local(async move { owner.remove_page(page) }), |()| None, end);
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
