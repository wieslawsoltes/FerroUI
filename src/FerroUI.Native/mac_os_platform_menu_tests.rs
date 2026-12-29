//! The model and the requests of the `NSMenu`s of `MenuFlyout` and `ContextMenu` (#1858), with a
//! fake native menu.

use super::*;
use ferroui_windowing_contracts::input::{Key, KeyGesture, KeyModifiers};
use ferroui_windowing_contracts::platform::PlatformMenuKind;
use ferroui_geometry::PixelSize;

type Log = Rc<RefCell<Vec<String>>>;

struct Native {
    log: Log,
    has_window: bool,
    opens: bool,
}

impl INativePlatformMenu for Native {
    fn begin(&self) -> bool {
        self.log.borrow_mut().push("begin".into());
        self.has_window
    }
    fn add(&self, entry: &NativeEntry) -> bool {
        self.log.borrow_mut().push(match entry {
            NativeEntry::Item { parent, id, title, .. } => format!("item {parent} {id} {title}"),
            NativeEntry::Separator { parent } => format!("separator {parent}"),
        });
        true
    }
    fn set_image(&self, id: i32, image: &PlatformMenuImage, size: Size, is_template: bool) -> bool {
        self.log.borrow_mut().push(format!(
            "image {id} {}x{} at {}x{} template={is_template}",
            image.pixel_size.width, image.pixel_size.height, size.width, size.height
        ));
        true
    }
    fn show(&self, anchor: Rect, generation: u64) -> bool {
        self.log.borrow_mut().push(format!("show {},{} {}x{} #{generation}", anchor.x, anchor.y, anchor.width, anchor.height));
        self.opens
    }
    fn hide(&self) {
        self.log.borrow_mut().push("hide".into());
    }
    fn scaling(&self) -> f64 {
        2.0
    }
}

fn menu(log: &Log, has_window: bool, opens: bool) -> Rc<MacPlatformMenu> {
    let log = log.clone();
    MacPlatformMenu::new(move |_| Box::new(Native { log, has_window, opens }))
}

fn item(id: u32, text: &str) -> PlatformMenuItem {
    PlatformMenuItem {
        id,
        text: text.into(),
        access_key: None,
        icon: None,
        toggle_type: PlatformMenuToggleType::None,
        is_checked: false,
        is_enabled: true,
        keyboard_accelerator: None,
        keyboard_accelerator_text: None,
        items: Vec::new(),
    }
}

fn request(log: &Log, items: Vec<PlatformMenuEntry>) -> PlatformMenuRequest {
    let invoked_log = log.clone();
    let closed_log = log.clone();
    PlatformMenuRequest {
        anchor: Rect::new(10.0, 20.0, 0.0, 0.0),
        kind: PlatformMenuKind::Pointer,
        items,
        invoked: Rc::new(move |id| invoked_log.borrow_mut().push(format!("invoked {id}"))),
        closed: Rc::new(move || closed_log.borrow_mut().push("closed".into())),
    }
}

/// An icon that answers at once or when the test says so.
struct Icon {
    template: bool,
    later: RefCell<Option<Box<dyn FnOnce(Option<Rc<PlatformMenuImage>>)>>>,
    at_once: bool,
}

impl IPlatformMenuIcon for Icon {
    fn size(&self) -> Size {
        Size::new(16.0, 16.0)
    }
    fn is_template(&self) -> bool {
        self.template
    }
    fn request_image(&self, scale: f64, done: Box<dyn FnOnce(Option<Rc<PlatformMenuImage>>)>) {
        let side = (16.0 * scale) as i32;
        let image = Rc::new(PlatformMenuImage {
            pixel_size: PixelSize::new(side, side),
            pixels: vec![0; (side * side * 4) as usize],
        });
        if self.at_once {
            done(Some(image));
        } else {
            *self.later.borrow_mut() = Some(Box::new(move |_| done(Some(image))));
        }
    }
}

#[test]
fn the_flags_follow_the_state_of_the_item() {
    let enabled = FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsEnabled.0;
    let check_box = FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsCheckBox.0;
    let radio = FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsRadio.0;
    let checked = FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsChecked.0;
    assert_eq!((enabled, check_box, radio, checked), (1, 2, 4, 8));

    let mut plain = item(1, "Open");
    assert_eq!(item_flags(&plain), enabled);
    plain.is_enabled = false;
    // A plain item is never checked.
    plain.is_checked = true;
    assert_eq!(item_flags(&plain), 0);

    let mut toggle = item(2, "Bold");
    toggle.toggle_type = PlatformMenuToggleType::CheckBox;
    toggle.is_checked = true;
    assert_eq!(item_flags(&toggle), enabled | check_box | checked);
    toggle.toggle_type = PlatformMenuToggleType::Radio;
    toggle.is_checked = false;
    assert_eq!(item_flags(&toggle), enabled | radio);
}

#[test]
fn the_model_is_depth_first_with_the_key_equivalents_and_no_stray_separators() {
    let mut save = item(1, "Save");
    save.keyboard_accelerator = Some(KeyGesture::new(Key::S, KeyModifiers::META | KeyModifiers::SHIFT));
    let mut recent = item(2, "Open Recent");
    recent.items = vec![
        PlatformMenuEntry::Item(item(3, "a.txt")),
        PlatformMenuEntry::Separator,
        PlatformMenuEntry::Item(item(4, "Clear")),
    ];
    let entries = vec![
        PlatformMenuEntry::Separator,
        PlatformMenuEntry::Item(save),
        PlatformMenuEntry::Separator,
        PlatformMenuEntry::Separator,
        PlatformMenuEntry::Item(recent),
        PlatformMenuEntry::Separator,
    ];
    let mut out = Vec::new();
    native_entries(&entries, ROOT, &mut out);
    assert_eq!(
        out,
        [
            NativeEntry::Item {
                parent: ROOT,
                id: 1,
                title: "Save".into(),
                flags: 1,
                key: Key::S.value(),
                modifiers: FrnInputModifiers::Windows.0 | FrnInputModifiers::Shift.0,
            },
            NativeEntry::Separator { parent: ROOT },
            NativeEntry::Item { parent: ROOT, id: 2, title: "Open Recent".into(), flags: 1, key: 0, modifiers: 0 },
            NativeEntry::Item { parent: 2, id: 3, title: "a.txt".into(), flags: 1, key: 0, modifiers: 0 },
            NativeEntry::Separator { parent: 2 },
            NativeEntry::Item { parent: 2, id: 4, title: "Clear".into(), flags: 1, key: 0, modifiers: 0 },
        ]
    );
}

#[test]
fn a_chosen_item_runs_after_the_close() {
    let log = Log::default();
    let target = menu(&log, true, true);
    let items = vec![PlatformMenuEntry::Item(item(1, "Cut")), PlatformMenuEntry::Item(item(2, "Copy"))];
    assert!(target.show(request(&log, items)));
    assert!(target.is_open());
    target.closed(1);
    assert!(!target.is_open());
    target.item_invoked(1, 2);
    // Events of another menu and ids that cannot be items change nothing.
    target.item_invoked(7, 1);
    target.item_invoked(1, -3);
    assert_eq!(*log.borrow(), ["begin", "item -1 1 Cut", "item -1 2 Copy", "show 10,20 0x0 #1", "closed", "invoked 2"]);
}

#[test]
fn hiding_closes_once_and_a_new_request_replaces_the_open_one() {
    let log = Log::default();
    let target = menu(&log, true, true);
    assert!(target.show(request(&log, vec![PlatformMenuEntry::Item(item(1, "A"))])));
    assert!(target.show(request(&log, vec![PlatformMenuEntry::Item(item(1, "B"))])));
    // The first one was told it closed; its late events are dropped.
    target.closed(1);
    target.item_invoked(1, 1);
    target.hide();
    target.hide();
    target.closed(2);
    target.item_invoked(2, 1);
    assert_eq!(
        *log.borrow(),
        [
            "begin", "item -1 1 A", "show 10,20 0x0 #1",
            "hide", "closed", "begin", "item -1 1 B", "show 10,20 0x0 #2",
            "hide", "closed",
        ]
    );
}

#[test]
fn nothing_to_show_or_no_window_draws_the_menu_of_the_framework() {
    let log = Log::default();
    let target = menu(&log, true, true);
    assert!(!target.show(request(&log, vec![PlatformMenuEntry::Separator])));
    let no_window = menu(&log, false, true);
    assert!(!no_window.show(request(&log, vec![PlatformMenuEntry::Item(item(1, "A"))])));
    assert!(!no_window.is_open());
    let refused = menu(&log, true, false);
    assert!(!refused.show(request(&log, vec![PlatformMenuEntry::Item(item(1, "A"))])));
    assert!(!refused.is_open());
    assert!(!log.borrow().iter().any(|line| line == "closed"));
}

#[test]
fn the_menu_opens_once_its_icons_are_drawn_at_the_scale_of_the_top_level() {
    let log = Log::default();
    let target = menu(&log, true, true);
    let drawn = Rc::new(Icon { template: true, later: RefCell::new(None), at_once: true });
    let later = Rc::new(Icon { template: false, later: RefCell::new(None), at_once: false });
    let mut first = item(1, "Bold");
    first.icon = Some(drawn);
    let mut second = item(2, "Picture");
    second.icon = Some(later.clone());
    assert!(target.show(request(&log, vec![PlatformMenuEntry::Item(first), PlatformMenuEntry::Item(second)])));
    // The second icon is drawn after the next frame: the menu waits for it.
    assert!(!log.borrow().iter().any(|line| line.starts_with("show")));
    let done = later.later.borrow_mut().take().expect("asked for");
    done(None);
    assert_eq!(
        *log.borrow(),
        [
            "begin",
            "item -1 1 Bold",
            "item -1 2 Picture",
            "image 1 32x32 at 16x16 template=true",
            "image 2 32x32 at 16x16 template=false",
            "show 10,20 0x0 #1",
        ]
    );
}

#[test]
fn an_icon_drawn_after_the_menu_was_hidden_opens_nothing() {
    let log = Log::default();
    let target = menu(&log, true, true);
    let later = Rc::new(Icon { template: true, later: RefCell::new(None), at_once: false });
    let mut first = item(1, "Bold");
    first.icon = Some(later.clone());
    assert!(target.show(request(&log, vec![PlatformMenuEntry::Item(first)])));
    target.hide();
    let done = later.later.borrow_mut().take().expect("asked for");
    done(None);
    assert!(!log.borrow().iter().any(|line| line.starts_with("show") || line.starts_with("image")));
    assert_eq!(log.borrow().iter().filter(|line| *line == "closed").count(), 1);
}
