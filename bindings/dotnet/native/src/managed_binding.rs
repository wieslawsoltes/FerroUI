//! The bindings of .NET, which are those of the original: .NET runs them, and writes their values to the properties itself. FerroUI asks for
//! one where it has the setter: the setter of a style and a key frame have an expression for each of their objects. Its values come as those
//! of any source of the store ([`crate::store::ferro_avalonia_store_next`]), by the number .NET is given with the question.

use crate::managed::{for_call, managed_of};
use crate::managed_object::{Form, ManagedObject};
use crate::managed_resources::{managed_object, resource, value_of, write, ValueForm};
use crate::slots::{kind_of, take, Room};
use crate::store::{both, ferro_avalonia_store_end, given, keep_following, keep_open, net_beside, note_equal, number_of, own_beside, priority_of, Takes, EQUAL};
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::{UntypedObservableBindingExpression, ValueType};
use ferroui_base::data::{BindingBase, BindingError, BindingExpressionBase, BindingPriority, BindingValue, BindingValueType, TemplateBinding};
use ferroui_base::metadata::MarkupValue;
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, IObserver};
use ferroui_base::utilities::{CultureInfo, DateTime, FormatError};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, UnsetValueType, WeakRef};
use ferroui_capi::FerroHandle;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};

/// What .NET does for the bindings of FerroUI.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BindingCalls {
    /// Has the property with a number in .NET of an object, by its data, follow a binding: the values go to the source with the number in the
    /// answer, but for the one there is at once. Nothing is written for an object .NET does not know.
    pub follow: unsafe extern "C" fn(*const Form, *mut c_void, i32, *mut Followed),
    /// Binds the property with a number in .NET of an element FerroUI made to a binding, which the object with this data holds: that keeps the
    /// expression, whose form is written.
    pub bind: unsafe extern "C" fn(*const Form, *mut c_void, *const FerroObject, i32, *mut Form),
    /// Ends an expression.
    pub end: unsafe extern "C" fn(*const Form),
    /// Has a converter of .NET convert a value in its place, back when the second argument says so, to what the last one says (`CONVERTS_…`):
    /// whether it did. A text lives until the next call.
    pub convert: unsafe extern "C" fn(*const Form, u8, *mut ValueForm, i32) -> u8,
}

/// What .NET answers when it is asked for the values of a source: the form of the expression, which the object keeps, where it was asked for a binding, and
/// the value there is already, with the state as [`crate::store::ferro_avalonia_store_next`] takes both. There is room for a value of every kind at `value`.
#[repr(C)]
pub struct Followed {
    pub expression: Form,
    pub value: *mut c_void,
    pub state: i32,
    /// The number of the source.
    pub number: i64,
    /// The answer .NET owes besides, which it was asked for before this one: .NET has them in a row.
    pub above: *mut Followed,
}

impl Followed {
    /// The answer for the source with a number, whose value goes to `room`: none until .NET writes one.
    pub(crate) fn new(number: i64, room: &mut Room) -> Self {
        Self { expression: Form::default(), value: room.as_mut_ptr().cast(), state: 1, number, above: std::ptr::null_mut() }
    }
}

static CALLS: AtomicPtr<BindingCalls> = AtomicPtr::new(std::ptr::null_mut());

/// Gives FerroUI what .NET does for a binding. Once, before the first binding.
///
/// # Safety
/// `calls` is a table of functions that stay callable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_binding_calls(calls: *const BindingCalls) {
    // SAFETY: the caller's.
    CALLS.store(Box::leak(Box::new(unsafe { *calls })), Ordering::Release);
}

/// What a property follows without .NET: a property of the control its template is for, or, with no `source`, the resource with the number `key` of
/// a key ([`crate::managed_resources`]). With `place` an object that is no element looks there, and with a variant the resource is one of that.
#[repr(C)]
pub struct FollowedForm {
    pub source: *const FerroProperty,
    pub place: FerroHandle,
    pub key: i32,
    pub variant: i32,
}

/// The binding of a property to what it follows, and that of the property of FerroUI beside it.
#[derive(Clone)]
pub struct Reference(pub(crate) Rc<dyn BindingBase>, pub(crate) Option<Rc<dyn BindingBase>>);

/// The binding of a property to a property of the control a template is for. Both have values of one type.
fn templated(property: &FerroProperty, source: &'static FerroProperty) -> Reference {
    let own = own_beside(property).and_then(|_| own_beside(source));
    Reference(TemplateBinding::new(source), own.map(|source| TemplateBinding::new(source) as Rc<dyn BindingBase>))
}

/// Has a property of an object follow what `what` says, at a priority: the number of what does, for `ferro_avalonia_store_end`, 0 for a failure.
/// `expression` is what .NET has for it, which is kept as long. With no object it is made for the setter of a style (`SetterForm`), which takes it
/// over: its address comes back. UI thread only.
///
/// # Safety
/// The addresses are those of an object, or null, a property, what it follows and the form of an object of .NET.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_follow(
    object: *const FerroObject, property: *const FerroProperty, what: *const FollowedForm, priority: i32, expression: *const Form,
) -> i64 {
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property, what): (Option<&FerroObject>, &'static FerroProperty, &FollowedForm) = unsafe { (object.as_ref(), &*property, &*what) };
    // SAFETY: as above.
    let source: Option<&'static FerroProperty> = unsafe { what.source.as_ref() };
    // SAFETY: the caller's; an object keeps it from here on.
    let expression = object.map(|_| ManagedObject::new(unsafe { *expression }));
    let mut number = 0;
    ferroui_capi::call(|| {
        let made = source.map_or_else(|| resource(property, what), |source| Some(templated(property, source)));
        let Some(Reference(following, own)) = made else { return };
        let Some((object, expression)) = object.zip(expression) else {
            number = Box::into_raw(Box::new(Reference(following, own))) as i64;
            return;
        };
        let Some(priority) = priority_of(priority) else { return };
        // First the one FerroUI shows: when the other changes, it is there.
        let own = own_beside(property).zip(own).map(|(beside, own)| {
            let mut bound = None;
            both(object, [beside].into_iter(), || bound = Some(object.bind_binding_with_priority(beside, &*own, priority, None)));
            bound
        });
        number = keep_following(object, own.flatten(), object.bind_binding_with_priority(property, &*following, priority, None), expression);
        crate::shown::settle(object, property);
    });
    number
}

fn calls() -> &'static BindingCalls {
    // SAFETY: the table is leaked, and .NET gives no binding before it is there.
    unsafe { for_call(CALLS.load(Ordering::Acquire)).as_ref() }.expect("the functions of .NET are given before a binding is")
}

// ---- the values of an expression -------------------------------------------------------------------------------------

/// The values a binding of .NET gives a property of an object: each subscription is an expression of .NET.
pub(crate) struct BoundValues {
    pub(crate) binding: ManagedObject,
    pub(crate) target: WeakRef<FerroObject>,
    pub(crate) property: &'static FerroProperty,
}

/// Gives the values .NET has for a source to who asked for them.
struct Bound<T: 'static> {
    target: WeakRef<FerroObject>,
    observer: RefCell<Option<Rc<dyn IObserver<T>>>>,
    of: fn(Option<BoxedValue>) -> Option<T>,
    property: &'static FerroProperty,
    number: Cell<i64>,
    expression: Cell<Form>,
}

impl<T: 'static> Takes for Bound<T> {
    fn take(&self, value: Option<BindingValue<*const c_void>>, is_equal: bool) {
        let Some(value) = value else { return };
        let is_nothing = value.value_type() == BindingValueType::DO_NOTHING;
        let value = match value.to_optional() {
            // SAFETY: .NET wrote a value of the property.
            Some(place) => unsafe { take(self.property, kind_of(self.property), place) },
            None if is_nothing => return,
            None => Some(FerroProperty::unset_value()),
        };
        if let Some(target) = self.target.upgrade().filter(|_| is_equal) {
            note_equal(&target, self.property, value.as_deref().and_then(managed_object).as_ref());
        }
        // Who has the values may end them meanwhile: then .NET gets its object back.
        let observer = self.observer.borrow().clone();
        if let Some((observer, value)) = observer.zip((self.of)(value)) {
            observer.on_next(value);
        }
    }
}

impl<T: 'static> IDisposable for Bound<T> {
    fn dispose(&self) {
        if self.observer.take().is_none() {
            return;
        }
        let expression = self.expression.take();
        if expression.number != 0 {
            // SAFETY: .NET gave the function, and the object keeps the expression until this.
            unsafe { (calls().end)(&expression) };
        }
        // SAFETY: a change is told at once without room for it.
        unsafe { ferro_avalonia_store_end(self.number.get(), std::ptr::null_mut()) };
    }
}

impl BoundValues {
    fn follow<T: 'static>(&self, observer: Rc<dyn IObserver<T>>, of: fn(Option<BoxedValue>) -> Option<T>) -> Rc<dyn IDisposable> {
        let number = number_of(self.property);
        let target = self.target.upgrade().filter(|_| number != 0);
        // For an object or a property .NET does not know there is nothing to give.
        let Some((target, (data, _))) = target.and_then(|target| managed_of(&target).map(|managed| (target, managed))) else { return Disposable::empty() };
        let bound = Rc::new(Bound { target: self.target.clone(), observer: RefCell::new(Some(observer)), of, property: self.property, number: Cell::new(0), expression: Cell::default() });
        bound.number.set(keep_open(bound.clone(), bound.clone()));
        let mut room: Room = [0; 8];
        let mut followed = Followed::new(bound.number.get(), &mut room);
        // SAFETY: .NET gave the function and the object, and the rest lives through the call.
        unsafe { (calls().follow)(&self.binding.form(), data, number, &mut followed) };
        drop(target);
        bound.expression.set(followed.expression);
        // The value comes back with the answer: no call of .NET for it.
        if let Some(value) = given(followed.state, followed.value.cast_const()) {
            bound.take(Some(value), followed.state == EQUAL);
        }
        bound
    }
}

impl IObservable<Option<BoxedValue>> for BoundValues {
    fn subscribe(&self, observer: Rc<dyn IObserver<Option<BoxedValue>>>) -> Rc<dyn IDisposable> {
        self.follow(observer, Some)
    }
}

/// The values as a key frame takes them, which has none for the property as it is without it.
impl IObservable<BoxedValue> for BoundValues {
    fn subscribe(&self, observer: Rc<dyn IObserver<BoxedValue>>) -> Rc<dyn IDisposable> {
        self.follow(observer, |value| value.filter(|value| !value.is::<UnsetValueType>()))
    }
}

/// A control gave a property of FerroUI the binding: .NET binds the property it has beside that, and gives both each value.
struct BoundBeside {
    binding: ManagedObject,
    target: WeakRef<FerroObject>,
    beside: &'static FerroProperty,
}

impl IObservable<Option<BoxedValue>> for BoundBeside {
    fn subscribe(&self, _: Rc<dyn IObserver<Option<BoxedValue>>>) -> Rc<dyn IDisposable> {
        let Some(target) = self.target.upgrade() else { return Disposable::empty() };
        let mut expression = Form::default();
        // SAFETY: .NET gave the function, and the rest lives through the call.
        unsafe { (calls().bind)(&self.binding.form(), self.binding.holder() as *mut c_void, &*target, number_of(self.beside), &mut expression) };
        let expression = ManagedObject::new(expression);
        // SAFETY: .NET gave the function, and keeps the expression until this is dropped.
        Disposable::create(move || unsafe { (calls().end)(&expression.form()) })
    }
}

/// A binding of .NET as one of FerroUI: for the setters of styles, for what a control binds in the elements it makes, and wherever FerroUI makes
/// an expression for each of its objects. The holder of the object of .NET (a setter, a column) keeps it.
pub struct ManagedBinding(pub ManagedObject);

impl BindingBase for ManagedBinding {
    fn create_instance(&self, target: &FerroObject, property: Option<&'static FerroProperty>, _: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        let property = property.expect("a binding is for a property");
        if let (0, Some(beside)) = (number_of(property), net_beside(property)) {
            let values = BoundBeside { binding: self.0.clone(), target: target.to_weak(), beside };
            return UntypedObservableBindingExpression::new(Rc::new(values), BindingPriority::LocalValue);
        }
        let values = BoundValues { binding: self.0.clone(), target: target.to_weak(), property };
        UntypedObservableBindingExpression::new(Rc::new(values), BindingPriority::Style)
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

// ---- converters ------------------------------------------------------------------------------------------------------

const CONVERTS_TO_NUMBER: i32 = 0;
const CONVERTS_TO_TEXT: i32 = 1;
const CONVERTS_TO_DATE: i32 = 2;

/// A converter of .NET, which a control of FerroUI calls.
pub(crate) struct ManagedConverter(pub(crate) ManagedObject);

impl ManagedConverter {
    fn ask(&self, value: Option<&BoxedValue>, to: ValueType, is_back: bool) -> Result<MarkupValue, BindingError> {
        let mut given = ValueForm::none();
        let wanted = match to {
            to if to == ValueType::of::<String>() => CONVERTS_TO_TEXT,
            to if to == ValueType::of::<Option<DateTime>>() => CONVERTS_TO_DATE,
            _ => CONVERTS_TO_NUMBER,
        };
        write(&value.cloned(), &mut given);
        // SAFETY: .NET gave the function; the value and its text live through the call.
        if unsafe { (calls().convert)(&self.0.form(), is_back.into(), &mut given, wanted) } == 0 {
            // What a control says of a text it cannot read.
            return Err(BindingError::new(FormatError::new("The converter does not take the value.")));
        }
        // SAFETY: a text lives until .NET is called again.
        Ok(unsafe { value_of(&given) })
    }
}

impl IValueConverter for ManagedConverter {
    fn convert(&self, value: Option<&BoxedValue>, to: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.ask(value, to, false)
    }
    fn convert_back(&self, value: Option<&BoxedValue>, to: ValueType, _: Option<&BoxedValue>, _: &CultureInfo) -> Result<MarkupValue, BindingError> {
        self.ask(value, to, true)
    }
}
