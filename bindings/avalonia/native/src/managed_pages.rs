//! Pages: FerroUI navigates, and tells the pages of .NET what happens to them.

use crate::managed::{managed_of, peer_data, status_of};
use crate::managed_animations::{begin_run, end_run};
use crate::managed_media::{slice, transition_from};
use crate::managed_object::{Form, ManagedObject};
use crate::store::call;
use ferroui_base::animation::{IPageTransition, IProgressPageTransition, PageTransitionItem};
use ferroui_base::language_binding::{go_on, start_at_once};
use ferroui_base::reactive::Disposable;
use ferroui_base::threading::{CancellationToken, Dispatcher, JoinHandle};
use ferroui_base::{BoxedValue, FerroObject, Ref, Upcast, Visual};
use ferroui_capi::{object_of, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT};
use ferroui_controls::{INavigation, NavigationPage, NavigationType, Page};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ffi::{c_char, c_void};
use std::fmt::Display;
use std::future::{poll_fn, Future};
use std::rc::Rc;
use std::task::{Poll, Waker};

/// What happens to a page of .NET. `what`: 0 it is shown, 1 it is about to be left (the answer tells whether it stays), 2 it was left, 3 its
/// navigation is that of the navigation page `page` or none; for a page that navigates: 4 pushed, 5 popped, 6 popped to the root, 7 inserted, 8 removed, 9 pushed over all,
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
        let run = async move {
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
        };
        // Nothing comes after the answer of .NET but its end: that is within the call, and who waits for it goes on there
        // ([`ferro_avalonia_page_answer`]).
        start_at_once(run)
    }

    fn as_progress_page_transition(&self) -> Option<&dyn IProgressPageTransition> {
        self.has_progress.then_some(self)
    }
}

fn visual_of(handle: FerroHandle) -> Option<Ref<Visual>> {
    object_of(handle)?.cast::<Visual>()
}

/// Runs a transition of FerroUI between two elements for a caller of its own, who knows it by a number as a run of an animation
/// (`ferro_avalonia_animation_run`): the end is told and it is cancelled in the same way. `text` has the lines of `ferro_avalonia_set_transition`. UI
/// thread only.
///
/// # Safety
/// `text` has as many bytes as said.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_transition_run(text: *const c_char, text_length: i64, from: FerroHandle, to: FerroHandle, forward: bool, number: i64) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(transition) = (unsafe { transition_from(text.cast(), text_length) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    call(|| {
        let token = CancellationToken::new();
        let cancelled = token.clone();
        begin_run(number, Disposable::create(move || cancelled.cancel()));
        let running = transition.start(visual_of(from).as_ref(), visual_of(to).as_ref(), forward, token);
        let failure = Rc::new(Cell::new(None));
        let failed = failure.clone();
        drop(Dispatcher::current_dispatcher().start_local(async move {
            failed.set(running.await.err());
            drop(transition);
            end_run(number);
        }));
        // What cannot run says so at its start: .NET throws it, as for an animation.
        if let Some(error) = failure.take() {
            error.resume_unwind();
        }
    })
}

/// Puts elements where a transition of FerroUI has them at a progress. `numbers` are the progress and the length of a page, then the index
/// and the offset from the center of each of `pages`. Without numbers `from` is given back as it was. UI thread only.
///
/// # Safety
/// `text`, `pages` and `numbers` have as many items as they say.
#[no_mangle]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn ferro_avalonia_transition_update(
    text: *const c_char,
    text_length: i64,
    from: FerroHandle,
    to: FerroHandle,
    forward: bool,
    pages: *const FerroHandle,
    page_count: i64,
    numbers: *const f64,
    number_count: i64,
) -> FerroStatus {
    // SAFETY: the caller's.
    let Some(transition) = (unsafe { transition_from(text.cast(), text_length) }) else {
        return FERRO_INVALID_ARGUMENT;
    };
    // SAFETY: the caller's.
    let (handles, numbers) = unsafe { (slice(pages, page_count), slice(numbers, number_count)) };
    call(|| {
        let Some(transition) = transition.as_progress_page_transition() else { return };
        let (from, to) = (visual_of(from), visual_of(to));
        let &[progress, page_length, ref places @ ..] = numbers else {
            from.iter().for_each(|element| transition.reset(element));
            return;
        };
        let items: Vec<_> = handles
            .iter()
            .zip(places.chunks_exact(2))
            .filter_map(|(page, place)| Some(PageTransitionItem::new(place[0] as i32, visual_of(*page)?, place[1])))
            .collect();
        transition.update(progress, from.as_ref(), to.as_ref(), forward, page_length, &items);
    })
}

/// Tells .NET what happens to a page (`page_event`): the answer is 1 for a page that stays, and 2 for one that answers later.
pub(crate) fn connect(page: &Page) {
    let object = std::ptr::from_ref::<FerroObject>(page.upcast());
    let tell = move |what: FerroPageEvent| {
        // SAFETY: the page has the handlers this is in, and is there while it calls them.
        let Some((data, calls)) = managed_of(unsafe { &*object }) else { return 0 };
        // SAFETY: .NET gave the function and the data for this object; the event lives through the call.
        unsafe { (calls.page_event)(data, std::ptr::from_ref(&what).cast()) }
    };
    page.navigated_to(move |args| {
        tell(event(0, args.navigation_type(), args.previous_page(), args.parameter()));
    })
    .detach();
    page.navigated_from(move |args| {
        tell(event(2, args.navigation_type(), args.destination_page(), args.parameter()));
    })
    .detach();
    let weak = page.to_ref().downgrade();
    page.navigating(move |args| {
        let args = args.clone();
        // It is there until .NET has answered.
        let page = weak.upgrade();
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
            drop(page);
        })
    })
    .detach();
    page.property_changed(move |change| {
        if change.property() == Page::navigation_property().as_property() {
            let mut what = event(3, NavigationType::Push, None, None);
            if let Some(navigation) = change.get_new_value::<Option<Rc<dyn INavigation>>>() {
                // SAFETY: a navigation is known by the address of the page it is of, which is there.
                what.page = peer_data(unsafe { &*navigation.reference_id().cast::<FerroObject>() }).unwrap_or(std::ptr::null_mut());
            }
            tell(what);
        }
    })
    .detach();
    let Some(owner) = page.to_ref().cast::<NavigationPage>() else { return };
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

/// Answers a question of [`FerroPageEvent`], whether the page stays, or says that a transition is over. What waits for it goes on within this
/// call: the scheduler of the task of .NET has the turn of what comes after it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_page_answer(question: i64, stays: bool) {
    let Some(answer) = QUESTIONS.with(|all| all.borrow().get(&question).cloned()) else { return };
    answer.stays.set(Some(stays));
    if let Some(waker) = answer.waker.take() {
        go_on(|| waker.wake());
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
