//! The bindings of .NET, which are those of the original: .NET runs them, and writes their values to the properties itself. FerroUI asks for
//! one where it has the setter: the setter of a style and a key frame have an expression for each of their objects. Its values come as those
//! of any source of the store ([`crate::store::ferro_avalonia_store_next`]), by the number .NET is given with the question.

use crate::managed::managed_of;
use crate::managed_object::{Form, ManagedObject};
use crate::slots::{kind_of, take, ManagedDecimal, Room};
use crate::store::{ferro_avalonia_store_end, given, keep_following, keep_open, net_beside, number_of, own_beside, Takes};
use ferroui_base::data::converters::IValueConverter;
use ferroui_base::data::core::{UntypedObservableBindingExpression, ValueType};
use ferroui_base::data::{BindingBase, BindingError, BindingExpressionBase, BindingPriority, BindingValue, BindingValueType, TemplateBinding};
use ferroui_base::metadata::MarkupValue;
use ferroui_base::reactive::{Disposable, IDisposable, IObservable, IObserver};
use ferroui_base::utilities::{CultureInfo, Decimal};
use ferroui_base::{BoxedValue, FerroObject, FerroProperty, Ref, UnsetValueType, WeakRef};
use ferroui_capi::{FerroHandle, FerroStatus};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::atomic::{AtomicPtr, Ordering};

/// What .NET does for the bindings of FerroUI.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BindingCalls {
    /// Has the property with a number in .NET of an object, by its data, follow a binding: the values go to the source with the number, but for
    /// the one there is at once. Nothing is written for an object .NET does not know.
    pub follow: unsafe extern "C" fn(*const Form, *mut c_void, i32, i64, *mut Followed),
    /// Binds the property with a number in .NET of an element FerroUI made to a binding, which the object with this data holds: that keeps the
    /// expression, whose form is written.
    pub bind: unsafe extern "C" fn(*const Form, *mut c_void, *const FerroObject, i32, *mut Form),
    /// Ends an expression.
    pub end: unsafe extern "C" fn(*const Form),
    /// Has a converter of .NET convert a value in its place, back when the second argument says so, to a text when the last one does: whether it
    /// did. A text lives until the next call.
    pub convert: unsafe extern "C" fn(*const Form, u8, *mut ConvertedValue, u8) -> u8,
}

/// What .NET has for a binding it was asked for: the form of the expression, which the object keeps, and the value the expression has already,
/// with the state as [`crate::store::ferro_avalonia_store_next`] takes both. There is room for a value of every kind at `value`.
#[repr(C)]
pub struct Followed {
    pub expression: Form,
    pub value: *mut c_void,
    pub state: i32,
}

/// A value the controls of FerroUI have a converter for: `kind` is 1 for a text of `length` units, 2 for a decimal number of .NET, which lies in
/// `bits` and `more`, 0 for none.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ConvertedValue {
    pub kind: i64,
    pub text: *const u16,
    pub length: i64,
    pub bits: i64,
    pub more: i64,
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

/// Has a property of an object follow a property of the control its template is for: the number of what does, for `ferro_avalonia_store_end`,
/// 0 for a failure. Both properties have values of one type. `expression` is what .NET has for it, which is kept as long. UI thread only.
///
/// # Safety
/// The addresses are those of an object, two properties and the form of an object of .NET.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_template_follow(object: *const FerroObject, property: *const FerroProperty, source: *const FerroProperty, expression: *const Form) -> i64 {
    // SAFETY: the caller's; a property lives as long as the program.
    let (object, property, source, expression) = unsafe { (&*object, &*property, &*source, ManagedObject::new(*expression)) };
    let mut number = 0;
    ferroui_capi::call(|| {
        // First the one FerroUI shows: when the other changes, it is there.
        let own = own_beside(property).zip(own_beside(source)).map(|(property, source)| object.bind_binding(property, &*TemplateBinding::new(source)));
        number = keep_following(object, own, object.bind_binding(property, &*TemplateBinding::new(source)), expression);
    });
    number
}

fn calls() -> &'static BindingCalls {
    // SAFETY: the table is leaked, and .NET gives no binding before it is there.
    unsafe { CALLS.load(Ordering::Acquire).as_ref() }.expect("the functions of .NET are given before a binding is")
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
    observer: RefCell<Option<Rc<dyn IObserver<T>>>>,
    of: fn(Option<BoxedValue>) -> Option<T>,
    property: &'static FerroProperty,
    number: Cell<i64>,
    expression: Cell<Form>,
}

impl<T: 'static> Takes for Bound<T> {
    fn take(&self, value: Option<BindingValue<*const c_void>>) {
        // Who has the values may end them meanwhile.
        let observer = self.observer.borrow().clone();
        let (Some(observer), Some(value)) = (observer, value) else { return };
        let is_nothing = value.value_type() == BindingValueType::DO_NOTHING;
        let value = match value.to_optional() {
            // SAFETY: .NET wrote a value of the property.
            Some(place) => unsafe { take(self.property, kind_of(self.property), place) },
            None if is_nothing => return,
            None => Some(FerroProperty::unset_value()),
        };
        if let Some(value) = (self.of)(value) {
            observer.on_next(value);
        }
    }

    // Who asked for the values writes them.
    fn target(&self) -> Option<(Ref<FerroObject>, &'static FerroProperty)> {
        None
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
        ferro_avalonia_store_end(self.number.get());
    }
}

impl BoundValues {
    fn follow<T: 'static>(&self, observer: Rc<dyn IObserver<T>>, of: fn(Option<BoxedValue>) -> Option<T>) -> Rc<dyn IDisposable> {
        let number = number_of(self.property);
        let target = self.target.upgrade().filter(|_| number != 0);
        // For an object or a property .NET does not know there is nothing to give.
        let Some((target, (data, _))) = target.and_then(|target| managed_of(&target).map(|managed| (target, managed))) else { return Disposable::empty() };
        let bound = Rc::new(Bound { observer: RefCell::new(Some(observer)), of, property: self.property, number: Cell::new(0), expression: Cell::default() });
        bound.number.set(keep_open(bound.clone(), bound.clone()));
        let mut room: Room = [0; 8];
        let mut followed = Followed { expression: Form::default(), value: room.as_mut_ptr().cast(), state: 1 };
        // SAFETY: .NET gave the function and the object, and the rest lives through the call.
        unsafe { (calls().follow)(&self.binding.form(), data, number, bound.number.get(), &mut followed) };
        drop(target);
        bound.expression.set(followed.expression);
        // The value comes back with the answer: no call of .NET for it.
        if let Some(value) = given(followed.state, followed.value.cast_const()) {
            bound.take(Some(value));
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

/// A converter of .NET, which a control of FerroUI calls.
struct ManagedConverter(ManagedObject);

impl ManagedConverter {
    fn ask(&self, value: Option<&BoxedValue>, to: ValueType, is_back: bool) -> Result<MarkupValue, BindingError> {
        let text = value.and_then(|value| value.downcast_ref::<String>()).map(|text| text.encode_utf16().collect::<Vec<_>>());
        let number = value.and_then(|value| value.downcast_ref::<Decimal>());
        let (bits, more) = ManagedDecimal::of(number.unwrap_or(&Decimal::ZERO)).halves();
        let mut given = ConvertedValue {
            kind: if text.is_some() { 1 } else if number.is_some() { 2 } else { 0 },
            text: text.as_ref().map_or(std::ptr::null(), |text| text.as_ptr()),
            length: text.as_ref().map_or(0, |text| text.len() as i64),
            bits,
            more,
        };
        // SAFETY: .NET gave the function; the value and its text live through the call.
        if unsafe { (calls().convert)(&self.0.form(), is_back.into(), &mut given, (to == ValueType::of::<String>()).into()) } == 0 {
            return Err(BindingError::message("The converter does not take the value."));
        }
        Ok(match given.kind {
            // SAFETY: the text lives until .NET is called again.
            1 => Some(Rc::new(String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(given.text, given.length as usize) }))),
            2 => Some(Rc::new(ManagedDecimal::of_halves(given.bits, given.more).value())),
            _ => None,
        })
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

/// Gives a property of FerroUI a converter of .NET. UI thread only.
///
/// # Safety
/// `converter` is the place of an object of .NET, which is this side's from now on.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_set_converter(object: FerroHandle, property: i64, converter: *const Form) -> FerroStatus {
    // SAFETY: the caller's.
    let converter = Rc::new(ManagedConverter(ManagedObject::new(unsafe { converter.read() }))) as Rc<dyn IValueConverter>;
    crate::values::give(object, property, Some(converter))
}
