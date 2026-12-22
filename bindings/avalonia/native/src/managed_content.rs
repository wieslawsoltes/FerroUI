//! Content that is an object of .NET, and the data templates that show it. FerroUI finds the template, sets the data context and keeps the
//! child, as for content of its own (`ferroui_controls::language_binding::content`). .NET is called once for each child: whether the template
//! matches the data, and what it builds for it.

use crate::managed::{managed_of, status_of, template_numbered, ManagedTemplate};
use crate::managed_calls::HOOK_PRESENTERS;
use crate::managed_object::{Form, ManagedObject, ObjectData};
use crate::managed_resources::{application_of, write, ValueForm};
use crate::managed_trees::{ferro_avalonia_owner_of, is_of_net};
use crate::records::record_of;
use crate::slots::{give, kind_of, ManagedProperties, ENUMERATION, FLAGS};
use crate::store::{call, net_beside};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::{BoxedValue, FerroLocator, FerroObject, FerroProperty, Ref, StyledElement, StyledProperty, StyledPropertyOptions, Upcast};
use ferroui_capi::{
    ferro_get_value, object_of, property_of, FerroHandle, FerroStatus, FerroValue, FerroValueData, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_TYPE_MISMATCH, FERRO_VALUE_TEXT,
};
use ferroui_controls::documents::Inline;
use ferroui_controls::language_binding::content::{give_made, give_search, set_hooks, take_search, ContentHooks, DataOf, Search};
use ferroui_controls::presenters::{as_content_presenter_host, ContentPresenter};
use ferroui_controls::templates::{IDataTemplate, IRecyclingDataTemplate, ITemplateWithParam};
use ferroui_controls::{Application, Control, IGlobalDataTemplates, TabControl};
use std::any::TypeId;
use std::cell::{Cell, OnceCell, RefCell};
use std::ffi::c_void;
use std::rc::Rc;

/// The template is asked whether it matches the data.
const MATCHES: i32 = 1;
/// It builds.
const BUILDS: i32 = 2;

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
    /// 1 to ask whether the template matches, 2 to build, 3 for both.
    pub steps: i32,
}

/// What .NET does for content.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ContentCalls {
    /// Asks a template, by its weak handle: 0 when it does not match the data, 1 when it does or has built, 3 for one that takes the
    /// control it built before.
    pub show: unsafe extern "C" fn(ObjectData, *mut ShownForm) -> i32,
    /// Writes the text of an object as UTF-8 where there is room for it, and returns how many bytes it has.
    pub text: unsafe extern "C" fn(*const Form, *mut u8, i32) -> i32,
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
}

/// The property a presenter has the .NET object of its child in, which lives as long as that is shown.
fn kept_property() -> &'static StyledProperty<ManagedObject> {
    KEPT.with(|known| *known.get_or_init(|| FerroProperty::register_with::<ManagedProperties, ManagedObject>("KeptChild", StyledPropertyOptions::new(ManagedObject::default()))))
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
    set_hooks(&ContentHooks { data_context, child, register });
}

/// The text of an object of .NET, where FerroUI shows one without a template.
impl std::fmt::Display for ManagedObject {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Some(calls) = CALLS.with(Cell::get) else { return Ok(()) };
        let mut text = vec![0; 128];
        loop {
            // SAFETY: .NET gave the function; the form and the room live through the call.
            let length = unsafe { (calls.text)(&self.form(), text.as_mut_ptr(), text.len() as i32) } as usize;
            if length <= text.len() {
                return f.write_str(&String::from_utf8_lossy(&text[..length]));
            }
            text.resize(length, 0);
        }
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

/// Asks a template of .NET. `None`: it does not match.
fn ask(template: &ManagedTemplate, data: Option<&BoxedValue>, steps: i32, search: Option<&Search>) -> Option<Built> {
    let calls = CALLS.with(Cell::get)?;
    let mut form = ShownForm {
        data: ValueForm::none(),
        keeper: search.map_or(std::ptr::null_mut(), |search| keeper_of((*search.presenter).upcast())),
        before: std::ptr::null(),
        built: std::ptr::null(),
        kept: Form::default(),
        object: Form::default(),
        steps,
    };
    // An item FerroUI has a number for only is shown by the template of its items control.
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

fn data_of_template(template: &Rc<dyn IDataTemplate>) -> Option<*mut c_void> {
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

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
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
    let Some(property) = net_beside(StyledElement::data_context_property().as_property()).and_then(FerroProperty::as_styled::<ManagedObject>) else { return };
    let object: &FerroObject = presenter.upcast();
    let value = match data {
        DataOf::Nothing => None,
        DataOf::Given => presenter
            .host()
            .and_then(|host| host.cast::<TabControl>())
            .and_then(|tabs| tabs.container_from_index(tabs.selected_index()))
            .map(|tab| tab.get_value(property)),
        DataOf::Content(None) => (is_of_net(object) || made.is_some()).then(ManagedObject::default),
        DataOf::Content(Some(content)) => content
            .downcast_ref::<ManagedObject>()
            .cloned()
            .or_else(|| {
                // The object of .NET FerroUI has as a text or an element of its own.
                let content = net_beside(ContentPresenter::content_property().as_property()).filter(|_| is_of_net(object))?;
                Some(object.get_value(content.as_styled::<ManagedObject>()?))
            })
            .or_else(|| made.and_then(|made| made.downcast_ref::<Made>()?.data.clone())),
    };
    match value {
        Some(value) => presenter.set_value(property, value),
        None if presenter.is_set(property.as_property()) => presenter.clear_value(property),
        None => {}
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

/// Sets the data templates of a control or of the application, by their handles. UI thread only.
///
/// # Safety
/// `owner` is the address of one of them, and `templates` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_data_templates(owner: *const FerroObject, templates: *const i64, count: i32) -> FerroStatus {
    // SAFETY: the caller's.
    let (owner, numbers) = unsafe { (&*owner, if count == 0 { &[] } else { std::slice::from_raw_parts(templates, count as usize) }) };
    let Some(templates) = numbers.iter().map(|number| Some(template_numbered(*number)? as Rc<dyn IDataTemplate>)).collect::<Option<Vec<_>>>() else {
        return FERRO_INVALID_ARGUMENT;
    };
    let list = if let Some(control) = owner.downcast_ref::<Control>() {
        control.data_templates()
    } else if let Some(application) = application_of(owner) {
        if Application::current().is_none() {
            // The application of .NET runs without one of FerroUI, whose services would say where its templates are.
            FerroLocator::current_mutable().bind::<dyn IGlobalDataTemplates>().to_constant(application.as_global_data_templates());
        }
        application.data_templates()
    } else {
        return FERRO_TYPE_MISMATCH;
    };
    call(|| {
        list.clear();
        list.add_range(templates);
    })
}

/// Reads the value FerroUI gave an element it made itself, as [`read_own`]: whether there is one. The kind of the form is 7 for a data template
/// of .NET, with its weak handle. UI thread only.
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
pub(crate) fn read_own(element: FerroHandle, id: i64, form: &mut ValueForm) -> bool {
    /// The kinds of the numbers of 64 and of 32 bits (`slots.rs`).
    const LONG: i32 = 12;
    const INT: i32 = 4;
    // Its class may be one without the property.
    let Some((object, property)) = object_of(element).and_then(|object| property_of(&object, id).map(|property| (object, property))) else { return false };
    let (value, kind) = (object.get_value_untyped(property), kind_of(property));
    if let Some(template) = (*value).as_any().downcast_ref::<Option<Rc<dyn IDataTemplate>>>() {
        if let Some(data) = template.as_ref().and_then(data_of_template) {
            (form.what, form.value) = (7, data as u64);
        }
        return form.what != 0;
    }
    // SAFETY: four numbers have room for a value of every kind.
    if (kind == ENUMERATION || kind >= FLAGS) && unsafe { give(property, kind, (*value).as_any(), std::ptr::addr_of_mut!(form.value).cast()) } {
        (form.what, form.kind) = (1, if kind == ENUMERATION { LONG } else { INT });
        return true;
    }
    let value = ValueTypes::normalize(value);
    if write(&value, form) {
        let before = LAST.with(|last| last.replace(value));
        drop(before);
        return true;
    }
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

/// Reads the text of the inlines `inlines`, one after the other, whether they are in a text block or not: none without any. It lives until the
/// next call. UI thread only.
///
/// # Safety
/// There are `count` handles, and `form` is writable.
#[no_mangle]
pub unsafe extern "C" fn ferro_avalonia_inlines_text(inlines: *const FerroHandle, count: i32, form: *mut ValueForm) -> FerroStatus {
    let mut text = (count > 0).then(String::new);
    let status = call(|| {
        if let (Some(text), Ok(count)) = (&mut text, usize::try_from(count)) {
            // SAFETY: the caller's.
            let inlines = unsafe { std::slice::from_raw_parts(inlines, count) };
            inlines.iter().filter_map(|inline| object_of(*inline)?.cast::<Inline>()).for_each(|inline| inline.append_text(text));
        }
    });
    // SAFETY: the caller's.
    let form = unsafe { &mut *form };
    *form = ValueForm::none();
    LAST.with(|last| {
        last.replace(text.map(|text| -> BoxedValue { Rc::new(text) }));
        write(&last.borrow(), form)
    });
    status
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::managed::tests::{class, make};
    use crate::managed::ferro_avalonia_template;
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

    unsafe extern "C" fn text(_: *const Form, room: *mut u8, _: i32) -> i32 {
        // SAFETY: there is room for more than this.
        unsafe { std::ptr::copy_nonoverlapping(b"data".as_ptr(), room, 4) };
        4
    }

    fn asked() -> Vec<(usize, i32, bool)> {
        ASKED.with(RefCell::take)
    }

    /// Called by the test of what needs the UI thread.
    pub(crate) fn a_child_takes_one_call() {
        crate::managed_trees::tests::start();
        let before = CALLS.with(Cell::get);
        // SAFETY: the functions live as long as the process.
        unsafe { ferro_avalonia_content_calls(&ContentCalls { show, text }) };
        let numbers = [8usize, 16].map(|data| ferro_avalonia_template(data as *mut c_void) as i64);
        let (root, presenter) = (make(class("Border", HOOK_ROOT)), ContentPresenter::new());
        // Only one in a tree keeps its child when it gets other content.
        root.object.downcast_ref::<Border>().unwrap().set_child(Some(presenter.clone().upcast()));
        let object: &FerroObject = (*presenter).upcast();
        // SAFETY: the address of an object and the numbers of two templates.
        assert_eq!(unsafe { ferro_avalonia_data_templates(object, numbers.as_ptr(), 2) }, ferroui_capi::FERRO_OK);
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
        assert_eq!(unsafe { ferro_avalonia_data_templates(object, numbers.as_ptr(), 1) }, ferroui_capi::FERRO_OK);
        presenter.set_content(data(3));
        assert_eq!(asked(), [(8, MATCHES | BUILDS, false)]);
        let block = presenter.child().and_then(|child| child.cast::<ferroui_controls::TextBlock>());
        assert_eq!(block.and_then(|block| block.text()).as_deref(), Some("data"));
        assert!(!presenter.is_set(kept_property().as_property()));

        for number in numbers {
            assert_eq!(ferroui_capi_base::ferro_opaque_release(number as u64), ferroui_capi::FERRO_OK);
        }
        CONTROLS.with(RefCell::take);
        root.release();
        CALLS.with(|calls| calls.set(before));
    }

    /// The text of inlines comes with one call, and the two contents of an event have their forms until the next one.
    pub(crate) fn texts_come_as_forms() {
        let text = |form: &ValueForm| {
            assert_eq!(form.what, 3);
            // SAFETY: the text lives until the next call.
            String::from_utf8(unsafe { std::slice::from_raw_parts(form.text, form.length as usize) }.to_vec()).unwrap()
        };
        let runs = ["one ", "two"].map(|text| ferroui_capi::handle_of(ferroui_controls::documents::Run::with_text(Some(text)).upcast()).unwrap());
        let mut form = ValueForm::none();
        // SAFETY: the handles are there, and the form is writable.
        assert_eq!(unsafe { ferro_avalonia_inlines_text(runs.as_ptr(), 2, &mut form) }, ferroui_capi::FERRO_OK);
        assert_eq!(text(&form), "one two");
        // SAFETY: as above.
        assert_eq!(unsafe { ferro_avalonia_inlines_text(runs.as_ptr(), 0, &mut form) }, ferroui_capi::FERRO_OK);
        assert_eq!(form.what, 0);
        runs.map(|run| ferroui_capi::ferro_release(run));

        let shown: BoxedValue = Rc::new("shown".to_string());
        // SAFETY: the forms live until the next call.
        let forms = unsafe { &*contents_of([None, Some(&shown)]).cast::<[ValueForm; 2]>() };
        assert_eq!((forms[0].what, text(&forms[1]).as_str()), (0, "shown"));
    }
}
