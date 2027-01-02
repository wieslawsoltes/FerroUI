//! The libraries that programs use forms with.

use crate::live::{
    hide, load, loaded_forms, perform, picture_of, show, unload, Change, ClipboardRequest, CloseReason, Collection,
    CollectionKind, DataObject, FontObject, FontStyle, FormItem, PictureObject, ReturnValue, Task,
};
use crate::schema::{ItemClass, Kind, PropertyInfo, Schema};
use ferroui_visualbasic_runtime::{
    Call, CallKind, ClassBuilder, Fault, HostObject, Library, Machine, Object, Outcome, Request, Value,
};
use std::rc::Rc;

/// The library `MSForms` with the controls of Office, and the functions that load and unload forms.
pub fn forms_library() -> Rc<Library> {
    let schema = Schema::office();
    let mut library = Library::new(schema.name, schema.title);
    for class in &schema.classes {
        add_class(&mut library, class);
    }
    add_collections(&mut library);
    add_returns(&mut library);
    add_data(&mut library);
    add_functions(&mut library);
    for (name, members) in &schema.enumerations {
        let members: Vec<(&str, i32)> = members.iter().map(|(name, number)| (name.as_str(), *number)).collect();
        library.enumeration(name, &members);
    }
    Rc::new(library)
}

/// The object that a member belongs to.
fn with_item<T>(call: &mut Call<'_>, work: impl FnOnce(&mut Call<'_>, &FormItem) -> Outcome<T>) -> Outcome<T> {
    let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
    let item = this.downcast::<FormItem>().ok_or_else(|| Fault::error(438))?;
    work(call, item)
}

fn add_class(library: &mut Library, class: &'static ItemClass) {
    library.class::<FormItem>(class.name, |builder| {
        for property in &class.properties {
            add_property(builder, property);
            if class.default == Some(property.name) {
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
            builder.member(CallKind::Method, *signature, move |call| with_item(call, |call, item| method(call, item, name)));
        }
        for event in &class.events {
            builder.event(event);
        }
        if class.name == "Control" {
            builder.is_open();
        }
    });
}

fn add_property(builder: &mut ClassBuilder<'_, FormItem>, property: &'static PropertyInfo) {
    let name = property.name;
    builder.member(CallKind::Get, property.signature, move |call| {
        with_item(call, |call, item| match name {
            "List" => item.list(&call.plain(0)?, &call.plain(1)?, false),
            "Column" => {
                let (column, row) = (call.plain(0)?, call.plain(1)?);
                item.list(&row, &column, true)
            }
            "Selected" => Ok(Value::Boolean(item.is_row_selected(&call.plain(0)?)?)),
            _ => Ok(item.get(name)),
        })
    });
}

fn add_setter(builder: &mut ClassBuilder<'_, FormItem>, property: &'static PropertyInfo) {
    let name = property.name;
    // The new value is the last argument.
    let last = match name {
        "List" | "Column" => 2,
        "Selected" => 1,
        _ => 0,
    };
    let change = move |call: &mut Call<'_>, item: &FormItem| -> Outcome<()> {
        let value = match call.argument(last) {
            // A picture and a font are objects, and the others the values that they stand for.
            value @ Value::Object(Some(object)) if object.downcast::<FontObject>().is_some() || picture_of(value).is_some() => {
                value.clone()
            }
            Value::Object(None) => Value::NOTHING,
            _ => call.plain(last)?,
        };
        let events = match name {
            "List" => return item.set_list(&call.plain(0)?, &call.plain(1)?, false, value),
            "Column" => {
                let (column, row) = (call.plain(0)?, call.plain(1)?);
                return item.set_list(&row, &column, true, value);
            }
            "Selected" => item.set_selected(&call.plain(0)?, value.to_bool()?)?,
            _ => item.set(name, value)?,
        };
        perform(call.machine, events)
    };
    let set = move |call: &mut Call<'_>| with_item(call, change).map(|()| Value::Empty);
    // `Selected(Index As Variant, Value As Variant)`: a picture and a font come as they are, and of
    // other objects the value.
    let kind = if matches!(property.kind, Kind::Picture | Kind::Font) { "Any" } else { "Variant" };
    let inner = property.signature.split_once('(').and_then(|(_, own)| own.rsplit_once(')')).map_or("", |own| own.0);
    let comma = if inner.is_empty() { "" } else { ", " };
    builder.member(CallKind::Let, format!("{name}({inner}{comma}Value As {kind})"), set);
}

/// Runs a method of a control.
fn method(call: &mut Call<'_>, item: &FormItem, name: &str) -> Outcome {
    let task = |task: Task| {
        item.tell(Change::Task(task));
        Ok(Value::Empty)
    };
    match name {
        "Move" => {
            let mut sides = Vec::new();
            for (at, side) in ["Left", "Top", "Width", "Height"].into_iter().enumerate() {
                if call.has(at) {
                    sides.push((side, call.number(at)?));
                }
            }
            let events = item.place_at(&sides);
            perform(call.machine, events)?;
        }
        "ZOrder" => {
            let is_back = call.long_or(0, 0)? == 1;
            if let Some(parent) = item.parent() {
                parent.insert(if is_back { 0 } else { usize::MAX }, item);
            }
        }
        "SetFocus" => {
            if !item.can_take_focus() {
                let text = "Can't move focus to the control because it is invisible, not enabled, or of a type that does not \
                            accept the focus.";
                return Err(Fault::described(2110, text));
            }
            return item.take_focus(call.machine);
        }
        "AddItem" => {
            let value = if call.has(0) { call.plain(0)? } else { Value::text("") };
            let at = if call.has(1) { Some(call.long(1)?) } else { None };
            item.add_row(value, at)?;
        }
        "RemoveItem" => item.remove_row(&call.plain(0)?)?,
        "Clear" => item.clear_rows()?,
        "DropDown" => return task(Task::DropDown),
        "Copy" => return task(Task::Copy),
        "Cut" => return task(Task::Cut),
        "Paste" => return task(Task::Paste),
        "UndoAction" => return task(Task::Undo),
        "RedoAction" => return task(Task::Redo),
        "Repaint" => return task(Task::Repaint),
        "PrintForm" => return task(Task::Print),
        "Scroll" => return task(Task::Scroll(call.long_or(0, 0)?, call.long_or(1, 0)?)),
        "SetDefaultTabOrder" => item.set_usual_order(),
        "Show" => {
            let is_modal = call.flag_or(0, item.flag("ShowModal"))?;
            let form = call.this.clone().ok_or_else(|| Fault::error(91))?;
            return show(call.machine, &form, is_modal);
        }
        "Hide" => {
            let form = call.this.clone().ok_or_else(|| Fault::error(91))?;
            hide(call.machine, &form);
        }
        "WhatsThisMode" => {}
        _ => return Err(Fault::error(445)),
    }
    Ok(Value::Empty)
}

fn add_collections(library: &mut Library) {
    for (name, item, kind) in [
        ("Controls", "Control", CollectionKind::Controls),
        ("Pages", "Page", CollectionKind::Pages),
        ("Tabs", "Tab", CollectionKind::Tabs),
    ] {
        library.class::<Collection>(name, |class| {
            let signature = format!("Item(Index As Variant) As {item}");
            class.member(CallKind::Get, signature, |call| {
                let which = call.plain(0)?;
                with_collection(call, |_, own| Ok(own.item(&which)?.object().into()))
            });
            class.is_default();
            class.get("Count As Long", |_, own| Ok(Value::Long(own.items().len() as i32)));
            let add = match kind {
                CollectionKind::Controls => "Add(bstrProgID As String, [Name As String], [Visible As Boolean]) As Control",
                CollectionKind::Pages => "Add([bstrName As String], [bstrCaption As String], [lIndex As Long]) As Page",
                CollectionKind::Tabs => "Add([bstrName As String], [bstrCaption As String], [lIndex As Long]) As Tab",
            };
            class.member(CallKind::Method, add, |call| with_collection(call, add_item));
            class.method("Remove(varg As Variant)", |call, own| {
                let which = call.plain(0)?;
                let item = own.remove(&which)?;
                own.owner.raise(call.machine, "RemoveControl", vec![item.object().into()]).map(|_| ())
            });
            class.method("Clear()", |_, own| {
                own.clear();
                Ok(())
            });
            if kind == CollectionKind::Controls {
                class.method("Move(X As Single, Y As Single)", |call, own| {
                    let (x, y) = (call.number(0)?, call.number(1)?);
                    for item in &*own.owner.children() {
                        item.place_at(&[("Left", item.number("Left") + x), ("Top", item.number("Top") + y)]);
                    }
                    Ok(())
                });
            }
            class.items(|_, own| {
                let mut values = own.items().into_iter();
                Ok(Box::new(move |_| Ok(values.next().map(|own| own.object().into()))))
            });
        });
    }
}

fn with_collection(call: &mut Call<'_>, work: impl FnOnce(&mut Call<'_>, &Collection) -> Outcome) -> Outcome {
    let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
    work(call, this.downcast::<Collection>().ok_or_else(|| Fault::error(438))?)
}

fn add_item(call: &mut Call<'_>, own: &Collection) -> Outcome {
    let (one, two) = (call.optional_text(0)?.map(|own| own.to_str()), call.optional_text(1)?.map(|own| own.to_str()));
    if own.kind == CollectionKind::Controls {
        let is_visible = call.flag_or(2, true)?;
        let item = own.add(one.as_deref(), two.as_deref(), is_visible)?;
        let value = Value::from(item.object());
        let raised = own.owner.raise(call.machine, "AddControl", vec![value.clone()]);
        // The result is the control, whatever the procedure for the event gives.
        return crate::live::instead(raised, value);
    }
    let item = own.add(None, one.as_deref(), true)?;
    if let Some(caption) = two {
        item.set("Caption", Value::text(caption))?;
    }
    if call.has(2) {
        let at = usize::try_from(call.long(2)?).map_err(|_| Fault::argument())?;
        own.owner.insert(at, &item);
    }
    Ok(item.object().into())
}

fn add_returns(library: &mut Library) {
    for (name, signature, setter) in [
        ("ReturnBoolean", "Value As Boolean", "Value(Value As Boolean)"),
        ("ReturnEffect", "Value As fmDropEffect", "Value(Value As fmDropEffect)"),
        ("ReturnInteger", "Value As Integer", "Value(Value As Integer)"),
        ("ReturnSingle", "Value As Single", "Value(Value As Single)"),
        ("ReturnString", "Value As String", "Value(Value As String)"),
    ] {
        library.class::<ReturnValue>(name, |class| {
            class.get(signature, |_, own| Ok(own.get())).is_default();
            class.set(setter, |call, own| own.set(&call.plain(0)?));
        });
    }
}

fn add_data(library: &mut Library) {
    fn format(call: &mut Call<'_>, at: usize) -> Outcome {
        if call.has(at) {
            call.plain(at)
        } else {
            Ok(Value::Long(1))
        }
    }
    fn ask(request: ClipboardRequest) -> Outcome<()> {
        Err(Fault::ask(Request::Host(Rc::new(request))))
    }
    library.class::<DataObject>("DataObject", |class| {
        class
            .create(|_| Ok(Object::new(DataObject::default())))
            .method("Clear()", |_, own| {
                own.clear();
                Ok(())
            })
            .function("GetFormat(Format As Variant) As Boolean", |call, own| {
                let format = call.plain(0)?;
                Ok(Value::Boolean(own.text_of(&format).is_some()))
            })
            .method("GetFromClipboard()", |_, own| ask(ClipboardRequest::Read(own.clone())))
            .function("GetText([Format As Variant]) As String", |call, own| {
                let format = format(call, 0)?;
                let missing = || Fault::described(-2_147_221_404, "DataObject:GetText Invalid FORMATETC structure");
                own.text_of(&format).map(Value::text).ok_or_else(missing)
            })
            .method("PutInClipboard()", |_, own| ask(ClipboardRequest::Write(own.clone())))
            .method("SetText(Text As String, [Format As Variant])", |call, own| {
                let text = call.string(0)?;
                own.put(format(call, 1)?, text);
                Ok(())
            })
            .function("StartDrag([OKEffect As fmDropEffect]) As fmDropEffect", |_, _| Err(Fault::error(445)));
    });
}

/// `UserForms`
struct Forms;

impl HostObject for Forms {
    fn class(&self) -> (&'static str, &'static str) {
        ("MSForms", "UserForms")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        other.class() == self.class()
    }
}

fn add_functions(library: &mut Library) {
    fn form(call: &Call<'_>) -> Outcome<Object> {
        let form = call.object(0)?;
        let is_form = form.downcast::<FormItem>().is_some_and(|own| own.class().is_form());
        if is_form {
            Ok(form)
        } else {
            Err(Fault::error(361))
        }
    }
    library.module("Global", |module| {
        module
            .function("Load(Object As Object)", |call| {
                let form = form(call)?;
                load(call.machine, &form);
                Ok(Value::Empty)
            })
            .function("Unload(Object As Object)", |call| {
                let form = form(call)?;
                unload(call.machine, &form, CloseReason::Program)
            })
            .get("UserForms As UserForms", |_| Ok(Object::new(Forms).into()));
    });
    library.class::<Forms>("UserForms", |class| {
        class
            .get("Item(Index As Long) As Object", |call, _| {
                let at = usize::try_from(call.long(0)?).map_err(|_| Fault::error(9))?;
                loaded_forms(call.machine).get(at).cloned().map(Value::from).ok_or_else(|| Fault::error(9))
            })
            .is_default()
            .get("Count As Long", |call, _| Ok(Value::Long(loaded_forms(call.machine).len() as i32)))
            .function("Add(Name As String) As Object", |call, _| {
                let name = call.string(0)?;
                let form = call.machine.create(&name)?;
                if form.downcast::<FormItem>().is_none() {
                    return Err(Fault::error(424));
                }
                load(call.machine, &form);
                Ok(form.into())
            })
            .items(|machine, _| {
                let forms: Vec<Value> = loaded_forms(machine).iter().cloned().map(Value::from).collect();
                let mut forms = forms.into_iter();
                Ok(Box::new(move |_: &mut Machine| Ok(forms.next())))
            });
    });
}

/// The library `stdole` with fonts and pictures, and the functions for their files.
pub fn standard_objects() -> Rc<Library> {
    let mut library = Library::new("stdole", "OLE Automation");
    library.class::<FontObject>("StdFont", |class| {
        fn text(text: &str) -> Outcome {
            Ok(Value::text(text))
        }
        class
            .create(|_| Ok(FontObject::object(FontStyle { name: "MS Sans Serif".into(), size: 8.0, ..FontStyle::default() })))
            .get("Name As String", |_, own| text(&own.style().name))
            .is_default()
            .set("Name(Value As String)", |call, own| {
                let name = call.string(0)?;
                own.change(|own| own.name = name);
                Ok(())
            })
            .get("Size As Currency", |_, own| Ok(Value::Currency((own.style().size * 10_000.0).round() as i64)))
            .set("Size(Value As Currency)", |call, own| {
                let size = call.number(0)?;
                if !(0.0..=32_767.0).contains(&size) {
                    return Err(Fault::error(380));
                }
                own.change(|own| own.size = size);
                Ok(())
            })
            .get("Bold As Boolean", |_, own| Ok(Value::Boolean(own.style().is_bold())))
            .set("Bold(Value As Boolean)", |call, own| {
                let weight = if call.flag(0)? { 700 } else { 400 };
                own.change(|own| own.weight = weight);
                Ok(())
            })
            .get("Italic As Boolean", |_, own| Ok(Value::Boolean(own.style().is_italic)))
            .set("Italic(Value As Boolean)", |call, own| {
                let is = call.flag(0)?;
                own.change(|own| own.is_italic = is);
                Ok(())
            })
            .get("Underline As Boolean", |_, own| Ok(Value::Boolean(own.style().is_underlined)))
            .set("Underline(Value As Boolean)", |call, own| {
                let is = call.flag(0)?;
                own.change(|own| own.is_underlined = is);
                Ok(())
            })
            .get("Strikethrough As Boolean", |_, own| Ok(Value::Boolean(own.style().is_struck)))
            .set("Strikethrough(Value As Boolean)", |call, own| {
                let is = call.flag(0)?;
                own.change(|own| own.is_struck = is);
                Ok(())
            })
            .get("Weight As Integer", |_, own| Ok(Value::Integer(own.style().weight as i16)))
            .set("Weight(Value As Integer)", |call, own| {
                let weight = call.long(0)?;
                own.change(|own| own.weight = weight);
                Ok(())
            })
            .get("Charset As Integer", |_, own| Ok(Value::Integer(own.style().character_set as i16)))
            .set("Charset(Value As Integer)", |call, own| {
                let set = call.long(0)?;
                own.change(|own| own.character_set = set);
                Ok(())
            });
    });
    library.class::<PictureObject>("StdPicture", |class| {
        class
            .get("Handle As Long", |_, own| Ok(Value::Long(i32::from(!own.0.is_empty()))))
            .is_default()
            .get("Height As Long", |_, own| Ok(Value::Long(own.size().1)))
            .get("Width As Long", |_, own| Ok(Value::Long(own.size().0)))
            .get("Type As Integer", |_, own| Ok(Value::Integer(own.kind() as i16)));
    });
    library.module("StdFunctions", |module| {
        module
            .function(
                "LoadPicture([filename As Variant], [widthDesired As Long], [heightDesired As Long], [flags As Long]) As StdPicture",
                |call| {
                    let path = call.optional_text(0)?.map(|own| own.to_str()).unwrap_or_default();
                    if path.is_empty() {
                        return Ok(Object::new(PictureObject(Rc::from([]))).into());
                    }
                    let files = call.machine.environment().files().ok_or_else(|| Fault::error(70))?;
                    let picture = PictureObject(files.read(&path)?.into());
                    if picture.size() == (0, 0) { Err(Fault::error(481)) } else { Ok(Object::new(picture).into()) }
                },
            )
            .function("SavePicture(Picture As StdPicture, filename As String)", |call| {
                let picture = picture_of(call.argument(0)).filter(|own| !own.is_empty()).ok_or_else(|| Fault::error(380))?;
                let path = call.string(1)?;
                let files = call.machine.environment().files().ok_or_else(|| Fault::error(70))?;
                files.write(&path, &picture).map(|()| Value::Empty)
            });
    });
    Rc::new(library)
}
