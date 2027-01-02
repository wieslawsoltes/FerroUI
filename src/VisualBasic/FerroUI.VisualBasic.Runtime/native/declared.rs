//! The functions of Windows that programs name most often with `Declare`, on every system. The
//! others are not there: nothing of a library is loaded.

use super::NativeEnvironment;
use crate::{Environment, Fault, Outcome, Request, Value};

/// Writes a text into the buffer of an argument, and gives its length.
fn put(arguments: &mut [Value], buffer: usize, text: &str) -> Outcome<usize> {
    let place = arguments.get_mut(buffer).ok_or_else(Fault::argument)?;
    let length = place.to_text()?.len();
    let count = text.encode_utf16().count();
    if count < length {
        let mut units: Vec<u16> = text.encode_utf16().collect();
        units.resize(length, 0);
        *place = Value::String(crate::Text::new(units));
    }
    Ok(count)
}

fn long(arguments: &[Value], at: usize) -> Outcome<i32> {
    arguments.get(at).ok_or_else(Fault::argument)?.to_i32()
}

/// Calls a function, unless it is none of these.
pub(super) fn call(own: &NativeEnvironment, library: &str, function: &str, arguments: &mut [Value]) -> Option<Outcome> {
    let library = library.rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
    let library = library.strip_suffix(".dll").unwrap_or(&library).to_owned();
    // The forms for the two kinds of texts do the same.
    let name = function.strip_suffix(['A', 'W']).filter(|name| name.ends_with(char::is_lowercase)).unwrap_or(function);
    let ticks = || Ok(Value::Long(own.started.elapsed().as_millis() as u32 as i32));
    // A counter with a whole number of 64 bits is read into a `Currency` or a `LongLong`.
    let counter = |arguments: &mut [Value], value: i64| {
        let place = arguments.first_mut().ok_or_else(Fault::argument)?;
        *place = if matches!(place, Value::LongLong(_)) { Value::LongLong(value) } else { Value::Currency(value) };
        Ok(Value::Long(1))
    };
    Some(match (library.as_str(), name) {
        ("kernel32", "Sleep") => long(arguments, 0).and_then(|time| {
            let until = own.now() + f64::from(time.max(0)) / 86_400_000.0;
            Err(Fault::ask(Request::Wait(until)))
        }),
        ("kernel32", "GetTickCount") | ("winmm", "timeGetTime") => ticks(),
        ("kernel32", "GetTickCount64") => Ok(Value::LongLong(own.started.elapsed().as_millis() as i64)),
        ("kernel32", "QueryPerformanceCounter") => counter(arguments, own.started.elapsed().as_nanos() as i64 / 100),
        ("kernel32", "QueryPerformanceFrequency") => counter(arguments, 10_000_000),
        ("kernel32", "Beep") | ("user32", "MessageBeep") => {
            own.beep();
            Ok(Value::Long(1))
        }
        ("kernel32", "GetTempPath") => put(arguments, 1, &super::temporary_folder()).map(|count| Value::Long(count as i32)),
        ("kernel32", "GetComputerName") | ("advapi32", "GetUserName") => {
            let names = if library == "kernel32" { ["COMPUTERNAME", "HOSTNAME"] } else { ["USERNAME", "USER"] };
            let name = names.iter().find_map(|name| own.variable(name)).unwrap_or_else(|| "localhost".to_owned());
            put(arguments, 0, &name).map(|count| {
                if let Some(length) = arguments.get_mut(1) {
                    *length = Value::Long(count as i32 + i32::from(library == "advapi32"));
                }
                Value::Long(1)
            })
        }
        ("kernel32", "GetCurrentProcessId") => Ok(Value::Long(std::process::id() as i32)),
        ("kernel32", "GetLastError") => Ok(Value::Long(0)),
        _ => return None,
    })
}
