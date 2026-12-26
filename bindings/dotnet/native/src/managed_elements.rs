//! The elements a binding of .NET starts at: the ancestor of an element, of a type and at a level, and the control its template is for. FerroUI
//! hears when an element comes into a tree or leaves it, finds the other one, and tells .NET which it is.

use crate::managed::{class_of, for_call};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_trees::{above_in_net, PARENT, TEMPLATED_PARENT, VISUAL_PARENT};
use crate::store::keep_lease;
use ferroui_base::reactive::{Disposable, Subscription};
use ferroui_base::{FerroObject, Ref, StyledElement, TypeInfo, Visual, WeakRef};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};

/// What .NET does for an element a binding starts at.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ElementCalls {
    /// Tells who asked which element it is now; null for none.
    pub found: unsafe extern "C" fn(*const Form, *const FerroObject),
    /// Whether an element is of the type somebody asks for, where FerroUI has no class for that.
    pub is: unsafe extern "C" fn(*const Form, *const FerroObject) -> u8,
}

static CALLS: AtomicPtr<ElementCalls> = AtomicPtr::new(std::ptr::null_mut());

/// Gives FerroUI what .NET does for an element a binding starts at. Once, before the first of them.
///
/// # Safety
/// `calls` is a table of functions that stay callable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_element_calls(calls: *const ElementCalls) {
    // SAFETY: the caller's.
    CALLS.store(Box::leak(Box::new(unsafe { *calls })), Ordering::Release);
}

fn calls() -> &'static ElementCalls {
    // SAFETY: the table is leaked, and .NET follows no element before it is there.
    unsafe { for_call(CALLS.load(Ordering::Acquire)).as_ref() }.expect("the functions of .NET are given before an element is followed")
}

/// Which type the ancestor has.
enum Wanted {
    Any,
    Class(&'static TypeInfo),
    /// An interface, or a class FerroUI has another one for: .NET says.
    Asked,
}

/// What somebody of .NET follows from an element on.
struct Following {
    element: WeakRef<FerroObject>,
    asked_by: ManagedObject,
    tree: i32,
    wanted: Wanted,
    level: i32,
    /// Who asked ended it. An event tells all that heard it when it began, so it may come here after that.
    is_over: Cell<bool>,
}

impl Following {
    fn is_wanted(&self, object: &FerroObject) -> bool {
        match self.wanted {
            Wanted::Any => true,
            Wanted::Class(class) => class.is_assignable_from(class_of(object).map_or_else(|| object.get_type(), |class| class.type_info)),
            // SAFETY: .NET gave the function; both live through the call.
            Wanted::Asked => unsafe { (calls().is)(&self.asked_by.form(), object) != 0 },
        }
    }

    fn find(&self) -> Option<Ref<FerroObject>> {
        let element = self.element.upgrade()?;
        if self.tree == TEMPLATED_PARENT {
            return above_in_net(&element, TEMPLATED_PARENT);
        }
        std::iter::successors(above_in_net(&element, self.tree), |at| above_in_net(at, self.tree))
            .filter(|at| self.is_wanted(at))
            .nth(usize::try_from(self.level).ok()?)
    }

    fn tell(&self, found: Option<Ref<FerroObject>>) {
        if self.is_over.get() {
            return;
        }
        let place = found.as_deref().map_or(std::ptr::null(), std::ptr::from_ref);
        // SAFETY: .NET gave the function; the element lives through the call.
        unsafe { (calls().found)(&self.asked_by.form(), place) };
    }

    /// Hears what may make it another element, and tells .NET. None for an object that is in no tree.
    fn start(self: Rc<Self>, object: &FerroObject) -> Option<Vec<Subscription>> {
        let element = object.downcast_ref::<StyledElement>()?;
        let (again, gone) = (self.clone(), self);
        Some(match again.tree {
            PARENT => vec![
                element.attached_to_logical_tree(move |_| again.tell(again.find())),
                element.detached_from_logical_tree(move |_| gone.tell(None)),
            ],
            VISUAL_PARENT => {
                let visual = object.downcast_ref::<Visual>()?;
                vec![
                    visual.attached_to_visual_tree(move |_| again.tell(again.find())),
                    visual.detached_from_visual_tree(move |_| gone.tell(None)),
                ]
            }
            _ => vec![object.property_changed_for(StyledElement::templated_parent_property().id(), move |_| again.tell(again.find()))],
        })
    }
}

/// Tells who asks, which the element keeps, the element `level` elements of a type above another one in a tree (`FerroTree` in .NET), or the
/// control its template is for: at once, and whenever that is another one. An element that is in no tree has none above it there. `class` is the type, null
/// for one FerroUI has no class for, which .NET is `asked` for, and for any. The number is for `ferro_avalonia_store_end`, 0 for an object
/// that is no element. UI thread only.
///
/// # Safety
/// `element` is the address of an object, `class` a type this library gave, or null, and `asked_by` the form of an object of .NET.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_element_follow(element: *const FerroObject, tree: i32, class: *const TypeInfo, asked: bool, level: i32, asked_by: *const Form) -> i64 {
    // SAFETY: the caller's; a type lives as long as the program.
    let (object, class, asked_by) = unsafe { (&*element, class.as_ref(), ManagedObject::new(*asked_by)) };
    let wanted = class.map_or(if asked { Wanted::Asked } else { Wanted::Any }, Wanted::Class);
    let following = Rc::new(Following { element: object.to_weak(), asked_by, tree, wanted, level, is_over: Cell::new(false) });
    let is_there = tree != VISUAL_PARENT || object.downcast_ref::<Visual>().is_some_and(Visual::is_attached_to_visual_tree);
    let Some(heard) = following.clone().start(object) else { return 0 };
    let ended = following.clone();
    let number = keep_lease(object, Disposable::create(move || {
        ended.is_over.set(true);
        drop(heard);
    }));
    crate::managed::status_of(|| following.tell(following.find().filter(|_| is_there)));
    number
}
