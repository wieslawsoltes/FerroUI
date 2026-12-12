//! The page-cycling smoke run of the desktop entry point (not a port: the
//! role of the `--full-headless` run of the managed original, which selects
//! every page of the catalog).

use crate::models::PageItem;
use crate::view_models::MainWindowViewModel;
use ferroui_base::metadata::from_markup_value;
use ferroui_base::reactive::{IDisposable, Subscription};
use ferroui_base::rendering::composition::{CompositionVisual, ElementComposition};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::Visual;
use ferroui_controls::{Application, TopLevel};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The view model of the main window (or of the main view) of the
/// application, once it exists.
fn main_view_model() -> Option<Rc<MainWindowViewModel>> {
    let lifetime = Application::current()?.application_lifetime()?;
    if let Some(desktop) = lifetime.as_classic_desktop_style_application_lifetime() {
        let main_window = desktop.main_window()?;
        return from_markup_value::<Rc<MainWindowViewModel>>(&main_window.data_context());
    }
    // With one view (the Linux framebuffer platform): the view is the
    // navigation host of the main view (`App::create_main_view_host`).
    let host = lifetime.as_single_view_application_lifetime()?.main_view()?;
    let page = host.cast::<ferroui_controls::PageNavigationHost>()?.page()?;
    from_markup_value::<Rc<MainWindowViewModel>>(&page.data_context())
}

/// The pages the drawer offers: the home page, the pages of the sections
/// and the settings page.
pub fn pages(view_model: &MainWindowViewModel) -> Vec<Rc<PageItem>> {
    let mut pages = vec![view_model.home_item()];
    for section in view_model.home_sections().iter() {
        pages.extend(section.items().unwrap_or_default().iter().cloned());
    }
    pages.push(view_model.settings_item());
    pages
}

/// Navigates to the page of the catalog whose header is `header` (compared without regard to
/// case), as a click on its entry does. Returns whether there is a main view model and a page with
/// that header; the navigation itself completes later. Used by the smoke runs of the pages of the
/// section "Composition", which go from one page to the next (`pages::smoke_show_section`).
pub fn select_page(header: &str) -> bool {
    let Some(view_model) = main_view_model() else { return false };
    match pages(&view_model).into_iter().find(|item| item.header().eq_ignore_ascii_case(header)) {
        Some(item) => {
            println!("Selecting {}", item.header());
            view_model.navigate_to_item(&item);
            true
        }
        None => {
            println!("No page has the header {header:?}");
            false
        }
    }
}

/// How long a page of [`show_pages`] waits for the frame that shows it, after its interval, before
/// it is reported anyway (with a line that says so).
const FRAME_WAIT: Duration = Duration::from_secs(60);

/// The waits of [`show_pages`] for a frame, one after the other: a wait answers only its own frame.
static NEXT_FRAME_WAIT: AtomicU64 = AtomicU64::new(1);

ferroui_base::ferro_thread_local! {
    /// What the current wait of [`show_pages`] does once its frame is drawn or the wait is over,
    /// with the number of the wait and the timer that ends it.
    static FRAME_WAITER: RefCell<Option<(u64, Subscription, Box<dyn FnOnce(bool)>)>> = const { RefCell::new(None) };
}

/// The composition visual of the main window (or of the top level of the main view).
fn main_composition_visual() -> Option<Rc<CompositionVisual>> {
    let lifetime = Application::current()?.application_lifetime()?;
    if let Some(desktop) = lifetime.as_classic_desktop_style_application_lifetime() {
        let main_window = desktop.main_window()?;
        return ElementComposition::get_element_visual(&main_window);
    }
    let host = lifetime.as_single_view_application_lifetime()?.main_view()?;
    let host: &Visual = &host;
    let top_level = TopLevel::get_top_level(Some(host))?;
    ElementComposition::get_element_visual(&top_level)
}

/// Runs `action` once, after `interval`, on the thread of the caller.
fn after(interval: Duration, action: impl FnOnce() + 'static) {
    let action = RefCell::new(Some(action));
    DispatcherTimer::run_once(
        move || {
            let action = action.borrow_mut().take();
            if let Some(action) = action {
                action();
            }
        },
        interval,
        DispatcherPriority::NORMAL,
    )
    .detach();
}

/// Ends the wait `wait` of [`show_pages`], if it is still the current one: `drawn` tells whether its
/// frame was drawn or the wait is over.
fn end_frame_wait(wait: u64, drawn: bool) {
    let waiter = FRAME_WAITER.with(|waiter| {
        let mut waiter = waiter.borrow_mut();
        match waiter.as_ref() {
            Some((current, _, _)) if *current == wait => waiter.take(),
            _ => None,
        }
    });
    if let Some((_, timeout, then)) = waiter {
        drop(timeout);
        then(drawn);
    }
}

/// Calls `then` once the frame that shows everything the application has changed so far has been
/// drawn: the compositor of the main view is asked to commit, and the render thread reports the
/// batch of that commit rendered. Without a compositor `then` is called at once; without the frame
/// after [`FRAME_WAIT`] (said on the standard output).
fn when_drawn(header: String, then: impl FnOnce() + 'static) {
    let Some(visual) = main_composition_visual() else {
        then();
        return;
    };
    let wait = NEXT_FRAME_WAIT.fetch_add(1, Ordering::Relaxed);
    let asked = Instant::now();
    let waiter: Box<dyn FnOnce(bool)> = Box::new(move |drawn| {
        let waited = asked.elapsed().as_millis();
        if drawn {
            println!("Frame of {header} rendered {waited} ms after it was asked for");
        } else {
            println!("No frame of {header} rendered in {waited} ms: reported without it");
        }
        then();
    });
    let timeout = DispatcherTimer::run_once(move || end_frame_wait(wait, false), FRAME_WAIT, DispatcherPriority::NORMAL);
    FRAME_WAITER.with(|current| *current.borrow_mut() = Some((wait, timeout, waiter)));
    let batch = visual.compositor().request_commit_async();
    let dispatcher = Dispatcher::ui_thread();
    batch.rendered().on_completed(move || dispatcher.post(move || end_frame_wait(wait, true), DispatcherPriority::NORMAL));
}

/// A run of [`show_pages`].
struct PageRun {
    headers: Vec<String>,
    interval: Duration,
    next: Cell<usize>,
    shown: Box<dyn Fn(usize, &str)>,
    done: Box<dyn Fn()>,
}

/// Selects the next page of the run that exists, and reports it after its interval once the frame
/// that shows it is drawn; after the last page the run is done. Before there is a main view model
/// the run tries again after an interval.
fn show_next_page(run: Rc<PageRun>) {
    let Some(view_model) = main_view_model() else {
        after(run.interval, move || show_next_page(run));
        return;
    };
    let pages = pages(&view_model);
    while let Some(wanted) = run.headers.get(run.next.get()) {
        let index = run.next.get();
        run.next.set(index + 1);
        match pages.iter().find(|item| item.header().eq_ignore_ascii_case(wanted)) {
            Some(item) => {
                let header = item.header();
                println!("Selecting {header}");
                view_model.navigate_to_item(item);
                let interval = run.interval;
                after(interval, move || {
                    when_drawn(header.clone(), move || {
                        (run.shown)(index, &header);
                        show_next_page(run);
                    })
                });
                return;
            }
            None => println!("No page has the header {wanted:?}"),
        }
    }
    (run.done)();
}

/// Navigates to the pages of the catalog whose headers are given, in that
/// order, each for `interval`. `shown` is called with the index and the
/// header of a page when its interval is over and the frame that shows the
/// page has been drawn: the render thread draws the frames, and the first
/// frames of a backend that compiles its pipelines on a software device take
/// seconds, so the end of the interval alone does not mean the page is on
/// the screen. `done` is called after the last page. A header no page has
/// is reported and passed over; headers compare without regard to case.
///
/// This is what a run that takes a picture of some pages is built on
/// (`FERROUI_SMOKE_SCREENSHOTS` of the desktop entry point, the pictures of
/// the Linux framebuffer platform).
pub fn show_pages(headers: Vec<String>, interval: Duration, shown: impl Fn(usize, &str) + 'static, done: impl Fn() + 'static) {
    let run = Rc::new(PageRun { headers, interval, next: Cell::new(0), shown: Box::new(shown), done: Box::new(done) });
    after(interval, move || show_next_page(run));
}

/// Navigates to the pages of the catalog one after the other, each for
/// `interval`, and prints the header of each.
pub fn show_every_page(interval: Duration) {
    let next = Cell::new(0usize);
    let timer: Rc<RefCell<Option<Rc<dyn IDisposable>>>> = Rc::new(RefCell::new(None));
    let stop = timer.clone();
    let subscription = DispatcherTimer::run(
        move || {
            let Some(view_model) = main_view_model() else { return true };
            let pages = pages(&view_model);
            let index = next.get();
            if let Some(item) = pages.get(index) {
                println!("Selecting {}", item.header());
                view_model.navigate_to_item(item);
                next.set(index + 1);
                return true;
            }
            println!("Selected every page ({})", pages.len());
            stop.borrow_mut().take();
            false
        },
        interval,
        DispatcherPriority::NORMAL,
    )
    .detach();
    *timer.borrow_mut() = Some(subscription);
}
