//! The handler of the input of a menu, by the rules of `members.rs`. The handler is one of FerroUI, that of an application too. .NET has the object of
//! it, and is asked for the members its class overrides, for the delay function it came with, and to attach it and detach it (`handlers` of
//! `bridge.json`): by the menu, whose object has the handler, so that FerroUI keeps none of .NET alive.

use crate::by_event::told_of;
use crate::managed_events as events;
use crate::managed_input::{overridden_member, overridden_with};
use ferroui_base::input::{FocusChangedEventArgs, InputElement, KeyEventArgs, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs};
use ferroui_base::interactivity::{IRoutedEventArgs, RoutedEventArgs};
use ferroui_base::{FerroObject, Ref, Upcast, Visual};
use ferroui_capi::shim::{self, Outcome};
use ferroui_capi::{FerroHandle, FerroStatus, FERRO_NOT_SUPPORTED};
use ferroui_capi_base::{enums, opaque};
use ferroui_controls::language_binding::menus::{default_handler, give_handler, menu_of, raw_pointer_input};
use ferroui_controls::platform::{DefaultMenuInteractionHandler, DefaultMenuInteractionHandlerOverrides, IMenuInteractionHandler, MenuDelayRun};
use ferroui_controls::{MenuBase, TopLevel};
use std::cell::OnceCell;
use std::rc::{Rc, Weak};

/// What the class of a handler of .NET overrides: the bit of each member by its place in `handlers`.
struct Overridden(u32);

impl Overridden {
    /// The menu whose object of .NET has a member of the handler, where that is overridden.
    fn asks(&self, handler: &DefaultMenuInteractionHandler, member: i32) -> Option<Ref<InputElement>> {
        if self.0 & 1 << (member - events::HANDLER) == 0 { None } else { menu_of(handler) }
    }

    /// Has .NET do a member by an event, with the element that heard it. False: FerroUI does it.
    fn told(&self, handler: &DefaultMenuInteractionHandler, member: i32, args: &dyn IRoutedEventArgs) -> bool {
        self.asks(handler, member).is_some_and(|menu| {
            let root = if member == events::HANDLER_ROOT_POINTER_PRESSED { TopLevel::get_top_level(Some(&menu)) } else { None };
            match &root {
                Some(root) => told_of(&menu, root, member, args),
                None => told_of(&menu, &menu, member, args),
            }
        })
    }
}

/// Each member with an event: what .NET does with it, or what FerroUI does.
macro_rules! asked_first {
    ($($name:ident($args:ty) $member:ident $base:ident;)+) => {$(
        fn $name(&self, handler: &DefaultMenuInteractionHandler, e: &$args) {
            if !self.told(handler, events::$member, e) {
                handler.$base(e);
            }
        }
    )+};
}

impl DefaultMenuInteractionHandlerOverrides for Overridden {
    asked_first! {
        got_focus(FocusChangedEventArgs) HANDLER_GOT_FOCUS base_got_focus;
        lost_focus(RoutedEventArgs) HANDLER_LOST_FOCUS base_lost_focus;
        key_down(KeyEventArgs) HANDLER_KEY_DOWN base_key_down;
        access_key_pressed(dyn IRoutedEventArgs) HANDLER_ACCESS_KEY_PRESSED base_access_key_pressed;
        pointer_entered(RoutedEventArgs) HANDLER_POINTER_ENTERED base_pointer_entered;
        pointer_moved(PointerEventArgs) HANDLER_POINTER_MOVED base_pointer_moved;
        pointer_exited(RoutedEventArgs) HANDLER_POINTER_EXITED base_pointer_exited;
        pointer_released(PointerReleasedEventArgs) HANDLER_POINTER_RELEASED base_pointer_released;
        menu_opened(RoutedEventArgs) HANDLER_MENU_OPENED base_menu_opened;
        root_pointer_pressed(PointerPressedEventArgs) HANDLER_ROOT_POINTER_PRESSED base_root_pointer_pressed;
    }

    fn pointer_pressed(&self, handler: &DefaultMenuInteractionHandler, sender: Option<&Visual>, e: &PointerPressedEventArgs) {
        if !self.told(handler, events::HANDLER_POINTER_PRESSED, e) {
            handler.base_pointer_pressed(sender, e);
        }
    }

    fn window_deactivated(&self, handler: &DefaultMenuInteractionHandler) {
        let member = events::HANDLER_WINDOW_DEACTIVATED;
        if !self.asks(handler, member).is_some_and(|menu| overridden_member((*menu).upcast(), member)) {
            handler.base_window_deactivated();
        }
    }
}

/// What a handler has for an event of .NET it is given (`base.` of an override, or the member itself): `sender` is the element that heard it. False:
/// `handler` is none.
pub(crate) fn by_event(handler: FerroHandle, member: i32, sender: Option<&Visual>, args: &dyn IRoutedEventArgs) -> bool {
    let Ok(handler) = opaque::get_rc::<DefaultMenuInteractionHandler>(handler) else { return false };
    let plain = args.as_routed_event_args();
    match member {
        events::HANDLER_GOT_FOCUS => args.downcast_ref().map(|e| handler.base_got_focus(e)),
        events::HANDLER_LOST_FOCUS => Some(handler.base_lost_focus(plain)),
        events::HANDLER_KEY_DOWN => args.downcast_ref().map(|e| handler.base_key_down(e)),
        events::HANDLER_ACCESS_KEY_PRESSED => Some(handler.base_access_key_pressed(args)),
        events::HANDLER_POINTER_ENTERED => Some(handler.base_pointer_entered(plain)),
        events::HANDLER_POINTER_MOVED => args.downcast_ref().map(|e| handler.base_pointer_moved(e)),
        events::HANDLER_POINTER_EXITED => Some(handler.base_pointer_exited(plain)),
        events::HANDLER_POINTER_PRESSED => args.downcast_ref().map(|e| handler.base_pointer_pressed(sender, e)),
        events::HANDLER_POINTER_RELEASED => args.downcast_ref().map(|e| handler.base_pointer_released(e)),
        events::HANDLER_MENU_OPENED => Some(handler.base_menu_opened(plain)),
        events::HANDLER_ROOT_POINTER_PRESSED => args.downcast_ref().map(|e| handler.base_root_pointer_pressed(e)),
        _ => None,
    }
    .is_some()
}

/// What FerroUI runs after a delay, which .NET gives its delay function: the handle of it.
type Delayed = Rc<dyn Fn()>;

/// The delay function of a handler of .NET, which its object has.
fn delay_of_net(handler: Rc<OnceCell<Weak<DefaultMenuInteractionHandler>>>) -> MenuDelayRun {
    Rc::new(move |action, delay| {
        let Some(menu) = handler.get().and_then(Weak::upgrade).and_then(|handler| menu_of(&handler)) else { return };
        let action = opaque::insert_rc_dyn::<dyn Fn()>(Delayed::from(action));
        // A tick is a tenth of a microsecond.
        let ticks = (delay.as_nanos() / 100) as i64;
        if !overridden_with((*menu).upcast(), events::HANDLER_DELAY_RUN, &mut [action as i64, ticks]) {
            opaque::ferro_opaque_release(action);
        }
    })
}

/// Makes the handler of a menu for an object of .NET. `overridden` has the bits of the members its class overrides, and with `delays` it has the function
/// that runs actions after a delay. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_handler_new(is_context_menu: bool, overridden: u32, delays: bool, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        shim::ui()?;
        let usual = DefaultMenuInteractionHandler::new(is_context_menu);
        if overridden == 0 && !delays {
            out.set(opaque::insert_rc(usual));
            return Ok(());
        }
        let known = Rc::new(OnceCell::new());
        let (input, delay) = if delays { (None, delay_of_net(known.clone())) } else { (usual.input_manager(), usual.delay_run().clone()) };
        let handler = DefaultMenuInteractionHandler::with_overrides(is_context_menu, input, delay, Rc::new(Overridden(overridden)));
        let _ = known.set(Rc::downgrade(&handler));
        out.set(opaque::insert_rc(handler));
        Ok(())
    })
}

/// Runs what a delay function of .NET was given, which can run it again. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_run(action: FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
    shim::run(|| {
        opaque::get_rc_dyn::<dyn Fn()>(action)?();
        Ok(())
    })
}

/// What a handler does by a member without a routed event: `HANDLER_WINDOW_DEACTIVATED`, or `HANDLER_RAW_INPUT`, for which `value` is the type of the event
/// of a pointer, -1 for another. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_handler_base(this: FerroHandle, member: i32, value: i32) -> FerroStatus {
    crate::changes::take_first!();
    shim::run(|| {
        let handler = opaque::get_rc::<DefaultMenuInteractionHandler>(this)?;
        match member {
            events::HANDLER_WINDOW_DEACTIVATED => handler.base_window_deactivated(),
            events::HANDLER_RAW_INPUT if value < 0 => {}
            events::HANDLER_RAW_INPUT => raw_pointer_input(&handler, enums::raw_pointer_event_type_from(value)?),
            _ => return Err(shim::fault(FERRO_NOT_SUPPORTED, "the handler has no such member")),
        }
        Ok(())
    })
}

fn handler_and_menu(this: FerroHandle, menu: FerroHandle) -> Outcome<(Rc<DefaultMenuInteractionHandler>, Ref<MenuBase>)> {
    Ok((opaque::get_rc(this)?, shim::object(menu)?))
}

/// Attaches a handler to a menu. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_handler_attach(this: FerroHandle, menu: FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
    shim::run(|| {
        let (handler, menu) = handler_and_menu(this, menu)?;
        handler.attach(&menu);
        Ok(())
    })
}

/// Detaches a handler from the menu it is attached to. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_handler_detach(this: FerroHandle, menu: FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
    shim::run(|| {
        let (handler, menu) = handler_and_menu(this, menu)?;
        handler.detach(&menu);
        Ok(())
    })
}

/// The handler an application gave a menu of .NET, whose object has it: it is attached and detached there, as its class may do that in its own way.
struct Given {
    /// The one of FerroUI in it; none for a class that has none.
    handler: Option<Rc<DefaultMenuInteractionHandler>>,
}

impl Given {
    fn told(&self, menu: &Ref<MenuBase>, member: i32) -> bool {
        let object: &FerroObject = (**menu).upcast();
        overridden_member(object, member)
    }
}

impl IMenuInteractionHandler for Given {
    fn attach(&self, menu: &Ref<MenuBase>) {
        self.told(menu, events::HANDLER_ATTACH);
    }

    fn detach(&self, menu: &Ref<MenuBase>) {
        if let (false, Some(handler)) = (self.told(menu, events::HANDLER_DETACH), &self.handler) {
            handler.detach(menu);
        }
    }

    fn as_default_menu_interaction_handler(&self) -> Option<&DefaultMenuInteractionHandler> {
        self.handler.as_deref()
    }
}

/// Gives a menu of .NET the handler an application made it with: its handle, or 0 for one of a class that has none of FerroUI. Once for a menu, when it is
/// made. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_avalonia_handler_give(menu: FerroHandle, handler: FerroHandle) -> FerroStatus {
    shim::run(|| {
        let handler = opaque::optional_get_rc::<DefaultMenuInteractionHandler>(handler)?;
        give_handler(&*shim::object::<MenuBase>(menu)?, Rc::new(Given { handler }));
        Ok(())
    })
}

/// FerroUI's handler of a menu nobody gave another, 0 for none. UI thread only.
///
/// # Safety
/// `out` can be written.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_menu_base_interaction_handler(object: FerroHandle, out: *mut FerroHandle) -> FerroStatus {
    shim::run(|| {
        // SAFETY: the caller's.
        let out = unsafe { shim::out(out) }?;
        out.set(opaque::optional_insert_rc(default_handler(&*shim::object::<MenuBase>(object)?)));
        Ok(())
    })
}
