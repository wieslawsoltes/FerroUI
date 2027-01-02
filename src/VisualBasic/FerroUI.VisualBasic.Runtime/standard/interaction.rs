//! The module `Interaction`.

use super::text;
use crate::convert::shown;
use crate::{Array, Call, CallKind, Fault, Library, Outcome, Request, Text, Type, Value};
use std::rc::Rc;

fn partition(call: &mut Call<'_>) -> Outcome {
    if call.plain(0)?.is_null() {
        return Ok(Value::Null);
    }
    let number = call.plain(0)?.to_i64()?;
    let (start, stop, interval) = (call.plain(1)?.to_i64()?, call.plain(2)?.to_i64()?, call.plain(3)?.to_i64()?);
    if start < 0 || stop <= start || interval < 1 {
        return Err(Fault::argument());
    }
    let width = (stop + 1).to_string().len().max((start - 1).to_string().len());
    let (low, high) = if number < start {
        (String::new(), (start - 1).to_string())
    } else if number > stop {
        ((stop + 1).to_string(), String::new())
    } else {
        let low = start + (number - start) / interval * interval;
        (low.to_string(), (low + interval - 1).min(stop).to_string())
    };
    text(format!("{low:>width$}:{high:>width$}"))
}

fn create(call: &mut Call<'_>) -> Outcome {
    let name = call.string(0)?;
    // `VBScript.RegExp` is an older name.
    let known = match name.to_ascii_lowercase().as_str() {
        "vbscript.regexp" => "VBScript_RegExp_55.RegExp".to_string(),
        _ => name.clone(),
    };
    if let Some((library, class)) = known.split_once('.') {
        // `Excel.Application.16` has a version.
        let class = class.split('.').next().unwrap_or(class);
        let found = call.machine.libraries().iter().find(|own| own.name.eq_ignore_ascii_case(library)).cloned();
        let create = found.and_then(|library| library.class_named(class).and_then(|at| library.classes[at].create));
        if let Some(create) = create {
            return create(call.machine).map(Value::from);
        }
    }
    let environment = call.machine.environment.clone();
    environment.create_object(&name).map(Value::from)
}

pub(super) fn add(library: &mut Library) {
    library.module("Interaction", |module| {
        module
            .function("AppActivate(Title, [Wait])", |call| {
                let title = call.string(0)?;
                let environment = call.machine.environment.clone();
                environment.activate(&title).map(|()| Value::Empty)
            })
            .function("Beep", |call| {
                call.machine.environment.beep();
                Ok(Value::Empty)
            })
            .function("CallByName(Object As Object, ProcName As String, CallType As VbCallType, ParamArray Args)", |call| {
                let object = call.object(0)?;
                let name = ferroui_visualbasic_syntax::fold(&call.string(1)?);
                let kind = match call.long(2)? {
                    1 => CallKind::Method,
                    2 => CallKind::Get,
                    4 => CallKind::Let,
                    8 => CallKind::Set,
                    _ => return Err(Fault::argument()),
                };
                let arguments = call.list(3);
                call.machine.call_by_name(&object, &name, kind, &arguments)
            })
            .function("Choose(Index As Single, ParamArray Choice)", |call| {
                let index = call.number(0)?.floor();
                let choices = call.list(1);
                if index < 1.0 || index > choices.len() as f64 {
                    return Ok(Value::Null);
                }
                Ok(choices[index as usize - 1].clone())
            })
            .function("Command As String", |call| text(call.machine.environment.command_line()))
            .function("CreateObject(Class As String, [ServerName As String]) As Object", create)
            .function("DeleteSetting(AppName As String, [Section], [Key])", |call| {
                let (application, section, key) = (call.string(0)?, call.optional_text(1)?, call.optional_text(2)?);
                let (section, key) = (section.map(|own| own.to_str()), key.map(|own| own.to_str()));
                let environment = call.machine.environment.clone();
                environment.change_setting(&application, section.as_deref(), key.as_deref(), None).map(|()| Value::Empty)
            })
            .function("DoEvents As Integer", |_| Err(Fault::ask(Request::Events)))
            .function("Environ(Expression) As String", |call| {
                let name = call.string(0)?;
                text(call.machine.environment.variable(&name).unwrap_or_default())
            })
            .function("GetAllSettings(AppName As String, Section As String)", |call| {
                let (application, section) = (call.string(0)?, call.string(1)?);
                let settings = call.machine.environment.settings(&application, &section);
                if settings.is_empty() {
                    return Ok(Value::Empty);
                }
                let mut array = crate::Array::table(settings.len(), 2, |row, column| {
                    let (key, value) = &settings[row];
                    Value::text(if column == 0 { key } else { value })
                });
                array.bounds.iter_mut().for_each(|dimension| dimension.lowest = 0);
                Ok(Value::Array(std::rc::Rc::new(array)))
            })
            .function("GetObject([PathName], [Class]) As Object", |call| {
                let path = call.optional_text(0)?.unwrap_or_default().to_str();
                let class = call.optional_text(1)?.unwrap_or_default().to_str();
                let environment = call.machine.environment.clone();
                environment.get_object(&path, &class).map(Value::from)
            })
            .function("GetSetting(AppName As String, Section As String, Key As String, [Default]) As String", |call| {
                let (application, section, key) = (call.string(0)?, call.string(1)?, call.string(2)?);
                match call.machine.environment.setting(&application, &section, &key) {
                    Some(value) => text(value),
                    None => Ok(Value::String(call.optional_text(3)?.unwrap_or_default())),
                }
            })
            .function("IIf(Expression, TruePart, FalsePart)", |call| {
                let holds = match call.plain(0)? {
                    Value::Null => false,
                    other => other.to_bool()?,
                };
                Ok(call.argument(if holds { 1 } else { 2 }).clone())
            })
            .function("InputBox(Prompt, [Title], [Default], [XPos], [YPos], [HelpFile], [Context]) As String", |call| {
                Err(Fault::ask(Request::Input {
                    text: call.text(0)?,
                    title: call.optional_text(1)?,
                    usual: call.optional_text(2)?.unwrap_or_default(),
                }))
            })
            .function("MsgBox(Prompt, [Buttons As VbMsgBoxStyle], [Title], [HelpFile], [Context]) As VbMsgBoxResult", |call| {
                let text = match call.plain(0)? {
                    Value::Null => return Err(Fault::error(94)),
                    // It is the only place where an error can be shown.
                    error @ Value::Error(_) => Text::from(shown(&error)),
                    other => other.to_text()?,
                };
                Err(Fault::ask(Request::Message { text, buttons: call.long_or(1, 0)?, title: call.optional_text(2)? }))
            })
            .function("Partition(Number, Start, Stop, Interval)", partition)
            .function("SaveSetting(AppName As String, Section As String, Key As String, Setting As String)", |call| {
                let (application, section, key, value) = (call.string(0)?, call.string(1)?, call.string(2)?, call.string(3)?);
                let environment = call.machine.environment.clone();
                environment.change_setting(&application, Some(&section), Some(&key), Some(&value)).map(|()| Value::Empty)
            })
            .function("SendKeys(String As String, [Wait])", |call| {
                let keys = call.string(0)?;
                let environment = call.machine.environment.clone();
                environment.send_keys(&keys).map(|()| Value::Empty)
            })
            .function("Shell(PathName, [WindowStyle As VbAppWinStyle]) As Double", |call| {
                let (command, style) = (call.string(0)?, call.long_or(1, 2)?);
                let environment = call.machine.environment.clone();
                environment.start_program(&command, style).map(Value::Double)
            })
            .function("Switch(ParamArray VarExpr)", |call| {
                let list = call.list(0);
                if list.len() % 2 != 0 {
                    return Err(Fault::argument());
                }
                for pair in list.chunks(2) {
                    let condition = call.machine.plain(&pair[0])?;
                    if !condition.is_null() && condition.to_bool()? {
                        return Ok(pair[1].clone());
                    }
                }
                Ok(Value::Null)
            })
            .function("Array(ParamArray ArgList)", |call| Ok(Value::list(Type::Variant, call.list(0))))
            .function("_ArrayFrom1(ParamArray ArgList)", |call| {
                let mut list = Array::list(Type::Variant, call.list(0));
                list.bounds[0].lowest = 1;
                Ok(Value::Array(Rc::new(list)))
            });
    });
}
