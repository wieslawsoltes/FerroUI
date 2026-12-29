//! The handler of the input of a menu. A binding makes its menus as FerroUI does, and gives them the handler of an application after that.

use crate::platform::{DefaultMenuInteractionHandler, IMenuInteractionHandler};
use crate::MenuBase;
use ferroui_base::input::raw::RawPointerEventType;
use ferroui_base::input::InputElement;
use ferroui_base::Ref;
use std::rc::Rc;

/// Gives a menu, which is in no tree yet, the handler it has from now on. A menu gets one once.
pub fn give_handler(menu: &MenuBase, handler: Rc<dyn IMenuInteractionHandler>) {
    menu.give_handler(handler);
}

/// FerroUI's handler of a menu; none where that is of another class.
pub fn default_handler(menu: &MenuBase) -> Option<Rc<DefaultMenuInteractionHandler>> {
    menu.interaction_handler().as_default_menu_interaction_handler()?.shared()
}

/// The menu a handler is attached to.
pub fn menu_of(handler: &DefaultMenuInteractionHandler) -> Option<Ref<InputElement>> {
    handler.menu().map(|menu| menu.element())
}

/// What a handler does by the raw input of a pointer the binding has.
pub fn raw_pointer_input(handler: &DefaultMenuInteractionHandler, type_: RawPointerEventType) {
    handler.raw_pointer_input(type_);
}
