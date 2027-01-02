//! The library `VB` with the controls of Visual Basic 6, and the objects of the program.

use crate::library::{method, with_item};
use crate::live::{
    files, loaded_forms, perform, unload, unload_element, Change, ClipboardRequest, CloseReason, Collection, CollectionKind,
    ControlArray, DataObject, FormItem, FormRequest, MenuRequest, MissingElement, Task,
};
use crate::schema::{ItemClass, Kind, PropertyInfo, Schema};
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Request, Value};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// What a program of Visual Basic 6 knows of itself and of the screen: `App` and `Screen`.
#[derive(Debug)]
pub struct ApplicationInfo {
    /// `EXEName`: the name of the program, or of its project while it is not built.
    pub name: String,
    pub title: RefCell<String>,
    /// The folder of the program.
    pub path: String,
    /// `Major`, `Minor` and `Revision`
    pub version: [i16; 3],
    pub company: String,
    pub product: String,
    pub description: String,
    pub copyright: String,
    pub comments: String,
    pub help_file: RefCell<String>,
    /// The width and the height of the screen in points.
    pub screen: Cell<[f64; 2]>,
    /// The pointer for the whole program.
    pub pointer: Cell<i32>,
}

impl Default for ApplicationInfo {
    fn default() -> Self {
        Self {
            name: "Project1".into(),
            title: RefCell::new("Project1".into()),
            path: String::new(),
            version: [1, 0, 0],
            company: String::new(),
            product: String::new(),
            description: String::new(),
            copyright: String::new(),
            comments: String::new(),
            help_file: RefCell::default(),
            screen: Cell::new([1440.0, 810.0]),
            pointer: Cell::new(0),
        }
    }
}

/// An object of which there is one.
struct Single {
    class: &'static str,
    info: Rc<ApplicationInfo>,
}

impl HostObject for Single {
    fn class(&self) -> (&'static str, &'static str) {
        ("VB", self.class)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        other.class() == self.class()
    }
}

/// The library `VB`, for a program that knows this of itself.
pub fn classic_library(info: &Rc<ApplicationInfo>) -> Rc<Library> {
    let schema = Schema::classic();
    let mut library = Library::new(schema.name, schema.title);
    for class in &schema.classes {
        add_class(&mut library, class);
        if !class.is_form() && class.name != "Control" {
            add_array(&mut library, class);
        }
    }
    add_controls(&mut library);
    add_objects(&mut library, info);
    for (name, members) in &schema.enumerations {
        let members: Vec<(&str, i32)> = members.iter().map(|(name, number)| (name.as_str(), *number)).collect();
        library.enumeration(name, &members);
    }
    Rc::new(library)
}

/// Runs a member. A program that uses a form, or something on it, loads it with that.
fn when_loaded(
    call: &mut Call<'_>,
    kind: CallKind,
    name: &'static str,
    run: impl FnOnce(&mut Call<'_>, &FormItem) -> Outcome,
) -> Outcome {
    let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
    if let Some(missing) = this.downcast::<MissingElement>() {
        return Err(missing.fault());
    }
    let item = this.downcast::<FormItem>().ok_or_else(|| Fault::error(438))?;
    if name != "Name" && !item.form().is_loaded() {
        let object = this.clone();
        let arguments: Vec<Value> = (0..call.count()).map(|at| call.argument(at).clone()).collect();
        let name = name.to_lowercase();
        let loaded = item.when_loaded(call.machine, move |machine| machine.invoke(&object, &name, kind, &arguments));
        if let Some(outcome) = loaded {
            return outcome;
        }
    }
    run(call, item)
}

fn add_class(library: &mut Library, class: &'static ItemClass) {
    library.class::<FormItem>(class.name, |builder| {
        for property in &class.properties {
            let name = property.name;
            builder.member(CallKind::Get, property.signature, move |call| {
                when_loaded(call, CallKind::Get, name, |call, item| get(call, item, name))
            });
            if class.default == Some(name) {
                builder.is_default();
            }
            if property.is_hidden {
                builder.is_hidden();
            }
            if !property.is_read_only {
                add_setter(builder, property);
            }
        }
        for signature in &class.methods {
            let name = signature.split('(').next().unwrap_or(signature);
            builder.member(CallKind::Method, *signature, move |call| {
                if name == "Show" {
                    // It loads the form itself.
                    return with_item(call, |call, item| run_method(call, item, name));
                }
                when_loaded(call, CallKind::Method, name, |call, item| run_method(call, item, name))
            });
        }
        if class.property("DrawWidth").is_some() {
            builder.member(CallKind::Method, "Print(Text As String)", |call| {
                when_loaded(call, CallKind::Method, "Print", |call, item| run_method(call, item, "Print"))
            });
        }
        for event in &class.events {
            builder.event(event);
        }
        if class.name == "Control" {
            builder.is_open();
        }
    });
}

fn get(call: &mut Call<'_>, item: &FormItem, name: &str) -> Outcome {
    match name {
        "List" => match item.list(&call.plain(0)?, &Value::Missing, false) {
            // A row that is not there has an empty text.
            Ok(Value::Null) => Ok(Value::text("")),
            Ok(value) => Ok(Value::String(value.to_text()?)),
            Err(_) => Ok(Value::text("")),
        },
        "ItemData" => item.item_data(&call.plain(0)?).map(Value::Long),
        "Selected" => Ok(Value::Boolean(item.is_row_selected(&call.plain(0)?)?)),
        "Index" if item.index().is_none() => Err(Fault::error(343)),
        _ => Ok(item.get(name)),
    }
}

fn add_setter(builder: &mut ClassBuilder<'_, FormItem>, property: &'static PropertyInfo) {
    let name = property.name;
    let has_index = property.has_arguments();
    let set = move |call: &mut Call<'_>, item: &FormItem| -> Outcome {
        if property.is_fixed {
            return Err(Fault::described(382, format!("'{name}' property cannot be set at run time").as_str()));
        }
        let value = match call.argument(usize::from(has_index)) {
            value @ Value::Object(_) if matches!(property.kind, Kind::Picture | Kind::Font) => value.clone(),
            _ => call.plain(usize::from(has_index))?,
        };
        let events = match name {
            "List" => {
                item.set_list(&call.plain(0)?, &Value::Missing, false, value)?;
                return Ok(Value::Empty);
            }
            "ItemData" => {
                item.set_item_data(&call.plain(0)?, value.to_i32()?)?;
                return Ok(Value::Empty);
            }
            "Selected" => item.set_selected(&call.plain(0)?, value.to_bool()?)?,
            _ => item.set(name, value)?,
        };
        if matches!(name, "Path" | "Drive" | "Pattern" | "FileName" | "Archive" | "Hidden" | "Normal" | "ReadOnly" | "System") {
            return files::changed(call.machine, item, name);
        }
        perform(call.machine, events).map(|()| Value::Empty)
    };
    let kind = if matches!(property.kind, Kind::Picture | Kind::Font) { "Any" } else { "Variant" };
    let signature =
        if has_index { format!("{name}(Index As Integer, Value As {kind})") } else { format!("{name}(Value As {kind})") };
    builder.member(CallKind::Let, signature, move |call| when_loaded(call, CallKind::Let, name, set));
}

fn run_method(call: &mut Call<'_>, item: &FormItem, name: &str) -> Outcome {
    if let Some(drawn) = item.draw(call, name) {
        return drawn;
    }
    match name {
        "Move" => {
            for (at, side) in ["Left", "Top", "Width", "Height"].into_iter().enumerate() {
                if call.has(at) {
                    let events = item.set(side, call.plain(at)?)?;
                    perform(call.machine, events)?;
                }
            }
            Ok(Value::Empty)
        }
        "Refresh" => {
            item.tell(Change::Task(Task::Repaint));
            item.repaint(call.machine)
        }
        "SetFocus" if item.class().is_form() => {
            item.tell(Change::Stage(item.stage()));
            Ok(Value::Empty)
        }
        "SetFocus" if !item.can_take_focus() => Err(Fault::error(5)),
        "PopupMenu" => {
            let menu = call.object(0)?;
            let menu = menu.downcast::<FormItem>().filter(|own| own.class().name == "Menu").ok_or_else(Fault::mismatch)?;
            let place = if call.has(2) || call.has(3) {
                let scale = item.scale();
                let at = [call.number_or(2, scale.left)?, call.number_or(3, scale.top)?];
                Some([(at[0] - scale.left) / scale.x, (at[1] - scale.top) / scale.y])
            } else {
                None
            };
            let usual = if call.has(4) { call.object(4)?.downcast::<FormItem>().cloned() } else { None };
            let request = MenuRequest { form: item.form(), menu: menu.clone(), usual, at: place };
            Err(Fault::ask(Request::Host(Rc::new(FormRequest::Menu(request)))))
        }
        "Drag" | "OLEDrag" | "ShowWhatsThis" | "WhatsThisMode" | "Arrange" | "ValidateControls" => Ok(Value::Empty),
        _ => method(call, item, name),
    }
}

/// The class of several controls with one name. Their events have the number of the control first.
fn add_array(library: &mut Library, class: &'static ItemClass) {
    let with = |call: &mut Call<'_>, work: fn(&mut Call<'_>, &Object, &ControlArray) -> Outcome| {
        let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
        let array = this.downcast::<ControlArray>().ok_or_else(|| Fault::error(438))?;
        work(call, &this, array)
    };
    library.class::<ControlArray>(&class.array, |builder| {
        builder.member(CallKind::Get, format!("Item(Index As Integer) As {}", class.name), move |call| {
            with(call, |call, this, _| Ok(ControlArray::item(this, call.long(0)?)?.into()))
        });
        builder.is_default();
        builder.member(CallKind::Get, "Count As Integer", move |call| {
            with(call, |_, _, own| Ok(Value::Integer(i16::try_from(own.items().len()).unwrap_or(i16::MAX))))
        });
        builder.member(CallKind::Get, "LBound As Integer", move |call| {
            with(call, |_, _, own| Ok(Value::Integer(own.items().first().and_then(FormItem::index).unwrap_or(0))))
        });
        builder.member(CallKind::Get, "UBound As Integer", move |call| {
            with(call, |_, _, own| Ok(Value::Integer(own.items().last().and_then(FormItem::index).unwrap_or(0))))
        });
        for event in &class.events {
            let (name, arguments) = event.split_once('(').unwrap_or((event, ")"));
            let comma = if arguments.starts_with(')') { "" } else { ", " };
            builder.event(&format!("{name}(Index As Integer{comma}{arguments}"));
        }
        builder.items(|_, own| {
            let mut values = own.items().into_iter();
            Ok(Box::new(move |_| Ok(values.next().map(|own| own.object().into()))))
        });
    });
}

fn add_controls(library: &mut Library) {
    fn own(this: &Option<Object>) -> Outcome<&Collection> {
        this.as_ref().and_then(|this| this.downcast::<Collection>()).ok_or_else(|| Fault::error(91))
    }
    library.class::<Collection>("Controls", |class| {
        class.member(CallKind::Get, "Item(Index As Variant) As Control", |call| {
            let which = call.plain(0)?;
            let this = call.this.clone();
            Ok(own(&this)?.item(&which)?.object().into())
        });
        class.is_default();
        class.get("Count As Long", |_, own| Ok(Value::Long(own.items().len() as i32)));
        class.function("Add(ProgID As String, Name As String, [Container As Object]) As Control", |call, own| {
            let (class, name) = (call.string(0)?, call.string(1)?);
            let within = if call.has(2) { Some(call.object(2)?) } else { None };
            let within = within.as_ref().and_then(|own| own.downcast::<FormItem>());
            let owner = Collection { owner: within.unwrap_or(&own.owner).clone(), kind: CollectionKind::Controls };
            Ok(owner.add(Some(&class), Some(&name), false)?.object().into())
        });
        class.method("Remove(Control As Variant)", |call, own| {
            let which = call.plain(0)?;
            own.remove(&which).map(|_| ())
        });
        class.items(|_, own| {
            let mut values = own.items().into_iter();
            Ok(Box::new(move |_| Ok(values.next().map(|own| own.object().into()))))
        });
    });
}

/// The forms that are loaded.
fn forms(call: &mut Call<'_>) -> Vec<Object> {
    loaded_forms(call.machine).clone()
}

fn add_objects(library: &mut Library, info: &Rc<ApplicationInfo>) {
    library.class::<Single>("App", |class| {
        for (name, read) in [
            ("EXEName As String", (|own| own.name.clone()) as fn(&ApplicationInfo) -> String),
            ("Path As String", |own| own.path.clone()),
            ("CompanyName As String", |own| own.company.clone()),
            ("ProductName As String", |own| own.product.clone()),
            ("FileDescription As String", |own| own.description.clone()),
            ("LegalCopyright As String", |own| own.copyright.clone()),
            ("Comments As String", |own| own.comments.clone()),
        ] {
            let info = info.clone();
            class.member(CallKind::Get, name, move |_| Ok(Value::text(read(&info))));
        }
        for (at, name) in ["Major As Integer", "Minor As Integer", "Revision As Integer"].into_iter().enumerate() {
            let info = info.clone();
            class.member(CallKind::Get, name, move |_| Ok(Value::Integer(info.version[at])));
        }
        class
            .get("Title As String", |_, own| Ok(Value::text(own.info.title.borrow().as_str())))
            .set("Title(Value As String)", |call, own| {
                let title = call.string(0)?;
                own.info.title.replace(title);
                Ok(())
            })
            .get("HelpFile As String", |_, own| Ok(Value::text(own.info.help_file.borrow().as_str())))
            .set("HelpFile(Value As String)", |call, own| {
                let path = call.string(0)?;
                own.info.help_file.replace(path);
                Ok(())
            })
            .get("PrevInstance As Boolean", |_, _| Ok(Value::FALSE))
            .get("TaskVisible As Boolean", |_, _| Ok(Value::TRUE))
            .set("TaskVisible(Value As Boolean)", |_, _| Ok(()))
            .get("hInstance As Long", |_, _| Ok(Value::Long(0x0040_0000)))
            .get("ThreadID As Long", |_, _| Ok(Value::Long(1)))
            .method("LogEvent(LogBuffer As String, [EventType As Variant])", |call, _| {
                let text = call.string(0)?;
                call.machine.environment().print(&text);
                Ok(())
            });
    });
    library.class::<Single>("Screen", |class| {
        class
            .get("Width As Single", |_, own| Ok(Value::Single((own.info.screen.get()[0] * 20.0) as f32)))
            .get("Height As Single", |_, own| Ok(Value::Single((own.info.screen.get()[1] * 20.0) as f32)))
            .get("TwipsPerPixelX As Single", |_, _| Ok(Value::Single(15.0)))
            .get("TwipsPerPixelY As Single", |_, _| Ok(Value::Single(15.0)))
            .get("ActiveForm As Object", |call, _| {
                let shown = |own: &Object| own.downcast::<FormItem>().is_some_and(|own| own.stage() == crate::Stage::Shown);
                let form = forms(call).into_iter().rev().find(shown);
                form.map(Value::from).ok_or_else(|| Fault::error(91))
            })
            .get("ActiveControl As Control", |call, _| {
                let active = |own: &Object| own.downcast::<FormItem>()?.active();
                let control = forms(call).iter().rev().find_map(active);
                control.map(|own| own.object().into()).ok_or_else(|| Fault::error(91))
            })
            .get("MousePointer As Integer", |_, own| Ok(Value::Integer(own.info.pointer.get() as i16)))
            .set("MousePointer(Value As Integer)", |call, own| {
                own.info.pointer.set(call.long(0)?);
                Ok(())
            });
    });
    fn ask(request: ClipboardRequest) -> Outcome {
        Err(Fault::ask(Request::Host(Rc::new(request))))
    }
    library.class::<Single>("Clipboard", |class| {
        class
            .method("Clear()", |_, _| {
                let empty = DataObject::default();
                empty.set_text(Some(""));
                ask(ClipboardRequest::Write(empty)).map(|_| ())
            })
            // The window gives the text as the answer.
            .function("GetText([Format As Variant]) As String", |_, _| ask(ClipboardRequest::Read(DataObject::default())))
            .function("GetFormat(Format As Integer) As Boolean", |call, _| Ok(Value::Boolean(call.long(0)? == 1)))
            .method("SetText(Str As String, [Format As Variant])", |call, _| {
                let text = DataObject::default();
                text.set_text(Some(&call.string(0)?));
                ask(ClipboardRequest::Write(text)).map(|_| ())
            });
    });
    library.class::<Single>("Forms", |class| {
        class
            .get("Item(Index As Integer) As Object", |call, _| {
                let at = usize::try_from(call.long(0)?).map_err(|_| Fault::error(9))?;
                forms(call).get(at).cloned().map(Value::from).ok_or_else(|| Fault::error(9))
            })
            .is_default()
            .get("Count As Integer", |call, _| Ok(Value::Integer(forms(call).len() as i16)))
            .function("Add(FormName As String) As Object", |call, _| {
                let name = call.string(0)?;
                Ok(call.machine.create(&name)?.into())
            })
            .items(|machine, _| {
                let mut values = loaded_forms(machine).clone().into_iter();
                Ok(Box::new(move |_| Ok(values.next().map(Value::from))))
            });
    });
    library.module("Global", |module| {
        for class in ["App", "Screen", "Clipboard", "Forms"] {
            let info = info.clone();
            module.member(CallKind::Get, format!("{class} As {class}"), move |_| {
                Ok(Object::new(Single { class, info: info.clone() }).into())
            });
        }
        module
            .function("Load(Object As Object)", |call| {
                let object = call.object(0)?;
                if let Some(missing) = object.downcast::<MissingElement>() {
                    return missing.load().map(|()| Value::Empty);
                }
                let item = object.downcast::<FormItem>().ok_or_else(|| Fault::error(361))?;
                if !item.class().is_form() {
                    // What is there already.
                    return Err(Fault::error(if item.index().is_some() { 360 } else { 361 }));
                }
                crate::live::load(call.machine, &object)
            })
            .function("Unload(Object As Object)", |call| {
                let object = call.object(0)?;
                if let Some(missing) = object.downcast::<MissingElement>() {
                    return Err(missing.fault());
                }
                let item = object.downcast::<FormItem>().ok_or_else(|| Fault::error(361))?;
                if !item.class().is_form() {
                    return unload_element(item).map(|()| Value::Empty);
                }
                unload(call.machine, &object, CloseReason::Program)
            })
            .function("LoadResString(id As Variant) As String", |_| Err(Fault::error(326)))
            .function("LoadResPicture(id As Variant, restype As Integer) As stdole.StdPicture", |_| Err(Fault::error(326)))
            .function("LoadResData(id As Variant, type As Variant) As Variant", |_| Err(Fault::error(326)));
    });
}
