//! The module `Information`.

use super::text;
use crate::{Call, Fault, HostObject, Library, Object, Outcome, Text, Value};

/// The object `Err`.
pub(crate) struct ErrObject;

impl HostObject for ErrObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("VBA", "ErrObject")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        other.class() == self.class()
    }
}

const COLORS: [i32; 16] = [
    0, 0x80_0000, 0x8000, 0x80_8000, 0x80, 0x80_0080, 0x8080, 0xC0_C0C0, 0x80_8080, 0xFF_0000, 0xFF00, 0xFF_FF00, 0xFF,
    0xFF_00FF, 0xFFFF, 0xFF_FFFF,
];

fn bound(call: &mut Call<'_>, is_highest: bool) -> Outcome {
    let dimension = call.long_or(1, 1)?;
    let value = call.argument(0).clone();
    let Value::Array(array) = call.machine.follow(&value)? else { return Err(Fault::mismatch()) };
    let at = usize::try_from(dimension - 1).map_err(|_| Fault::error(9))?;
    let found = array.bounds.get(at).ok_or_else(|| Fault::error(9))?;
    Ok(Value::Long(if is_highest { found.highest() } else { found.lowest }))
}

pub(super) fn add(library: &mut Library) {
    library.module("Information", |module| {
        module
            .get("Erl As Long", |call| Ok(Value::Long(call.machine.error_line)))
            .get("Err As ErrObject", |_| Ok(Object::new(ErrObject).into()))
            .get("IMEStatus As VbIMEStatus", |_| Ok(Value::Long(0)))
            .function("IsArray(VarName) As Boolean", |call| Ok(Value::Boolean(call.argument(0).is_array())))
            .function("IsDate(Expression) As Boolean", |call| {
                let year = call.machine.year();
                Ok(Value::Boolean(match call.argument(0) {
                    Value::Date(_) => true,
                    Value::String(own) => ferroui_visualbasic_syntax::parse_date(&own.to_str(), year).is_some(),
                    _ => false,
                }))
            })
            .function("IsEmpty(Expression) As Boolean", |call| {
                let value = match call.argument(0) {
                    Value::Object(Some(_)) => call.plain(0).unwrap_or_default(),
                    other => other.clone(),
                };
                Ok(Value::Boolean(value.is_empty()))
            })
            .function("IsError(Expression) As Boolean", |call| {
                let value =
                    if matches!(call.argument(0), Value::Object(Some(_))) { call.plain(0)? } else { call.argument(0).clone() };
                Ok(Value::Boolean(matches!(value, Value::Error(_) | Value::Missing)))
            })
            .function("IsMissing(ArgName) As Boolean", |call| Ok(Value::Boolean(!call.has(0))))
            .function("IsNull(Expression) As Boolean", |call| {
                let value =
                    if matches!(call.argument(0), Value::Object(Some(_))) { call.plain(0)? } else { call.argument(0).clone() };
                Ok(Value::Boolean(value.is_null()))
            })
            .function("IsNumeric(Expression) As Boolean", |call| {
                let value =
                    if matches!(call.argument(0), Value::Object(Some(_))) { call.plain(0)? } else { call.argument(0).clone() };
                Ok(Value::Boolean(match &value {
                    Value::Empty => true,
                    Value::String(own) => crate::parse_number(&own.to_str()).is_some(),
                    other => other.is_number(),
                }))
            })
            .function("IsObject(Expression) As Boolean", |call| Ok(Value::Boolean(call.argument(0).is_object())))
            .function("QBColor(Color As Integer) As Long", |call| {
                let color = usize::try_from(call.long(0)?).ok().and_then(|at| COLORS.get(at));
                color.map(|color| Value::Long(*color)).ok_or_else(Fault::argument)
            })
            .function("RGB(Red As Integer, Green As Integer, Blue As Integer) As Long", |call| {
                let mut color = 0;
                for at in 0..3 {
                    let part = call.long(at)?;
                    if part < 0 {
                        return Err(Fault::argument());
                    }
                    color |= part.min(255) << (at * 8);
                }
                Ok(Value::Long(color))
            })
            .function("TypeName(VarName) As String", |call| {
                let value = call.argument(0).clone();
                text(call.machine.type_name(&value))
            })
            .function("VarType(VarName) As VbVarType", |call| {
                let value = match call.argument(0) {
                    // An object is what its usual member gives, where it has one.
                    Value::Object(Some(_)) => {
                        let object = call.argument(0).clone();
                        call.machine.plain(&object).unwrap_or(object)
                    }
                    other => other.clone(),
                };
                Ok(Value::Long(i32::from(value.var_type())))
            })
            .function("LBound(ArrayName, [Dimension As Long]) As Long", |call| bound(call, false))
            .function("UBound(ArrayName, [Dimension As Long]) As Long", |call| bound(call, true))
            // There are no addresses to give.
            .function("VarPtr(VarName) As LongPtr", |_| Ok(Value::LongLong(0)))
            .function("StrPtr(String) As LongPtr", |_| Ok(Value::LongLong(0)))
            .function("ObjPtr(Object) As LongPtr", |call| {
                Ok(Value::LongLong(match call.argument(0) {
                    Value::Object(Some(object)) => object.address() as i64,
                    _ => 0,
                }))
            });
    });
    library.class::<ErrObject>("ErrObject", |class| {
        class
            .get("Number As Long", |call, _| Ok(Value::Long(call.machine.error.number)))
            .is_default()
            .set("Number(Value As Long)", |call, _| {
                call.machine.error.number = call.long(0)?;
                Ok(())
            })
            .get("Description As String", |call, _| Ok(Value::String(call.machine.error.description.clone())))
            .set("Description(Value As String)", |call, _| {
                call.machine.error.description = call.text(0)?;
                Ok(())
            })
            .get("Source As String", |call, _| Ok(Value::String(call.machine.error.source.clone())))
            .set("Source(Value As String)", |call, _| {
                call.machine.error.source = call.text(0)?;
                Ok(())
            })
            .get("HelpFile As String", |call, _| Ok(Value::String(call.machine.error.help_file.clone())))
            .set("HelpFile(Value As String)", |call, _| {
                call.machine.error.help_file = call.text(0)?;
                Ok(())
            })
            .get("HelpContext As Long", |call, _| Ok(Value::Long(call.machine.error.help_context)))
            .set("HelpContext(Value As Long)", |call, _| {
                call.machine.error.help_context = call.long(0)?;
                Ok(())
            })
            .get("LastDllError As Long", |_, _| Ok(Value::Long(0)))
            .method("Clear", |call, _| {
                call.machine.error = crate::ErrorInfo::default();
                Ok(())
            })
            .method("Raise(Number As Long, [Source], [Description], [HelpFile], [HelpContext])", |call, _| {
                let number = call.long(0)?;
                if number == 0 {
                    return Err(Fault::argument());
                }
                let description = match call.optional_text(2)? {
                    Some(own) => own,
                    // The one that `Err` has is used again for the same error.
                    None if call.machine.error.number == number && !call.machine.error.description.is_empty() => {
                        call.machine.error.description.clone()
                    }
                    None => Text::from(crate::message_of(number)),
                };
                Err(Fault::info(crate::ErrorInfo {
                    number,
                    description,
                    source: call.optional_text(1)?.unwrap_or_default(),
                    help_file: call.optional_text(3)?.unwrap_or_default(),
                    help_context: call.long_or(4, 0)?,
                }))
            });
    });
}
