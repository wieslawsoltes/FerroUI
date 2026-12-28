//! Content that is an object of .NET, and the data templates that show it. FerroUI finds the template, sets the data context and keeps the
//! child, as for content of its own (`ferroui_controls::language_binding::content`). .NET is called once for each child: whether the template
//! matches the data, and what it builds for it.

use crate::managed::{for_call, managed_of, original_table, peer_data, status_of, template_numbered, ManagedTemplate};
use crate::managed_calls::HOOK_PRESENTERS;
use crate::managed_object::{Form, ManagedObject, ObjectData};
use crate::managed_popups::PlacementForm;
use crate::managed_resources::{number_of, write, write_transform, ValueForm};
use crate::managed_trees::{ferro_avalonia_owner_of, is_of_net};
use crate::records::record_of;
use crate::slots::{give, kind_of, ManagedProperties, ENUMERATION, FLAGS};
use crate::store::{both, call, give_untold, net_beside, tell_given};
use ferroui_base::data::core::{UntypedObservableBindingExpression, ValueTypes};
use ferroui_base::data::{BindingBase, BindingExpressionBase, BindingPriority, CompiledBinding};
use ferroui_base::input::KeyGesture;
use ferroui_base::media::ITransform;
use ferroui_base::reactive::{IDisposable, Subscription};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{BoxedValue, FerroObject, FerroObjectExtensions, FerroProperty, Ref, StyledElement, StyledProperty, StyledPropertyOptions, Upcast};
use ferroui_capi::{
    ferro_get_value, object_of, property_of, FerroHandle, FerroStatus, FerroValue, FerroValueData, FERRO_BAD_HANDLE, FERRO_TYPE_MISMATCH, FERRO_VALUE_TEXT,
};
use ferroui_capi_base::enums;
use ferroui_controls::language_binding::{Copied, CopiedFrom};
use ferroui_controls::language_binding::content::{give_made, give_search, set_hooks, take_search, ContentHooks, DataOf, Search};
use ferroui_controls::presenters::{as_content_presenter_host, ContentPresenter};
use ferroui_controls::templates::{DataTemplates, IControlTemplate, IDataTemplate, IRecyclingDataTemplate, ITemplateWithParam, ITreeDataTemplate};
use ferroui_controls::{Application, Control, ItemsControl, ItemsSource, MultiPage, NavigationPage};
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

/// The template is asked whether it matches the data.
const MATCHES: i32 = 1;
/// It builds.
const BUILDS: i32 = 2;
/// Whether it has the items below the data too, as that of a tree.
const HAS_BRANCHES: i32 = 4;
/// It gives those to an items control, which has the address `before`: `kept` is what ends that.
const BINDS: i32 = 8;
/// That ends: it is `object`.
const ENDS: i32 = 16;

/// What a template of .NET is asked, and what it answers.
#[repr(C)]
pub struct ShownForm {
    /// The data.
    pub data: ValueForm,
    /// The weak handle of the object of .NET that keeps what is built, null for none.
    pub keeper: *mut c_void,
    /// The address of the control the template built for the data before, null for none.
    pub before: *const c_void,
    /// The address of the control for the data, null for none.
    pub built: *const c_void,
    /// The .NET object of that control, unless it is the one before.
    pub kept: Form,
    /// The data as an object of .NET, where it came in another form.
    pub object: Form,
    /// 1 to ask whether the template matches, 2 to build, 3 for both. 4: whether it is one of a tree; 8: it gives the items below the data to
    /// the element `before`; 16: it gives them no longer.
    pub steps: i32,
}

/// What .NET does for content.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ContentCalls {
    /// Asks a template, by its weak handle: 0 when it does not match the data, 1 when it does or has built, 3 for one that takes the
    /// control it built before.
    pub show: unsafe extern "C" fn(ObjectData, *mut ShownForm) -> i32,
    /// Writes the text of an object as UTF-8 where there is room for it, and returns how many bytes it has. When the second argument says so, only
    /// that of a text: -1 for any other object.
    pub text: unsafe extern "C" fn(*const Form, bool, *mut u8, i32) -> i32,
    /// Has a function of an application say where a popup goes.
    pub place: unsafe extern "C" fn(*const Form, *mut PlacementForm),
}

/// The two contents of an event, with their forms.
struct Contents {
    /// The forms have the texts of these.
    _values: [Option<BoxedValue>; 2],
    forms: Box<[ValueForm; 2]>,
}

/// What a template built for the presenter that asked it.
struct Built {
    /// The template, by its data.
    template: *mut c_void,
    child: Option<Ref<Control>>,
    made: Option<Made>,
}

/// What comes with a child.
#[derive(Clone, Debug, PartialEq)]
struct Made {
    /// The template took the child it built before: the presenter has the object of that.
    is_same: bool,
    kept: Option<ManagedObject>,
    data: Option<ManagedObject>,
}

ferroui_base::styled_value!(Made);

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<ContentCalls>> = const { Cell::new(None) };
    /// What the template that matched last built with the same call.
    static BUILT: RefCell<Option<Built>> = const { RefCell::new(None) };
    static KEPT: OnceCell<&'static StyledProperty<ManagedObject>> = const { OnceCell::new() };
    static MEMBER: OnceCell<&'static StyledProperty<ManagedObject>> = const { OnceCell::new() };
    static FOLLOWS: OnceCell<&'static StyledProperty<Follows>> = const { OnceCell::new() };
    /// The item of the container .NET has prepared now.
    static PREPARED: RefCell<ManagedObject> = RefCell::new(ManagedObject::default());
}

/// The property a presenter has the .NET object of its child in, which lives as long as that is shown.
fn kept_property() -> &'static StyledProperty<ManagedObject> {
    KEPT.with(|known| *known.get_or_init(|| FerroProperty::register_with::<ManagedProperties, ManagedObject>("KeptChild", StyledPropertyOptions::new(ManagedObject::default()))))
}

/// What has an element follow the data context another one has in .NET, as long as it is there.
#[derive(Clone, Default)]
struct Follows(Option<Rc<Subscription>>);

impl PartialEq for Follows {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(one), Some(other)) => Rc::ptr_eq(one, other),
            (one, other) => one.is_none() && other.is_none(),
        }
    }
}

impl std::fmt::Debug for Follows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Follows")
    }
}

ferroui_base::styled_value!(Follows);

/// The property an element has that in.
fn follows_property() -> &'static StyledProperty<Follows> {
    FOLLOWS.with(|known| *known.get_or_init(|| FerroProperty::register_with::<ManagedProperties, Follows>("Follows", StyledPropertyOptions::new(Follows::default()))))
}

/// The property an items control has the template in that .NET made to show a member of each item (`DisplayMemberBinding`).
fn member_template_property() -> &'static StyledProperty<ManagedObject> {
    MEMBER.with(|known| *known.get_or_init(|| FerroProperty::register_with::<ManagedProperties, ManagedObject>("MemberTemplate", StyledPropertyOptions::new(ManagedObject::default()))))
}

/// The property of .NET beside one of FerroUI whose values are objects of .NET.
fn beside(own: &FerroProperty) -> Option<&'static StyledProperty<ManagedObject>> {
    net_beside(own).and_then(FerroProperty::as_styled::<ManagedObject>)
}

/// Sets what .NET does for content. Once, before the first template. UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_content_calls(calls: *const ContentCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
    ValueTypes::register_display::<ManagedObject>();
    ferroui_base::language_binding::set_text_of(|value| text_of(value.downcast_ref::<ManagedObject>()?, true));
    set_hooks(&ContentHooks { data_context, child, register });
}

/// The text of an object of .NET, with `is_text` only of one that is a text. FerroUI keeps none: it asks when it shows or compares one.
fn text_of(object: &ManagedObject, is_text: bool) -> Option<String> {
    let calls = for_call(CALLS.with(Cell::get))?;
    let mut text = vec![0; 128];
    loop {
        // SAFETY: .NET gave the function; the form and the room live through the call.
        let length = unsafe { (calls.text)(&object.form(), is_text, text.as_mut_ptr(), text.len() as i32) };
        let length = usize::try_from(length).ok()?;
        let is_whole = length <= text.len();
        text.resize(length, 0);
        if is_whole {
            return Some(String::from_utf8(text).unwrap_or_else(|text| String::from_utf8_lossy(text.as_bytes()).into_owned()));
        }
    }
}

/// The text of an object of .NET, where FerroUI shows one without a template.
impl std::fmt::Display for ManagedObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&text_of(self, false).unwrap_or_default())
    }
}

/// The weak handle of the .NET object that keeps what a presenter shows: its own, or that of the element of .NET around it.
fn keeper_of(presenter: &FerroObject) -> *mut c_void {
    if is_of_net(presenter) {
        return record_of(presenter).map_or(std::ptr::null_mut(), |record| record.data.get());
    }
    // SAFETY: the address of an object that is there.
    let owner = unsafe { ferro_avalonia_owner_of(presenter) };
    // 1 stands for an element without an object of .NET.
    if owner == 1 { std::ptr::null_mut() } else { owner as *mut c_void }
}

/// Has a function of .NET say where a popup goes: it stays where it is without one.
pub(crate) fn place(function: &ManagedObject, form: &mut PlacementForm) {
    if let Some(calls) = for_call(CALLS.with(Cell::get)) {
        // SAFETY: .NET gave the function, and both live through the call.
        unsafe { (calls.place)(&function.form(), form) };
    }
}

/// Asks a template of .NET. `None`: it does not match.
fn ask(template: &ManagedTemplate, data: Option<&BoxedValue>, steps: i32, search: Option<&Search>) -> Option<Built> {
    let calls = for_call(CALLS.with(Cell::get))?;
    let mut form = ShownForm {
        data: ValueForm::none(),
        keeper: search.map_or(std::ptr::null_mut(), |search| keeper_of((*search.presenter).upcast())),
        before: std::ptr::null(),
        built: std::ptr::null(),
        kept: Form::default(),
        object: Form::default(),
        steps,
    };
    if !write(&data.cloned(), &mut form.data) {
        return None;
    }
    if let Some((known, child)) = search.and_then(|search| search.before.as_ref()) {
        if data_of_template(known) == Some(template.data) {
            form.before = std::ptr::from_ref::<FerroObject>((**child).upcast()).cast();
        }
    }
    // SAFETY: .NET gave the function and the template, and the form lives through the call.
    let answer = unsafe { (calls.show)(template.data, &mut form) };
    if answer == 0 {
        return None;
    }
    template.recycles.set(answer == 3);
    let some = |form: Form| (form.number != 0).then(|| ManagedObject::new(form));
    let made = Made { is_same: !form.before.is_null() && form.built == form.before, kept: some(form.kept), data: some(form.object) };
    // SAFETY: .NET gave the address of an object it keeps.
    let child = unsafe { form.built.cast::<FerroObject>().as_ref() }.and_then(|built| built.to_ref().cast::<Control>());
    Some(Built { template: template.data, child, made: search.map(|_| made) })
}

pub(crate) fn data_of_template(template: &Rc<dyn IDataTemplate>) -> Option<*mut c_void> {
    template.as_any()?.downcast_ref::<ManagedTemplate>().map(|template| template.data)
}

impl ITemplateWithParam<Option<BoxedValue>, Option<Ref<Control>>> for ManagedTemplate {
    fn build(&self, data: &Option<BoxedValue>) -> Option<Ref<Control>> {
        self.build_with_existing(data.as_ref(), None)
    }
}

impl IDataTemplate for ManagedTemplate {
    fn match_(&self, data: Option<&BoxedValue>) -> bool {
        let Some(search) = take_search() else { return ask(self, data, MATCHES, None).is_some() };
        match ask(self, data, MATCHES | BUILDS, Some(&search)) {
            Some(built) => {
                BUILT.with(|slot| *slot.borrow_mut() = Some(built));
                true
            }
            None => {
                give_search(search);
                false
            }
        }
    }

    fn as_recycling_data_template(&self) -> Option<&dyn IRecyclingDataTemplate> {
        self.recycles.get().then_some(self as &dyn IRecyclingDataTemplate)
    }

    fn as_tree_data_template(&self) -> Option<&dyn ITreeDataTemplate> {
        let is_tree = self.has_branches.get().or_else(|| {
            let is_tree = tell_template(self, HAS_BRANCHES, |_| ())?.0 != 0;
            self.has_branches.set(Some(is_tree));
            Some(is_tree)
        });
        (is_tree == Some(true)).then_some(self as &dyn ITreeDataTemplate)
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

/// Asks a template of .NET something else than to build: its answer, and the form with it.
fn tell_template(template: &ManagedTemplate, step: i32, fill: impl FnOnce(&mut ShownForm)) -> Option<(i32, ShownForm)> {
    let calls = for_call(CALLS.with(Cell::get))?;
    let mut form = ShownForm {
        data: ValueForm::none(),
        keeper: std::ptr::null_mut(),
        before: std::ptr::null(),
        built: std::ptr::null(),
        kept: Form::default(),
        object: Form::default(),
        steps: step,
    };
    fill(&mut form);
    // SAFETY: .NET gave the function and the template, and the form lives through the call.
    let answer = unsafe { (calls.show)(template.data, &mut form) };
    Some((answer, form))
}

/// The items a template of .NET gives an items control, until this is disposed of.
struct Branches {
    template: Option<Rc<ManagedTemplate>>,
    kept: Cell<Option<ManagedObject>>,
}

impl IDisposable for Branches {
    fn dispose(&self) {
        if let Some((template, kept)) = self.template.as_ref().zip(self.kept.take()) {
            tell_template(template, ENDS, |form| form.object = kept.form());
        }
    }
}

impl ITreeDataTemplate for ManagedTemplate {
    fn bind_children(&self, target: &FerroObject, _: &'static FerroProperty, item: &BoxedValue) -> Rc<dyn IDisposable> {
        let bound = tell_template(self, BINDS, |form| {
            form.before = std::ptr::from_ref(target).cast();
            write(&Some(item.clone()), &mut form.data);
        });
        let kept = bound.map(|(_, form)| form.kept).filter(|kept| kept.number != 0).map(ManagedObject::new);
        Rc::new(Branches { template: self.this.upgrade(), kept: Cell::new(kept) })
    }
}

impl IRecyclingDataTemplate for ManagedTemplate {
    fn build_with_existing(&self, data: Option<&BoxedValue>, _: Option<Ref<Control>>) -> Option<Ref<Control>> {
        let known = BUILT.with(|slot| slot.borrow_mut().take()).filter(|built| built.template == self.data);
        let built = match known {
            Some(built) => built,
            None => ask(self, data, BUILDS, None)?,
        };
        if let Some(made) = built.made {
            give_made(Rc::new(made));
        }
        built.child
    }
}

/// Gives a presenter the data context .NET sees, where FerroUI gives it its own: the same object.
fn data_context(presenter: &ContentPresenter, made: Option<&BoxedValue>, data: DataOf<'_>) {
    let Some(property) = beside(StyledElement::data_context_property().as_property()) else { return };
    let object: &FerroObject = presenter.upcast();
    let value = match data {
        DataOf::Nothing => None,
        // It has that of the tab, which it follows ([`copied`]).
        DataOf::Given => return,
        DataOf::Content(None) => (is_of_net(object) || made.is_some()).then(ManagedObject::default),
        DataOf::Content(Some(content)) => content
            .downcast_ref::<ManagedObject>()
            .cloned()
            .or_else(|| {
                // The object of .NET FerroUI has as a text or an element of its own.
                Some(object.get_value(beside(ContentPresenter::content_property().as_property()).filter(|_| is_of_net(object))?))
            })
            .or_else(|| made.and_then(|made| made.downcast_ref::<Made>()?.data.clone())),
    };
    match value {
        Some(value) => presenter.set_value(property, value),
        None if presenter.is_set(property.as_property()) => presenter.clear_value(property),
        None => {}
    }
}

/// Gives an element values for a control of FerroUI (`write`), and what .NET has beside them. A data context it gets from another object is that of the object
/// from now on, until it gets another value from a control: FerroUI's own has no value for an object of .NET, and tells nobody of another one.
pub(crate) fn copied(target: &FerroObject, values: &[Copied<'_>], write: &mut dyn FnMut()) {
    let follows = FOLLOWS.with(|known| known.get().copied());
    if let Some(follows) = follows.filter(|follows| target.is_set(follows.as_property())) {
        target.clear_value(follows);
    }
    give_copied(target, values, write);
    let context = StyledElement::data_context_property().as_property();
    let given = values.iter().find_map(|value| match value.from {
        CopiedFrom::Property(source, from) if std::ptr::eq(value.property, context) && std::ptr::eq(from, context) => Some(source),
        _ => None,
    });
    let Some((source, net)) = given.zip(net_beside(context)) else { return };
    let shown = target.to_weak();
    let heard = source.property_changed_for(net.id(), move |change| {
        let Some(target) = shown.upgrade() else { return };
        let value = Copied { property: context, from: CopiedFrom::Property(change.sender(), context), is_current: false };
        give_copied(&target, &[value], &mut || ());
    });
    target.set_value(follows_property(), Follows(Some(Rc::new(heard))));
}

/// Gives the values: those of .NET first, as what FerroUI shows for one may ask for it. .NET hears of them when both sides have theirs.
fn give_copied(target: &FerroObject, values: &[Copied<'_>], write: &mut dyn FnMut()) {
    let mut told = Vec::new();
    for value in values {
        let Some(property) = net_beside(value.property) else { continue };
        let given = match value.from {
            CopiedFrom::Nothing => ManagedObject::default(),
            CopiedFrom::Property(source, from) => match beside(from).map(|from| source.get_value(from)) {
                Some(given) if given.form().number != 0 => given,
                _ if std::ptr::eq(from, ItemsControl::item_template_property().as_property()) => source.get_value(member_template_property()),
                _ => ManagedObject::default(),
            },
            CopiedFrom::Item => PREPARED.with(|prepared| prepared.borrow().clone()),
        };
        told.extend(give_untold(target, property, || match property.as_styled::<ManagedObject>() {
            Some(property) if value.is_current => target.set_current_value(property, given),
            Some(property) if given.form().number != 0 => target.set_value(property, given),
            _ => target.clear_value_untyped(property),
        }));
    }
    both(target, values.iter().map(|value| value.property), write);
    for given in &told {
        tell_given(target, given);
    }
    values.iter().filter_map(|value| net_beside(value.property)).for_each(|net| crate::shown::settle(target, net));
}

/// Has what .NET has beside a property of an element follow what it has beside the property `of` a control or a flyout, whose value FerroUI has bound
/// the first one to: it is read when that value is another one, so both are there by then.
pub(crate) fn bound(target: &FerroObject, property: &'static FerroProperty, from: &FerroObject, of: &'static FerroProperty) -> Option<Rc<dyn IDisposable>> {
    let (known, read, source) = (beside(property)?, beside(of)?, from.to_weak());
    let values = from.get_binding_observable_untyped_with(of, move |_| source.upgrade().map(|from| from.get_value(read)).unwrap_or_default());
    Some(target.bind_value(known, values, BindingPriority::Template))
}

/// Gives a container what it shows of an item, as the class of FerroUI does: with the item as .NET has it, which is the data context of the
/// container for number 0 here, and as FerroUI has it, an element (`element`), a text (`text`, `length` units of UTF-16) or that object. What .NET
/// has beside the values follows. UI thread only.
///
/// # Safety
/// `control`, `container` and `element` are addresses of objects, the last one null for none.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_prepare_container(
    control: *const FerroObject,
    container: *const FerroObject,
    item: Form,
    element: *const FerroObject,
    text: *const u16,
    length: i32,
    index: i32,
) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (control, container, element) = unsafe { (&*control, (*container).to_ref(), element.as_ref()) };
    let (Some(control), Some(container)) = (control.downcast_ref::<ItemsControl>(), container.cast::<Control>()) else { return FERRO_TYPE_MISMATCH };
    let known = if item.number != 0 {
        ManagedObject::new(item)
    } else {
        beside(StyledElement::data_context_property().as_property()).map(|context| container.get_value(context)).unwrap_or_default()
    };
    let own: Option<BoxedValue> = match element {
        Some(element) => element.to_ref().cast::<Control>().map(|element| Rc::new(element) as BoxedValue),
        // SAFETY: the caller's.
        None if !text.is_null() => Some(Rc::new(crate::values::text_of(unsafe { std::slice::from_raw_parts(text, length.max(0) as usize) }))),
        None => (known.form().number != 0).then(|| Rc::new(known.clone()) as BoxedValue),
    };
    call(|| prepare(control, &container, known, &own, index))
}

/// Has the class of FerroUI prepare a container with an item as .NET has it (`known`) and as FerroUI has it.
fn prepare(control: &ItemsControl, container: &Ref<Control>, known: ManagedObject, own: &Option<BoxedValue>, index: i32) {
    /// The item of the container around this one, also when a handler panics.
    struct Above(ManagedObject);
    impl Drop for Above {
        fn drop(&mut self) {
            PREPARED.with(|prepared| prepared.replace(std::mem::take(&mut self.0)));
        }
    }
    let _above = Above(PREPARED.with(|prepared| prepared.replace(known)));
    (original_table(control).prepare_container_for_item_override)(control, container, own, index);
}

/// Gives a container an item .NET keeps for it: its data context, and what it shows, as the class of FerroUI does. `item` is none where there is no
/// item, and has the number 0 for the one that is the data context of the container already. `text` is there for an item that is one: with no bytes the
/// text is longer than there was room for.
pub(crate) fn give_item(control: &ItemsControl, container: &Ref<Control>, item: Option<Form>, text: Option<Option<&[u8]>>, index: i32) {
    let context = beside(StyledElement::data_context_property().as_property());
    let known = match (item, context) {
        (Some(form), Some(context)) if form.number == 0 => container.get_value(context),
        (item, _) => ManagedObject::new(item.unwrap_or_default()),
    };
    if let Some(context) = context {
        container.set_value(context, known.clone());
    }
    let own: Option<BoxedValue> = match text {
        Some(text) => Some(Rc::new(text.map_or_else(|| known.to_string(), |text| String::from_utf8_lossy(text).into_owned()))),
        None => (known.form().number != 0).then(|| Rc::new(known.clone()) as BoxedValue),
    };
    prepare(control, container, known, &own, index);
}

/// Takes away from a container what it shows of an item, as the class of FerroUI does. UI thread only.
///
/// # Safety
/// Both are addresses of objects.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_clear_container(control: *const FerroObject, container: *const FerroObject) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (control, container) = unsafe { (&*control, (*container).to_ref()) };
    let (Some(control), Some(container)) = (control.downcast_ref::<ItemsControl>(), container.cast::<Control>()) else { return FERRO_TYPE_MISMATCH };
    call(|| (original_table(control).clear_container_for_item_override)(control, &container))
}

// What a panel has done with a container (`FerroContainer` in .NET).
/// It gets what it shows, its theme and its data.
const CONTAINER_PREPARE: i32 = 0;
/// It is in the panel.
const CONTAINER_PREPARED: i32 = 1;
/// It shows the same item at another index.
const CONTAINER_MOVED: i32 = 2;
/// It is let go of.
const CONTAINER_CLEAR: i32 = 3;

/// What the generator of an items control does with a container, for a panel of an application that makes its own (`CONTAINER_…`): the members the
/// control overrides and its events come from there. UI thread only.
///
/// # Safety
/// Both are addresses of objects.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_container_step(control: *const FerroObject, container: *const FerroObject, what: i32, index: i32, before: i32) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (control, container) = unsafe { (&*control, (*container).to_ref()) };
    let (Some(control), Some(container)) = (control.downcast_ref::<ItemsControl>(), container.cast::<Control>()) else { return FERRO_TYPE_MISMATCH };
    call(|| {
        let (generator, items) = (control.item_container_generator(), control.items_view());
        let item = usize::try_from(index).ok().filter(|index| *index < items.count()).and_then(|index| items.get_at(index));
        match what {
            CONTAINER_PREPARE => generator.prepare_item_container(&container, &item, index),
            CONTAINER_PREPARED => generator.item_container_prepared(&container, &item, index),
            CONTAINER_MOVED => generator.item_container_index_changed(&container, before, index),
            CONTAINER_CLEAR => generator.clear_item_container(&container),
            _ => {}
        }
    })
}

/// Gives an items control the template that shows a member of each item, by its handle, or none (0), with the object it is in .NET. UI thread only.
///
/// # Safety
/// `control` is the address of an object.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_member_template(control: *const FerroObject, template: i64, object: Form) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let Some(control) = (unsafe { (*control).downcast_ref::<ItemsControl>() }) else { return FERRO_TYPE_MISMATCH };
    call(|| {
        control.set_value(member_template_property(), if object.number != 0 { ManagedObject::new(object) } else { ManagedObject::default() });
        // The template of the control has none of it: an application gives it that or the member.
        let template = template_numbered(template).map(|template| Some(template as Rc<dyn IDataTemplate>));
        crate::shown::kept_there(control.upcast(), ItemsControl::item_template_property(), template);
    })
}

/// The binding of a content to the item an element shows, which is the data context .NET has: the contents of both sides follow it.
pub(crate) struct ItemBinding;

impl BindingBase for ItemBinding {
    fn create_instance(&self, target: &FerroObject, property: Option<&'static FerroProperty>, anchor: Option<&Ref<FerroObject>>) -> Rc<dyn BindingExpressionBase> {
        let Some(item) = beside(StyledElement::data_context_property().as_property()) else {
            return CompiledBinding::empty().create_instance(target, property, anchor);
        };
        let (content, weak) = (property.and_then(beside), target.to_weak());
        let items = target.get_observable_with(item, move |item| {
            if let Some((target, content)) = weak.upgrade().zip(content) {
                target.set_value(content, item.clone());
            }
            // As the store takes the value of an expression: one of the type of the property.
            let item = item.native().or_else(|| (item.form().number != 0).then(|| Rc::new(item) as BoxedValue));
            Some(Rc::new(item) as BoxedValue)
        });
        UntypedObservableBindingExpression::new(items, BindingPriority::LocalValue)
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

/// Keeps the .NET object of the child of a presenter, which only a template of .NET made, until there is another child.
fn child(presenter: &ContentPresenter, made: Option<BoxedValue>) {
    let made = made.as_ref().and_then(|made| made.downcast_ref::<Made>());
    if made.is_some_and(|made| made.is_same) {
        return;
    }
    match made.and_then(|made| made.kept.clone()) {
        Some(kept) => presenter.set_value(kept_property(), kept),
        None if presenter.is_set(kept_property().as_property()) => presenter.clear_value(kept_property()),
        None => {}
    }
}

fn register(host: &FerroObject, presenter: &ContentPresenter) -> Option<bool> {
    record_of(host).filter(|record| record.hooks.get() & HOOK_PRESENTERS != 0)?;
    let (data, calls) = managed_of(host)?;
    // SAFETY: .NET gave the function and the data for this object.
    Some(unsafe { (calls.register_presenter)(data, std::ptr::from_ref::<FerroObject>(presenter.upcast()).cast()) })
}

/// What the class of FerroUI of a control answers a content presenter in its template: whether it shows its content there. UI thread only.
///
/// # Safety
/// Both are addresses of objects.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_presenter_register(host: *const FerroObject, presenter: *const FerroObject) -> bool {
    // SAFETY: the caller's.
    let (host, presenter) = unsafe { (&*host, &*presenter) };
    let mut is_shown = false;
    call(|| {
        if let (Some(host), Some(presenter)) = (as_content_presenter_host(host), presenter.downcast_ref::<ContentPresenter>()) {
            is_shown = host.register_content_presenter(presenter);
        }
    });
    is_shown
}

/// The data templates of a control, or of an application of .NET, where an object is one of these.
pub(crate) fn templates_of(owner: &FerroObject) -> Option<DataTemplates> {
    match owner.downcast_ref::<Control>() {
        Some(control) => Some(control.data_templates()),
        None => owner.downcast_ref::<Application>().map(Application::data_templates),
    }
}

/// Reads the value FerroUI gave an element it made itself, as [`read_own`]: whether there is one. The kind of the form is 7 for a data template
/// of .NET, with its weak handle, 11 for `length` colors, and 12 for a value the object .NET makes for it owns by the handle. UI thread only.
///
/// # Safety
/// `form` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_own_object(element: FerroHandle, id: i64, form: *mut ValueForm) -> FerroStatus {
    // SAFETY: the caller's.
    let form = unsafe { &mut *form };
    *form = ValueForm::none();
    if object_of(element).is_none() {
        return FERRO_BAD_HANDLE;
    }
    status_of(|| {
        read_own(element, id, form);
    })
}

/// What a property of an element of FerroUI has, as .NET reads it (`NativeResources.Read`): a value both sides know, the number of a member of an
/// enumeration, an object, or a text for a value that has one it can be read from. What `form` has the address of lives until the next call.
/// False: there is nothing .NET can have.
fn read_own(element: FerroHandle, id: i64, form: &mut ValueForm) -> bool {
    // Its class may be one without the property.
    let Some((object, property)) = object_of(element).and_then(|object| property_of(&object, id).map(|property| (object, property))) else { return false };
    if crate::shown::is_kept(&object, property) {
        return false;
    }
    read_value(&object, property, form).unwrap_or_else(|| read_text(element, id, form))
}

/// [`read_own`] for a property that is known; `None` for a value that only has a text ([`read_text`]).
pub(crate) fn read_value(object: &FerroObject, property: &'static FerroProperty, form: &mut ValueForm) -> Option<bool> {
    let value = object.get_value_untyped(property);
    if let Some(source) = (*value).as_any().downcast_ref::<Option<ItemsSource>>() {
        return Some(source.as_ref().is_none_or(|source| write_list(object, source, form)));
    }
    let Some((is_written, value)) = write_of(property, value, form) else { return write_pages(object, property, form).then_some(true) };
    let before = LAST.with(|last| last.replace(value));
    drop(before);
    Some(is_written)
}

/// Writes a value of a property as [`read_own`] gives it: whether there is one, and what has to be there as long as the form is read.
pub(crate) fn write_of(property: &'static FerroProperty, value: BoxedValue, form: &mut ValueForm) -> Option<(bool, Option<BoxedValue>)> {
    /// The kinds of the numbers of 64 and of 32 bits (`slots.rs`).
    const LONG: i32 = 12;
    const INT: i32 = 4;
    /// A key with its modifiers, which is no value .NET has the handle of.
    const KEYS: i32 = 7;
    /// A variant of the theme, by its number (`ThemeVariant.Of`).
    const VARIANT: i32 = 8;
    let kind = kind_of(property);
    if let Some(template) = (*value).as_any().downcast_ref::<Option<Rc<dyn IDataTemplate>>>() {
        if let Some(data) = template.as_ref().and_then(data_of_template) {
            (form.what, form.value) = (7, data as u64);
        }
        return Some((form.what != 0, None));
    }
    if let Some(template) = (*value).as_any().downcast_ref::<Option<Rc<dyn IControlTemplate>>>() {
        if let Some(template) = template {
            crate::managed::write_template(template, form);
        }
        return Some((form.what != 0, None));
    }
    // SAFETY: four numbers have room for a value of every kind.
    if (kind == ENUMERATION || kind >= FLAGS) && unsafe { give(property, kind, (*value).as_any(), std::ptr::addr_of_mut!(form.value).cast()) } {
        (form.what, form.kind) = (1, if kind == ENUMERATION { LONG } else { INT });
        return Some((true, None));
    }
    // A list has no text that says anything of it.
    if (*value).as_any().is::<Option<ItemsSource>>() {
        return Some((false, None));
    }
    if crate::beside::kind_of_property(property.property_type()) != 0 {
        return Some((crate::beside::write((*value).as_any(), form) && form.what != 0, None));
    }
    if let Some(transform) = (*value).as_any().downcast_ref::<Option<Rc<dyn ITransform>>>() {
        return Some((write_transform(transform.as_deref(), form), None));
    }
    if let Some((class, handle)) = crate::values::owned_value((*value).as_any()) {
        (form.what, form.kind, form.value) = (12, class, handle);
        return Some((true, None));
    }
    if let Some(Some(gesture)) = (*value).as_any().downcast_ref::<Option<KeyGesture>>() {
        (form.what, form.kind, form.value, form.second) = (12, KEYS, enums::key_to(gesture.key()) as u64, gesture.key_modifiers().bits() as u64);
        return Some((true, None));
    }
    if let Some(variant) = (*value).as_any().downcast_ref::<Option<ThemeVariant>>() {
        (form.what, form.kind, form.value) = (12, VARIANT, number_of(variant.as_ref()) as u64);
        return Some((true, None));
    }
    let value = ValueTypes::normalize(value);
    write(&value, form).then_some((true, value))
}

/// Writes where .NET has the list a control of FerroUI gave an element of its template (`NativeResources.Read`): it is the one with the items, or with the pages, of
/// that control. False for any other list.
fn write_list(object: &FerroObject, source: &ItemsSource, form: &mut ValueForm) -> bool {
    let Some(owner) = object.downcast_ref::<StyledElement>().and_then(StyledElement::templated_parent) else { return false };
    let is_its = crate::managed::has_items(&owner, source) || owner.downcast_ref::<MultiPage>().is_some_and(|page| page.pages_items_source().as_ref() == Some(source));
    let Some(data) = peer_data(&owner).filter(|_| is_its) else { return false };
    (form.what, form.value) = (13, data as u64);
    true
}

/// Writes where .NET has the pages a navigation page begins with, which are those on its stack: it is the one with them. False for any other list.
fn write_pages(object: &FerroObject, property: &'static FerroProperty, form: &mut ValueForm) -> bool {
    let is_its = property == MultiPage::pages_property().as_property() && object.downcast_ref::<NavigationPage>().is_some();
    let Some(data) = peer_data(object).filter(|_| is_its) else { return false };
    (form.what, form.value) = (13, data as u64);
    true
}

/// Writes a value a property had, or has, as [`read_own`]. What `form` has the address of lives until the next call.
pub(crate) fn read_told(object: Option<&FerroObject>, property: &'static FerroProperty, value: BoxedValue, form: &mut ValueForm) {
    if let (Some(object), Some(Some(source))) = (object, (*value).as_any().downcast_ref::<Option<ItemsSource>>()) {
        write_list(object, source, form);
        return;
    }
    let kept = match write_of(property, value.clone(), form) {
        Some((_, kept)) => kept,
        None => {
            let text = ValueTypes::try_to_string(&*value).map(|text| Rc::new(text) as BoxedValue);
            write(&text, form);
            text
        }
    };
    let before = LAST.with(|last| last.replace(kept));
    drop(before);
}

/// Writes the text a value has that has no other form: whether there is one.
pub(crate) fn read_text(element: FerroHandle, id: i64, form: &mut ValueForm) -> bool {
    let mut text = FerroValue { kind: FERRO_VALUE_TEXT, reserved: 0, data: FerroValueData { integer: 0 } };
    // SAFETY: `text` is one value, and the kind names its member.
    unsafe {
        if ferro_get_value(element, id, FERRO_VALUE_TEXT, &mut text) != ferroui_capi::FERRO_OK {
            return false;
        }
        (form.what, form.text, form.length) = (3, text.data.text.data.cast(), text.data.text.length);
    }
    true
}

ferroui_base::ferro_thread_local! {
    /// Keeps the text .NET reads after a call until the next one.
    static LAST: RefCell<Option<BoxedValue>> = const { RefCell::new(None) };
    static CONTENTS: RefCell<Option<Contents>> = const { RefCell::new(None) };
}

/// Two contents of an event as .NET reads them: their forms live until the next call.
pub(crate) fn contents_of(values: [Option<&BoxedValue>; 2]) -> *mut c_void {
    let values = values.map(Option::<&BoxedValue>::cloned);
    let mut forms = Box::new([ValueForm::none(); 2]);
    for (value, form) in values.iter().zip(forms.iter_mut()) {
        write(value, form);
    }
    // What the contents of before are is dropped when nobody has the place any more.
    let before = CONTENTS.with(|contents| contents.replace(Some(Contents { _values: values, forms })));
    drop(before);
    CONTENTS.with(|contents| contents.borrow_mut().as_mut().map_or(std::ptr::null_mut(), |now| std::ptr::from_mut(&mut *now.forms).cast()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class, make};
    use crate::managed::ferro_avalonia_template;
    use crate::managed_styles::ferro_avalonia_list_change;
    use crate::managed_calls::HOOK_ROOT;
    use ferroui_controls::Border;

    ferroui_base::ferro_thread_local! {
        /// What the templates were asked: the template, the steps, and whether there was a control of before.
        static ASKED: RefCell<Vec<(usize, i32, bool)>> = const { RefCell::new(Vec::new()) };
        static CONTROLS: RefCell<Vec<Ref<Border>>> = const { RefCell::new(Vec::new()) };
    }

    /// A template of 8 matches nothing; one of 16 takes the control it built before.
    unsafe extern "C" fn show(template: *mut c_void, form: *mut ShownForm) -> i32 {
        // SAFETY: the form lives through the call.
        let form = unsafe { &mut *form };
        ASKED.with(|asked| asked.borrow_mut().push((template as usize, form.steps, !form.before.is_null())));
        if template as usize == 8 {
            return 0;
        }
        form.built = form.before;
        if form.built.is_null() {
            let border = Border::new();
            form.built = std::ptr::from_ref::<FerroObject>((*border).upcast()).cast();
            form.kept = Form { number: 1 << 16 | 1, serial: 1 };
            CONTROLS.with(|controls| controls.borrow_mut().push(border));
        }
        3
    }

    /// The object with the serial 3 is a text.
    unsafe extern "C" fn text(object: *const Form, is_text: bool, room: *mut u8, _: i32) -> i32 {
        // SAFETY: the form lives through the call.
        if is_text && unsafe { (*object).serial } != 3 {
            return -1;
        }
        // SAFETY: there is room for more than this.
        unsafe { std::ptr::copy_nonoverlapping(b"data".as_ptr(), room, 4) };
        4
    }

    unsafe extern "C" fn place(_: *const Form, _: *mut PlacementForm) {}

    fn asked() -> Vec<(usize, i32, bool)> {
        ASKED.with(RefCell::take)
    }

    /// Called by the test of what needs the UI thread.
    pub(crate) fn a_child_takes_one_call() {
        crate::managed_trees::tests::start();
        let before = CALLS.with(Cell::get);
        // SAFETY: the functions live as long as the process.
        unsafe { ferro_avalonia_content_calls(&ContentCalls { show, text, place }) };
        let numbers = [8usize, 16].map(|data| ferro_avalonia_template(data as *mut c_void));
        let (root, presenter) = (make(class("Border", HOOK_ROOT)), ContentPresenter::new());
        // Only one in a tree keeps its child when it gets other content.
        root.object.downcast_ref::<Border>().unwrap().set_child(Some(presenter.clone().upcast()));
        let object: &FerroObject = (*presenter).upcast();
        // SAFETY: the address of an object and the handles of two templates.
        assert_eq!(unsafe { ferro_avalonia_list_change(object, 2, 0, 0, 0, numbers.as_ptr(), 2) }, ferroui_capi::FERRO_OK);
        let data = |serial| Some(Rc::new(ManagedObject::new(Form { number: 2 << 16 | 1, serial })) as BoxedValue);

        presenter.set_content(data(1));
        assert_eq!(asked(), [(8, MATCHES | BUILDS, false), (16, MATCHES | BUILDS, false)]);
        let first = presenter.child();
        assert!(first.is_some() && presenter.is_set(kept_property().as_property()));

        // The same template shows other data with the same control, and the object of that stays.
        presenter.set_content(data(2));
        assert_eq!(asked(), [(8, MATCHES | BUILDS, false), (16, MATCHES | BUILDS, true)]);
        assert!(presenter.child() == first && presenter.is_set(kept_property().as_property()));

        // Without a template that matches there is the text of the object.
        // SAFETY: as above.
        assert_eq!(unsafe { ferro_avalonia_list_change(object, 1, 1, 1, 0, std::ptr::null(), 0) }, ferroui_capi::FERRO_OK);
        presenter.set_content(data(3));
        assert_eq!(asked(), [(8, MATCHES | BUILDS, false)]);
        let block = presenter.child().and_then(|child| child.cast::<ferroui_controls::TextBlock>());
        assert_eq!(block.and_then(|block| block.text()).as_deref(), Some("data"));
        let texts = [data(2), data(3)].map(|data| ValueTypes::text_of(&*data.unwrap()).map(std::borrow::Cow::into_owned));
        assert_eq!(texts, [None, Some("data".to_string())], "only a text is one");
        assert!(!presenter.is_set(kept_property().as_property()));

        for number in numbers {
            assert_eq!(ferroui_capi_base::ferro_opaque_release(number), ferroui_capi::FERRO_OK);
        }
        CONTROLS.with(RefCell::take);
        root.release();
        CALLS.with(|calls| calls.set(before));
    }

    /// The two contents of an event have their forms until the next one.
    pub(crate) fn texts_come_as_forms() {
        let text = |form: &ValueForm| {
            assert_eq!(form.what, 3);
            // SAFETY: the text lives until the next call.
            String::from_utf8(unsafe { std::slice::from_raw_parts(form.text, form.length as usize) }.to_vec()).unwrap()
        };
        let shown: BoxedValue = Rc::new("shown".to_string());
        // SAFETY: the forms live until the next call.
        let forms = unsafe { &*contents_of([None, Some(&shown)]).cast::<[ValueForm; 2]>() };
        assert_eq!((forms[0].what, text(&forms[1]).as_str()), (0, "shown"));
        // A variant of the theme comes by its number.
        for (variant, number) in [(None, 0), (Some(ThemeVariant::light()), 2), (Some(ThemeVariant::dark()), 3)] {
            let mut form = ValueForm::none();
            let is_written = write_of(ThemeVariant::actual_theme_variant_property().as_property(), Rc::new(variant), &mut form).is_some_and(|(is_written, kept)| is_written && kept.is_none());
            assert_eq!((is_written, form.what, form.kind, form.value), (true, 12, 8, number));
        }
    }
}
