#!/usr/bin/env python3
"""The calls between FerroUI and the .NET objects of `FerroUI.Avalonia`, written on both sides from one
table (`bindings/avalonia/bridge.json`): the struct of function pointers, its empty form for the tests and
the hooks in Rust (`managed_calls.rs`); the same struct, the receivers and the interface of an element in
C# (`FerroManagedCalls.g.cs`); and the events of the input: what they carry, the slots that call an
override, the listeners that call the handlers (`managed_events.rs`, `InputEvents.g.cs`).

What .NET knows of FerroUI is declared from the Rust source itself: the functions and structs of the files in
`imports` (`FerroImports.g.cs`), the constants of `enums` and the records of a frame (`FerroShared.g.cs`), and
the functions of .NET FerroUI gets the address of, by the Rust type of the callback (`entries`). Calls that need
no more than what comes before and after every call are members of a class (`wrappers`, `parts`), and what the
layout knows is read where a struct of Rust says it is (`places`).

The two sides agree on nothing but the order and the types of the pointers, which no compiler checks, so
neither is written by hand. A receiver catches what the object throws: nothing unwinds through FerroUI.

    python3 scripts/generate_avalonia_bridge.py            # writes the files
    python3 scripts/generate_avalonia_bridge.py --check    # exit 1 if one is stale
"""

import argparse
import functools
import json
import re
import sys

from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / "bindings/avalonia/bridge.json"
RUST = ROOT / "bindings/avalonia/native/src/managed_calls.rs"
CSHARP = ROOT / "bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroManagedCalls.g.cs"
CSHARP_SHARED = ROOT / "bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroShared.g.cs"
CSHARP_BACKENDS = ROOT / "bindings/avalonia/src/FerroUI.Avalonia.Backends/Generated/FerroBackendExtensions.g.cs"
FRAMES = ROOT / "src/FerroUI.CApi/frame.rs"
RUST_EVENTS = ROOT / "bindings/avalonia/native/src/managed_events.rs"
# With the hand-written files: the generator of the API leaves out what it finds there.
CSHARP_EVENTS = ROOT / "bindings/avalonia/src/Avalonia.Base/Runtime/InputEvents.g.cs"
CSHARP_ARGUMENTS = ROOT / "bindings/avalonia/src/Avalonia.Base/Runtime/InputArguments.g.cs"
CSHARP_CONTROL_ARGUMENTS = ROOT / "bindings/avalonia/src/Avalonia.Controls/Runtime/InputArguments.g.cs"
CSHARP_IMPORTS = ROOT / "bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroImports.g.cs"
CSHARP_MEMBERS = ROOT / "bindings/avalonia/src/Avalonia.Controls/Runtime/ElementMembers.g.cs"
CSHARP_CALLS = ROOT / "bindings/avalonia/src/Avalonia.Base/Runtime/ElementCalls.g.cs"

# type: Rust, C# pointer, C# parameter of the interface, how a receiver passes it on
TYPES = {
    "f64": ("f64", "double", "double", "{0}"),
    "i32": ("i32", "int", "int", "{0}"),
    "i64": ("i64", "long", "long", "{0}"),
    "bool": ("bool", "byte", "bool", "{0} != 0"),
    "rect": ("*const f64", "FerroRect*", "in FerroRect", "in *{0}"),
    "handle": ("FerroHandle", "ulong", "ulong", "{0}"),
    "element": ("FerroHandle", "ulong", "IFerroElement?", "OfHandle({0})"),
    "object": ("*mut c_void", "void*", "object?", "ObjectOf({0})"),
    "out f64": ("*mut f64", "double*", "out double", "out *{0}"),
    "out i64": ("*mut i64", "long*", "out long", "out *{0}"),
    "in_out f64": ("*mut f64", "double*", "Span<double>", "new Span<double>({0}, 4)"),
    "input": ("*mut InputEvent", "FerroInputEvent*", "ref FerroInputEvent", "ref *{0}"),
    "value": ("*const FerroValue", "FerroValue*", "in FerroValue", "in *{0}"),
    "memory": ("*const c_void", "void*", "nint", "(nint){0}"),
}
# Memory with its length, `ints(count)`: Rust, C# pointer, C# span. A length that is an argument itself crosses beside it only.
SPANS = {
    "out u8": ("*mut u8", "byte*", "Span<byte>"),
    "handles": ("*const FerroHandle", "ulong*", "ReadOnlySpan<ulong>"),
    "objects": ("*const c_void", "void*", "ReadOnlySpan<nint>"),
    "ints": ("*const i32", "int*", "ReadOnlySpan<int>"),
    "utf8": ("*const u8", "byte*", "ReadOnlySpan<byte>"),
}
# type of a field of the input event: Rust, C#
FIELDS = {
    "i32": ("i32", "int"), "i64": ("i64", "long"), "u64": ("u64", "ulong"), "f64": ("f64", "double"),
    "f64*4": ("[f64; 4]", "FerroRect"), "data": ("*mut c_void", "nint"), "text": ("*const u8", "nint"),
}
# type: Rust, its empty value, C# pointer, C# of the interface, the answer of a receiver, its answer to an exception
RETURNS = {
    "void": (None, "", "void", "void", "{0}", None),
    "status": ("FerroStatus", "FERRO_OK", "int", "void", "{0}", "-1"),
    "bool": ("bool", "false", "byte", "bool", "{0} ? (byte)1 : (byte)0", "0"),
    "i32": ("i32", "0", "int", "int", "{0}", "0"),
    "i64": ("i64", "0", "long", "long", "{0}", "0"),
    "handle": ("FerroHandle", "0", "ulong", "ulong", "{0}", "0"),
}


def pascal(name: str) -> str:
    return "".join(part.capitalize() for part in name.split("_"))


def camel(name: str) -> str:
    text = pascal(name)
    return text[0].lower() + text[1:]


def wrap(text: str, prefix: str, width: int = 110) -> list:
    lines, line = [], prefix
    for word in text.split():
        if len(line) + len(word) + 1 > width and line != prefix:
            lines.append(line.rstrip())
            line = prefix
        line += word + " "
    return [*lines, line.rstrip()]


def upper(name: str) -> str:
    return "".join("_" + c if c.isupper() and i else c for i, c in enumerate(name)).upper()


class Call:
    def __init__(self, entry: dict):
        self.name = entry["name"]
        self.doc = entry["doc"]
        # A static method takes the call, with `object` after the object it is about; with `member` the object has one for it too.
        self.to, self.takes_object, self.failed = entry.get("to"), entry.get("object", False), entry.get("failed", "Failed")
        self.is_member = not self.to or entry.get("member", False)
        self.returns = entry.get("returns", "void")
        # What the object does with it, where that is the same for all: the class of .NET need not say.
        self.does = entry.get("does")
        self.args, self.lengths = [], set()
        for arg in entry.get("args", []):
            name, kind = arg.split(" ", 1)
            span = re.fullmatch(r"([\w ]+)\((.+)\)", kind)
            if span:
                rust_type, pointer, managed = SPANS[span[1]]
                length = re.sub(r"[a-z_]+", lambda found: camel(found[0]), span[2])
                self.args.append((name, (rust_type, pointer, managed, f"new {managed}({{0}}, Math.Max({length}, 0))")))
                self.lengths.add(span[2])
            elif kind in TYPES:
                self.args.append((name, TYPES[kind]))
            else:
                sys.exit(f"{TABLE.name}: {self.name} has a type that is not known: {kind}")
        self.told = [(name, kind) for name, kind in self.args if name not in self.lengths]
        if self.returns not in RETURNS:
            sys.exit(f"{TABLE.name}: {self.name} has a type that is not known: {self.returns}")

    def rust_type(self) -> str:
        args = ["*mut c_void", *(f"{name}: {kind[0]}" for name, kind in self.args)]
        result = RETURNS[self.returns][0]
        return f"unsafe extern \"C\" fn({', '.join(args)})" + (f" -> {result}" if result else "")

    def rust_empty(self) -> list:
        args = ["_: *mut c_void", *(f"_: {kind[0]}" for _, kind in self.args)]
        result, value = RETURNS[self.returns][:2]
        head = f"        unsafe extern \"C\" fn {self.name}({', '.join(args)})" + (f" -> {result}" if result else "")
        return [head + " {", f"            {value}", "        }"] if value else [head + " {}"]

    def pointer(self) -> str:
        types = ["void*", *(kind[1] for _, kind in self.args), RETURNS[self.returns][2]]
        return f"delegate* unmanaged[Cdecl]<{', '.join(types)}>"

    def member(self, element: str = "IFerroElement?") -> str:
        args = ", ".join(f"{element if kind is TYPES['element'] else kind[2]} {camel(name)}" for name, kind in self.told)
        return f"Element{pascal(self.name)}({args})"

    def of_object(self) -> list:
        """The member of every object of .NET, for its class to override."""
        returns = RETURNS[self.returns][3]
        passed = ", ".join(("ref " if kind[2].startswith("ref ") else "in " if kind[2].startswith("in ") else "out " if kind[2].startswith("out ") else "") + camel(name)
                           + (" as Visual" if kind is TYPES["element"] else "") for name, kind in self.told)
        outs = "".join(f"{camel(name)} = default; " for name, kind in self.told if kind[2].startswith("out "))
        body = f"=> {self.does};" if self.does else "{ " + outs + ("" if returns == "void" else "return default; ") + "}"
        return [f"        /// <summary>{code(self.doc)}</summary>", f"        internal virtual {returns} {self.member('Visual?')} {body}",
                f"        {returns} IFerroElement.{self.member()} => Element{pascal(self.name)}({passed});", ""]

    def receiver(self) -> list:
        _, _, pointer, plain, answer, failed = RETURNS[self.returns]
        args = ", ".join(["void* data", *(f"{kind[1]} {camel(name)}" for name, kind in self.args)])
        passed = ", ".join(([] if not self.takes_object else ["ObjectOf(data)"]) + [kind[3].format(camel(name)) for name, kind in self.told])
        if self.to:
            result = "" if plain == "void" else "return "
            return ["    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]", f"    private static {pointer} On{pascal(self.name)}({args})", "    {",
                    f"        try {{ {result}{answer.format(f'{self.to}({passed})')};{' return 0;' if self.returns == 'status' else ''} }}",
                    f"        catch (Exception e) {{ {self.failed}(e);{'' if failed is None else f' return {failed};'} }}", "    }", ""]
        call = f"Element{pascal(self.name)}({passed})"
        outs = [camel(name) for name, kind in self.told if kind[2].startswith("out ")]
        body = []
        if plain == "void" and not outs and self.returns == "void":
            body.append(f"        try {{ Of(data)?.{call}; }}")
        elif plain == "void":
            body += ["        try", "        {", f"            Of(data)?.{call};", "            return 0;", "        }"]
        elif outs:
            body += ["        try", "        {"]
            body += [f"            *{out} = 0;" for out in outs]
            body += [f"            return Of(data) is {{ }} element && element.{call} ? (byte)1 : (byte)0;" if self.returns == "bool"
                     else f"            return Of(data) is {{ }} element ? element.{call} : {failed};", "        }"]
        elif self.returns == "bool":
            body.append(f"        try {{ return Of(data)?.{call} == true ? (byte)1 : (byte)0; }}")
        else:
            body.append(f"        try {{ return Of(data)?.{call} ?? {failed}; }}")
        body.append("        catch (Exception e) { Failed(e); }" if failed is None else f"        catch (Exception e) {{ Failed(e); return {failed}; }}")
        return ["    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]",
                f"    private static {pointer} On{pascal(self.name)}({args})", "    {", *body, "    }", ""]


def rust(table: dict, calls: list) -> str:
    out = ["//! The calls FerroUI makes into .NET. Generated by `scripts/generate_avalonia_bridge.py` from",
           "//! `bindings/avalonia/bridge.json`: do not edit.", "",
           "use crate::managed_events::InputEvent;", "use ferroui_capi::{FerroHandle, FerroStatus, FerroValue};",
           "use std::ffi::c_void;", ""]
    for bit, (name, doc) in enumerate(table["hooks"]):
        out += [f"/// {doc}", f"pub const HOOK_{upper(name)}: u32 = 1 << {bit};"]
    out += ["", "/// The functions of .NET. The first argument of each is the `GCHandle` of the object.", "#[repr(C)]",
            "#[derive(Clone, Copy)]", "pub struct ManagedCallbacks {"]
    for call in calls:
        out += [*wrap(call.doc, "    /// "), f"    pub {call.name}: {call.rust_type()},"]
    out += ["}", "", "#[cfg(test)]", "impl ManagedCallbacks {",
            "    /// Callbacks that do nothing, for a test to set the ones it is about.", "    pub(crate) fn none() -> Self {"]
    if any(call.returns == "status" for call in calls):
        out.append("        use ferroui_capi::FERRO_OK;")
    for call in calls:
        out += call.rust_empty()
    out += ["        Self {", *(f"            {call.name}," for call in calls), "        }", "    }", "}", ""]
    return "\n".join(out)


def csharp(table: dict, calls: list) -> str:
    out = ["// <auto-generated>scripts/generate_avalonia_bridge.py, from bindings/avalonia/bridge.json</auto-generated>",
           "#nullable enable", "using System;", "using System.Runtime.CompilerServices;", "using System.Runtime.InteropServices;", "",
           "namespace FerroUI.Avalonia.Interop;", "",
           "/// <summary>The members of an element .NET takes part in: the slots of its virtual table that call it.</summary>",
           "[Flags]", "public enum FerroHooks : uint", "{", "    None = 0,"]
    for bit, (name, doc) in enumerate(table["hooks"]):
        out += [f"    /// <summary>{code(doc)}</summary>", f"    {name} = 1 << {bit},"]
    out += ["}", "", "/// <summary>The .NET object of an element: what FerroUI calls where the class of the object overrides a member.</summary>",
            "public partial interface IFerroElement", "{"]
    for call in calls:
        if call.is_member:
            out += [f"    /// <summary>{code(call.doc)}</summary>", f"    {RETURNS[call.returns][3]} {call.member()};", ""]
    out[-1] = "}"
    out += ["", "/// <summary>The events of the input .NET takes part in.</summary>", "public enum FerroInput", "{"]
    out += [f"    {pascal(event['name'])}," for event in table["events"]]
    out += ["}", "", "/// <summary>What an event of the input carries.</summary>", "[StructLayout(LayoutKind.Sequential)]",
            "public struct FerroInputEvent", "{"]
    for name, kind, doc in table["input_event"]:
        out += [f"    /// <summary>{code(doc)}</summary>", f"    public {FIELDS[kind][1]} {pascal(name)};"]
    out += ["}", "", "[StructLayout(LayoutKind.Sequential)]", "internal unsafe struct FerroManagedCallbacks", "{"]
    out += [f"    public {call.pointer()} {pascal(call.name)};" for call in calls]
    out += ["}", "", "public static unsafe partial class FerroElementBridge", "{",
            "    private static FerroManagedCallbacks Callbacks => new()", "    {"]
    out += [f"        {pascal(call.name)} = &On{pascal(call.name)}," for call in calls]
    out += ["    };", "", "    private static object? ObjectOf(void* data) => data != null ? GCHandle.FromIntPtr((nint)data).Target : null;", ""]
    for call in calls:
        out += call.receiver()
    out += wrapped(table["wrappers"])
    out[-1] = "}"
    for entry in table["parts"]:
        out += ["", f"unsafe partial class {entry['in']}", "{", *wrapped(entry["calls"], "" if entry.get("objects") else "static ")]
        out[-1] = "}"
    out += csharp_places(table["places"])
    return "\n".join(out) + "\n"


def csharp_calls(calls: list) -> str:
    """What FerroUI calls of an object, as members of all objects of .NET."""
    out = ["// <auto-generated>scripts/generate_avalonia_bridge.py, from bindings/avalonia/bridge.json</auto-generated>", "#nullable enable", "using System;",
           "using Avalonia.Data;", "using FerroUI.Avalonia.Interop;", "", "namespace Avalonia", "{", "    public partial class AvaloniaObject : IFerroElement", "    {"]
    for call in calls:
        if call.is_member:
            out += call.of_object()
    out[-1] = "    }"
    return "\n".join([*out, "}", ""])


def is_slot(member: dict) -> bool:
    """Whether a class of .NET can override the member; others are only called, or are events FerroUI raises (`signal`)."""
    return not member.get("call") and not member.get("signal")


def classes_of(table: dict, called: bool = False) -> list:
    """The classes with overridable members, a base before what derives from it; with `called`, all with members."""
    return list(dict.fromkeys(member["class"] for member in table["members"] if called or is_slot(member)))


def rust_members(table: dict) -> list:
    out = [f"pub const MEMBER_{upper(m['class'])}_{m['slot'].upper()}: i32 = {i};" for i, m in enumerate(table["members"])] + [""]
    for m in table["members"]:
        if not is_slot(m):
            continue
        out += [f"fn {m['slot']}_slot(this: &{m['class']}) {{", f"    if !overridden_member(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}) {{",
                f"        (original(this).{m['slot']})(this);", "    }", "}", ""]
    out += ["/// Replaces the members of a table a class of .NET overrides.", "///", "/// # Safety",
            "/// `table` is a copy of the table of the most-derived class of `object`.",
            "pub(crate) unsafe fn patch_members(table: *mut u8, object: &FerroObject) {"]
    for name in classes_of(table):
        out += [f"    if object.is::<{name}>() {{", "        // SAFETY: a table starts with the one of its base class.",
                f"        let table = unsafe {{ &mut *(table as *mut <{name} as ObjectType>::VTable) }};"]
        out += [f"        table.{m['slot']} = {m['slot']}_slot;" for m in table["members"] if m["class"] == name and is_slot(m)] + ["    }"]
    out += ["}", "", "/// Runs a member of the FerroUI class of an element. False: it has no such member.",
            "pub(crate) fn call_member(object: &FerroObject, member: i32) -> bool {", "    match member {"]
    for m in table["members"]:
        if m.get("signal"):
            continue
        out += [f"        MEMBER_{upper(m['class'])}_{m['slot'].upper()} => object.downcast_ref::<{m['class']}>().map(|this| {f"this.{m['slot']}()" if m.get("call") else f"(original(this).{m['slot']})(this)"}).is_some(),"]
    out += ["        _ => false,", "    }", "}", ""]
    out += ["/// Has FerroUI tell .NET the events of an object that have no arguments (`signal` in `members`).",
            "pub(crate) fn connect_signals(object: &Ref<FerroObject>) {"]
    for name in dict.fromkeys(m["class"] for m in table["members"] if m.get("signal")):
        out += [f"    if let Some(this) = object.downcast_ref::<{name}>() {{"]
        for m in table["members"]:
            if m["class"] != name or not m.get("signal"):
                continue
            number = f"MEMBER_{upper(name)}_{m['slot'].upper()}"
            # One with a number: that is above the number of the member.
            handler = (f"{{ let tell = crate::managed_input::signal_with(object, {number}); move |e| tell({m['value']}) }}" if "value" in m
                       else f"crate::managed_input::signal(object, {number})")
            out.append(f"        this.{m['slot']}({handler}).detach();")
        out.append("    }")
    return out + ["}", ""]


def snake(name: str) -> str:
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def hooked(members: list) -> dict:
    """The events with members of a class above the input, by the hook that says a class overrides one."""
    out = {}
    for event in members:
        if "owner" in event:
            out.setdefault(event["hook"], []).append(event)
    return out


def rust_events(table: dict) -> str:
    events = table["events"]
    members = [event for event in events if event.get("member", True)]
    args = sorted({event["args"] for event in members if event["args"] != "RoutedEventArgs"})
    owners = sorted({event["owner"] for event in events if "owner" in event} | set(classes_of(table, called=True)) | set(table["plain_events"]))
    modules = sorted({table["classes"][name][0] for name in owners})
    out = ["//! The events of the input .NET takes part in. Generated by `scripts/generate_avalonia_bridge.py` from",
           "//! `bindings/avalonia/bridge.json`: do not edit.", "",
           "use crate::managed::{original, InputTable};", "use crate::managed_input::{overridden, overridden_member, route_finished, route_step};",
           f"use ferroui_base::input::{{{', '.join(args)}, InputElement}};",
           "use ferroui_base::interactivity::{IRoutedEventArgs, Interactive, RoutedEvent, RoutedEventArgs, RoutingStrategies};",
           "use ferroui_base::{FerroObject, ObjectType, Ref, Upcast};",
           *(f"use {module}::{{{', '.join(name for name in owners if table['classes'][name][0] == module)}}};" for module in modules),
           "use std::ffi::c_void;", "",
           "/// What an event of the input carries.", "#[repr(C)]", "#[derive(Clone, Copy)]", "pub struct InputEvent {"]
    for name, kind, doc in table["input_event"]:
        out += [f"    /// {doc}", f"    pub {name}: {FIELDS[kind][0]},"]
    out += ["}", ""]
    out += [f"pub const {event['name'].upper()}: i32 = {i};" for i, event in enumerate(events)]
    out += ["", "const ROUTES: RoutingStrategies = RoutingStrategies::DIRECT.union(RoutingStrategies::TUNNEL).union(RoutingStrategies::BUBBLE);",
            "", "/// The handler .NET has for its own listeners says nothing about those of FerroUI.", "pub(crate) fn uncounted(event: RoutedEvent) {",
            "    event.listeners().set(event.listeners().get().saturating_sub(1));", "}",
            "", "/// Has the event `kind` call .NET on every element of a route that asks for it.", "pub(crate) fn listen(kind: i32) {", "    match kind {"]
    for event in events:
        name = event["name"]
        out += [f"        {name.upper()} => {{", f"            let event = {event.get('owner', 'InputElement')}::{name}_event();",
                f"            event.add_class_handler_untyped(Interactive::TYPE, |target, args| route_step(target, args, {name.upper()}), ROUTES, true).detach();",
                "            uncounted(event.as_routed_event());",
                f"            event.route_finished().subscribe(|args| route_finished(args, {name.upper()})).detach();", "        }"]
    out += ["        _ => {}", "    }", "}", ""]
    for event in members:
        name, kind = event["name"], event["args"]
        out += [f"fn {name}_slot(this: &{event.get('owner', 'InputElement')}, e: &{kind}) {{", f"    if !overridden(this.upcast(), e, {name.upper()}) {{",
                f"        (original(this).on_{name})(this, e);", "    }", "}", ""]
    out += ["/// Replaces the members of the input in a table.", "pub(crate) fn patch(table: &mut InputTable) {"]
    out += [f"    table.on_{event['name']} = {event['name']}_slot;" for event in members if "owner" not in event]
    out += ["}", ""]
    for hook, owned in hooked(members).items():
        owner = owned[0]["owner"]
        out += [f"/// Replaces the members of a table for `HOOK_{upper(hook)}`.", f"pub(crate) fn patch_{snake(hook)}(table: &mut <{owner} as ObjectType>::VTable) {{"]
        out += [f"    table.on_{event['name']} = {event['name']}_slot;" for event in owned] + ["}", ""]
    out += ["/// Runs the member of the FerroUI class of an element for the event `kind`.",
            "pub(crate) fn call_original(this: &InputElement, args: &dyn IRoutedEventArgs, kind: i32) {", "    let table = original(this);", "    match kind {"]
    for event in members:
        if "owner" in event:
            owner = event["owner"]
            out += [f"        {event['name'].upper()} => {{", f"            let object: &FerroObject = this.upcast();",
                    f"            if let Some((this, e)) = object.downcast_ref::<{owner}>().zip(args.downcast_ref::<{event['args']}>()) {{",
                    f"                (original(this).on_{event['name']})(this, e);", "            }", "        }"]
            continue
        out += [f"        {event['name'].upper()} => {{", f"            if let Some(e) = args.downcast_ref::<{event['args']}>() {{",
                f"                (table.on_{event['name']})(this, e);", "            }", "        }"]
    out += ["        _ => {}", "    }", "}", ""]
    out += ["/// An event FerroUI registers when somebody first asks for it, by its class and its name (`plain_events`).",
            "pub(crate) fn plain_event(owner: &str, name: &str) -> Option<RoutedEvent> {", "    Some(match (owner, name) {"]
    out += [f'        ("{owner}", "{name}") => {owner}::{snake(name)}_event().as_routed_event(),' for owner, names in table["plain_events"].items() for name in names]
    out += ["        _ => return None,", "    })", "}", "", *rust_members(table)]
    return "\n".join(out)


def csharp_members(table: dict) -> str:
    out = ["// <auto-generated>scripts/generate_avalonia_bridge.py, from bindings/avalonia/bridge.json</auto-generated>",
           "#nullable enable", "using Avalonia.Interactivity;", "using FerroUI.Avalonia.Interop;", ""]
    for hook, owned in hooked([event for event in table["events"] if event.get("member", True)]).items():
        name = owned[0]["owner"]
        out += [f"namespace {table['classes'][name][1]}", "{", f"    public partial class {name}", "    {",
                *(f"        protected virtual void On{pascal(e['name'])}({e['args']} e) => CallElementMember(FerroInput.{pascal(e['name'])}, e);" for e in owned),
                "", f"        /// <summary>What FerroUI has to call for an application that overrides one of them.</summary>", f"        private FerroHooks Overridden{hook}() =>",
                "            " + " || ".join(f"IsOfApplication((System.Action<{e['args']}>)On{pascal(e['name'])})" for e in owned) + f" ? FerroHooks.{hook} : 0;",
                "", f"        private static void Route{hook}()", "        {",
                *(f"            RouteInput(FerroInput.{pascal(e['name'])}, {pascal(e['name'])}Event);" for e in owned), "        }",
                "", "        private protected override void CallInputMember(FerroInput kind, RoutedEventArgs e)", "        {", "            switch (kind)", "            {",
                *(f"                case FerroInput.{pascal(e['name'])}: On{pascal(e['name'])}({'' if e['args'] == 'RoutedEventArgs' else '(' + e['args'] + ')'}e); break;" for e in owned),
                "                default: base.CallInputMember(kind, e); break;", "            }", "        }", "    }", "}", ""]
    for name in classes_of(table, called=True):
        members = [(i, m["name"]) for i, m in enumerate(table["members"]) if m["class"] == name and is_slot(m)]
        signals = [(i, m) for i, m in enumerate(table["members"]) if m["class"] == name and m.get("signal")]
        called = [(i, m["name"]) for i, m in enumerate(table["members"]) if m["class"] == name and m.get("call")]
        out += [f"namespace {table['classes'][name][1]}", "{", f"    public partial class {name}", "    {"]
        out += [f"        protected virtual void {member}() => CallElementMember({i});" for i, member in members]
        out += [f"        public void {member}() => CallElementMember({i});" for i, member in called]
        for _, m in signals:
            if m["signal"] is not True:
                out.append(f"        protected virtual void {m['signal']}() => {m['name']}?.Invoke(this, System.EventArgs.Empty);")
        if not members and not signals:
            out += ["    }", "}", ""]
            continue
        overridden = " || ".join(f"IsOfApplication((System.Action){member})" for _, member in members)
        hooks = ([f"({overridden} ? FerroHooks.Members : 0)"] if members else []) + (["FerroHooks.Signals"] if signals else [])
        out += ["", "        private protected override FerroHooks OverriddenMembers() =>",
                f"            base.OverriddenMembers() | {' | '.join(hooks)};"]
        out += ["", "        internal override void ElementMember(int member)", "        {", "            int value = member >> 16;", "            switch (member & 0xFFFF)", "            {"]
        out += [f"                case {i}: {member}(); break;" for i, member in members]
        out += [f"                case {i}: {f'{m["name"]}?.Invoke(this, {m.get("args", "System.EventArgs.Empty")})' if m['signal'] is True else m['signal'] + '()'}; break;" for i, m in signals]
        out += ["                default: base.ElementMember(member); break;", "            }", "        }", "    }", "}", ""]
    return "\n".join(out)


def csharp_events(table: dict) -> str:
    events = table["events"]
    members = [event for event in events if event.get("member", True) and "owner" not in event]
    out = ["// <auto-generated>scripts/generate_avalonia_bridge.py, from bindings/avalonia/bridge.json</auto-generated>",
           "#nullable enable", "using Avalonia.Interactivity;", "using FerroUI.Avalonia.Interop;", "",
           "namespace Avalonia.Input", "{", "    public partial class InputElement", "    {",
           "        /// <summary>The events of the input by their number in FerroUI.</summary>",
           "        private static RoutedEvent[] InputEvents() =>", "        ["]
    out += [f"            {pascal(event['name'])}Event," for event in events if "owner" not in event]
    out += ["        ];", "", "        /// <summary>Whether the class is one of an application that overrides a member of the input.</summary>",
            "        private bool OverridesInput() =>"]
    out += ["            " + " || ".join(f"IsOfApplication((System.Action<{event['args']}>)On{pascal(event['name'])})" for event in members) + ";"]
    out += ["", "        private static void AddOwnClassHandlers()", "        {"]
    out += [f"            {pascal(event['name'])}Event.AddOwnClassHandler<InputElement>(static (x, e) => x.On{pascal(event['name'])}(e));" for event in members]
    out += ["        }", "", "        /// <summary>Calls the member of an event, as an override of it expects.</summary>",
            "        private protected virtual void CallInputMember(FerroInput kind, RoutedEventArgs e)", "        {", "            switch (kind)", "            {"]
    out += [f"                case FerroInput.{pascal(event['name'])}: On{pascal(event['name'])}(({event['args']})e); break;" for event in members]
    out += ["            }", "        }", ""]
    for event in members:
        out += [f"        protected virtual void On{pascal(event['name'])}({event['args']} e) => CallElementMember(FerroInput.{pascal(event['name'])}, e);"]
    out += ["    }", "}", "", "namespace Avalonia", "{", "    /// <summary>The properties whose changes FerroUI tells .NET, by the name of the class.</summary>",
            "    internal static class ReportedProperties", "    {", "        public static string[]? Of(string type) => type switch", "        {"]
    for owner, names in table["reports"].items():
        out.append(f"            \"{owner}\" => [{', '.join(chr(34) + name + chr(34) for name in names)}],")
    out += ["            _ => null,", "        };", "    }"]
    out += ["}", ""]
    return "\n".join(out)


# what an argument is made of that no member has: C#
WHOLE = {"event": "routedEvent", "source": "(source as Interactive)!", "pointer": "InputElement.PointerOf(in input)", "root": "InputElement.ElementOf(input.Root)!",
         "position": "new Point(input.X, input.Y)", "timestamp": "input.Timestamp", "properties": "InputElement.PropertiesOf(in input)",
         "modifiers": "(KeyModifiers)input.Modifiers"}
PAIRS = {"position": ("X", "Y"), "delta": ("DeltaX", "DeltaY")}


def made(entry: str) -> str:
    """An argument from the event FerroUI routes: a whole of it, or `Member Type word`."""
    if entry in WHOLE:
        return WHOLE[entry]
    _, kind, word = entry.split()
    if word in PAIRS:
        return f"new {kind}({', '.join('input.' + part for part in PAIRS[word])})"
    if word == "text":
        return "InputElement.TextOf(in input)!"
    if word == "contact":
        return "Unsafe.BitCast<FerroRect, Rect>(input.Contact)"
    if word.endswith("_focus"):
        return f"(InputElement.ElementOf(input.{pascal(word)}) as {kind})!"
    field = "input." + ".".join(pascal(part) for part in word.split("."))
    return field if kind in ("int", "double") else f"{field} != 0" if kind == "bool" else f"({kind}){field}"


def read(entry: str, of: str = "e.") -> str:
    """The word of the event for a member of the arguments .NET raises, `` for one that is not read."""
    if entry in WHOLE:
        return ""
    member, kind, word = entry.split()
    value = of + member
    if word in PAIRS:
        return f"({', '.join('input.' + part for part in PAIRS[word])}) = ({value}.X, {value}.Y); "
    if word == "text":
        return f"text = {value}; "
    if word == "contact":
        return f"input.Contact = Unsafe.BitCast<Rect, FerroRect>({value}); "
    if word.endswith("_focus"):
        return ""
    field = "input." + ".".join(pascal(part) for part in word.split("."))
    return f"{field} = {value if kind in ('int', 'double') else f'{value} ? 1 : 0' if kind == 'bool' else f'(int){value}'}; "


def csharp_arguments(table: dict, package: str) -> str:
    """How the arguments of an event are made from what FerroUI routes, and read where .NET raises them."""
    own = {name: entry for name, entry in table["arguments"].items() if entry.get("in", "Avalonia.Base") == package}
    out = ["// <auto-generated>scripts/generate_avalonia_bridge.py, from bindings/avalonia/bridge.json</auto-generated>", "#nullable enable", "using System;",
           "using System.Collections.Generic;", "using System.Runtime.CompilerServices;", "using Avalonia.Input;", "using Avalonia.Interactivity;",
           "using Avalonia.Media;", "using FerroUI.Avalonia.Interop;", ""]
    if package == "Avalonia.Base":
        out += ["namespace Avalonia.Interactivity", "{",
                "    /// <summary>The classes of the arguments of the events FerroUI routes: how .NET makes them, and what of them FerroUI gets for one .NET raises.</summary>",
                "    internal static class InputArguments", "    {",
                "        internal delegate RoutedEventArgs Maker(RoutedEvent routedEvent, Visual? source, in FerroInputEvent input);",
                "        internal delegate bool Reader(RoutedEventArgs args, ref FerroInputEvent input, ref string? text, ref Visual? root);", "",
                "        internal static readonly Dictionary<Type, (Maker Make, Reader Read)> Of = new()", "        {"]
    else:
        out += [f"namespace {package}", "{", "    internal static class InputArgumentsOfControls", "    {", "        [ModuleInitializer]", "        internal static void Register()", "        {"]
    for name, entry in own.items():
        given = entry.get("new", [])
        make = entry.get("make") or f"new {name}({', '.join(made(part) for part in given)})"
        if entry.get("set"):
            make += " { " + ", ".join(f"{part.split()[0]} = {made(part)}" for part in entry["set"]) + " }"
        words = entry.get("read", "") + (" " if "read" in entry else "") + "".join(read(part) for part in [*given, *entry.get("set", []), *entry.get("change", [])])
        body = "false" if not entry.get("raised", True) else f"args is {name}" if not words else f"{{ if (args is not {name} e) return false; {words}return true; }}"
        head = f"[typeof({name})] = " if package == "Avalonia.Base" else f"InputArguments.Of[typeof({name})] = "
        out += [f"            {head}(static (routedEvent, source, in input) => {make},",
                f"                static (args, ref input, ref text, ref root) => {body}){',' if package == 'Avalonia.Base' else ';'}"]
    out += ["        };" if package == "Avalonia.Base" else "        }", "    }", "}", ""]
    for name, entry in own.items():
        if "cancel" not in entry and "change" not in entry:
            continue
        space = "Avalonia.Controls" if package != "Avalonia.Base" else "Avalonia.Interactivity" if name == "CancelRoutedEventArgs" else "Avalonia.Input"
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {"]
        if "cancel" in entry:
            out += [f"        internal override bool IsCanceled {{ get => {entry['cancel']}; set => {entry['cancel']} = value; }}"]
        for part in entry.get("change", []):
            out += [f"        internal override void Take(in FerroInputEvent input) => {part.split()[0]} = {made(part)};",
                    f"        internal override void Give(ref FerroInputEvent input) => {read(part, '').strip()}"]
        out += ["    }", "}", ""]
    return "\n".join(out)


def code(text: str) -> str:
    """Text with `code` as the XML of a comment."""
    parts = text.replace("&", "&amp;").replace("<", "&lt;").split("`")
    return "".join(f"<c>{part}</c>" if i % 2 else part for i, part in enumerate(parts))


# a type of a Rust function: C#
IMPORTED = {
    "isize": "nint", "f64": "double", "f32": "float", "i32": "int", "u32": "uint", "i64": "long", "u64": "ulong", "bool": "bool",
    "FerroHandle": "ulong", "FerroStatus": "int", "c_void": "void", "u8": "byte", "u16": "char", "c_char": "byte",
    "InputEvent": "FerroInputEvent", "AtomicU32": "uint", "usize": "nuint", "Made": "FerroMade", "FerroAvaloniaApiTable": "FerroAvaloniaApiTableNative", "Bound": "nint",
    # What .NET has by its address only.
    "Binding": "void", "BindingPath": "void", "Link": "void", "FerroProperty": "void", "FerroObject": "void", "StyleBase": "void", "TypeInfo": "void", "ResourceReference": "void",
    "Form": "FerroObjectForm",
    # The structs with another name in C#.
    "FerroSignalTable": "FerroSignalTableNative", "FerroAvaloniaRing": "FerroAvaloniaRingNative", "FerroAvaloniaFramebuffer": "FerroAvaloniaFramebufferNative",
}


@functools.cache
def rust_sources() -> list:
    """The sources of the C ABI and of the library of this package."""
    return [path.read_text(encoding="utf-8") for folder in ("src/FerroUI.CApi", "bindings/avalonia/native/src") for path in sorted((ROOT / folder).glob("*.rs"))]


@functools.cache
def callbacks() -> dict:
    """The callback types by their names."""
    named = r"^(?:pub(?:\(crate\))? )?type (\w+) =\s+(?:Option<)?(unsafe extern \"C\" fn\([^;]*?)>?;"
    return {name: rust for source in rust_sources() for name, rust in re.findall(named, source, re.M)}


def imported(rust: str) -> str:
    """The C# type of a type of a Rust function: an array behind a pointer is a pointer to its first item."""
    rust = rust.strip()
    rust = re.sub(r"\w+: ", "", callbacks().get(rust, rust))
    if rust.startswith("unsafe extern") or rust.startswith("extern"):
        arguments, _, returned = rust[rust.index("(") + 1:].partition(")")
        types = [imported(argument) for argument in arguments.split(",") if argument.strip()]
        returned = imported(returned.strip()[2:]) if "->" in returned else "void"
        return f"delegate* unmanaged[Cdecl]<{', '.join(types + [returned])}>"
    pointer = re.match(r"\*(?:const|mut) (.*)", rust)
    if pointer:
        item = re.match(r"\[(\w+); \d+\]", pointer[1])
        return imported(item[1] if item else pointer[1]) + "*"
    # A type of a crate goes by its own name.
    rust = rust.rsplit("::", 1)[-1]
    return IMPORTED.get(rust, rust)


def name_of(text: str) -> str:
    return "@" + text if text in ("object", "lock", "event", "ref", "params", "string", "class", "out", "in", "namespace") else text


def documentation(text: str, prefix: str) -> list:
    """The documentation above a Rust item as a summary."""
    lines = [line.strip()[3:].strip() for line in text.splitlines()]
    lines = lines[:lines.index("# Safety")] if "# Safety" in lines else lines
    # Links of the documentation of Rust are words here.
    text = re.sub(r"\[?`([^`]*)`\]?(?:\(crate::[^)]*\))?", r"`\1`", " ".join(line for line in lines if line and not re.fullmatch(r"\[`[^`]*`\]: \S+", line)))
    lines = wrap("<summary>" + code(text) + "</summary>", prefix + "/// ")
    return lines


def with_spans(name: str, returned: str, rust: str, arguments: list, doc: list) -> list:
    """A function that takes memory and its length takes a span too, so that who calls it needs no pointer. No span at all is null, an
    empty one is not."""
    if not re.search(r"\*(?:const|mut) (?:i32|f64|u8|FerroHandle)\b", rust):
        return []
    taken, passed, pins, at = [], [], [], 0
    while at < len(arguments):
        kind, argument = arguments[at].rsplit(" ", 1)
        length = re.fullmatch(r"(int|long) (\w*(?:[cC]ount|[lL]ength|[cC]apacity))", arguments[at + 1]) if at + 1 < len(arguments) else None
        if kind in ("int*", "double*", "byte*", "ulong*") and length:
            # The lengths of several blocks that share one follow the last of them: those have no spans.
            is_read = re.search(rf"\b{snake(argument.lstrip('@'))}: \*const", rust)
            taken.append(f"{'ReadOnlySpan' if is_read else 'Span'}<{kind[:-1]}> {argument}")
            pins.append(f"fixed ({kind} __{argument.lstrip('@')} = &MemoryMarshal.GetReference({argument})) ")
            passed += [f"__{argument.lstrip('@')}", f"{argument}.Length"]
            at += 2
            continue
        if "*" in kind:
            return []
        taken.append(arguments[at].replace("[MarshalAs(UnmanagedType.U1)] ", ""))
        passed.append(argument)
        at += 1
    call = f"{'' if returned == 'void' else 'return '}{name}({', '.join(passed)});"
    return ["", *doc, f"    public static {returned} {name}({', '.join(taken)})", "    {", f"        {''.join(pins)}{call}", "    }"] if pins else []


def csharp_imports(table: dict) -> str:
    functions, structs = [], []
    item = r"((?:^ *///[^\n]*\n)+)(?:^ *#\[[^\n]*\n)*"
    for path, names in table["imports"].items():
        source = (ROOT / path).read_text(encoding="utf-8")
        for found in re.finditer(item + r"pub struct (\w+) \{\n(.*?)^\}", source, re.M | re.S):
            if "#[repr(C)]" not in found[0] or names and found[2] not in names:
                continue
            fields = re.findall(r"^ *pub (\w+): (.+),$", found[3], re.M)
            structs += documentation(found[1], "") + [f"public unsafe struct {imported(found[2])}", "{"]
            structs += [f"    public {imported(rust)} {pascal(field)};" for field, rust in fields] + ["}", ""]
        for found in re.finditer(item + r'pub (?:unsafe )?extern "C" fn (ferro_(?:avalonia_)?(\w+))\(((?:(?!^\}).)*?)\)(?: -> ([^{\n)]+))? \{', source, re.M | re.S):
            if names and found[2] not in names:
                continue
            arguments = []
            for argument in re.findall(r"(\w+): ((?:unsafe extern[^)]*\)(?: -> \w+)?|[^,()]+))", found[4]):
                kind = imported(argument[1])
                arguments.append(("[MarshalAs(UnmanagedType.U1)] " if kind == "bool" else "") + f"{kind} {name_of(camel(argument[0]))}")
            returned = imported(found[5] or "c_void")
            functions += [""] + documentation(found[1], "    ")
            functions.append(f'    [LibraryImport(FerroNative.LibraryName, EntryPoint = "{found[2]}")]')
            if found[3] in table["leaves"]:
                functions.append("    [SuppressGCTransition]")
            if returned == "bool":
                functions.append("    [return: MarshalAs(UnmanagedType.U1)]")
            functions.append(f"    public static partial {returned} {pascal(found[3])}({', '.join(arguments)});")
            functions += with_spans(pascal(found[3]), returned, found[4], arguments, documentation(found[1], "    "))
    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_avalonia_bridge.py from the Rust source. Do not edit by hand.",
        "#nullable enable",
        "#pragma warning disable CS1591",
        "using System;",
        "using System.Runtime.InteropServices;",
        "",
        "namespace FerroUI.Avalonia.Interop;",
        "",
        *structs,
        "/// <summary>What .NET calls of FerroUI beside the table of functions.</summary>",
        "public static unsafe partial class FerroImports",
        "{",
        *functions[1:],
        "}",
        "",
    ])


API_TABLE = ROOT / "bindings/avalonia/native/src/api_table.rs"
CSHARP_TABLE = ROOT / "bindings/avalonia/src/FerroUI.Avalonia.Interop/Generated/FerroApiTable.g.cs"
# What the table has by another name in C#; a callback is an address.
TABLE_TYPES = {"ManagedCallbacks": "FerroManagedCallbacks", "bool": "byte"}


def table_type(rust: str) -> str:
    rust = rust.strip()
    pointer = re.match(r"\*(?:const|mut) (.*)", rust)
    if pointer:
        # An array of weak handles is one of numbers in C#.
        return "nint*" if pointer[1] == "*mut c_void" else table_type(pointer[1]) + "*"
    return TABLE_TYPES.get(rust) or ("void*" if re.match(r"Ferro\w+Fn$", rust) else IMPORTED[rust])


def csharp_table(table: dict) -> str:
    """The table of functions, from the struct of Rust. A leaf calls nothing of .NET and takes no time worth a transition."""
    source = API_TABLE.read_text(encoding="utf-8")
    version = re.search(r"FERRO_AVALONIA_API_TABLE_VERSION: u32 = (\d+);", source)[1]
    source = source[source.index("pub struct FerroAvaloniaApiTable {"):]
    fields, leaves = [], set(table["leaves"])
    for name, arguments, returned in re.findall(r"^    pub (\w+): (?:unsafe )?extern \"C\" fn\((.*?)\)(?: -> ([^;]*?))?,$", source[:source.index("\n}\n")], re.M | re.S):
        types = [table_type(argument) for argument in arguments.split(",") if argument.strip()] + [table_type(returned or "c_void")]
        convention = "Cdecl, SuppressGCTransition" if name in leaves else "Cdecl"
        fields.append(f"    {'internal' if 'FerroManagedCallbacks*' in types else 'public'} delegate* unmanaged[{convention}]<{', '.join(types)}> {pascal(name)};")
    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_avalonia_bridge.py from the Rust source. Do not edit by hand.",
        "using System.Runtime.InteropServices;",
        "",
        "namespace FerroUI.Avalonia.Interop;",
        "",
        "/// <summary>The table of functions of the library (`FerroAvaloniaApiTable`).</summary>",
        "[StructLayout(LayoutKind.Sequential)]",
        "public unsafe struct FerroAvaloniaApiTableNative",
        "{",
        "    /// <summary>The version of the table this assembly is written for (`FERRO_AVALONIA_API_TABLE_VERSION`).</summary>",
        f"    internal const uint Expected = {version};",
        "    public uint Version;",
        "    public uint StructSize;",
        *fields,
        "}",
        "",
    ])


ITEM = r"((?:^ *///[^\n]*\n)+)(?:^ *#\[[^\n]*\n)*"


@functools.cache
def rust_functions() -> dict:
    """The functions of the C ABI by their names: their documentation, parameters and result."""
    declared = re.compile(ITEM + r'pub (?:unsafe )?extern "C" fn (ferro_\w+)\(([^)]*)\)(?: -> ([^{\n]+))? \{', re.M)
    return {found[2]: (found[1], found[3], (found[4] or "").strip()) for source in rust_sources() for found in declared.finditer(source)}


# the words of a constant that are written another way
WORDS = {"Macos": "MacOS", "Ios": "IOS", "Winui": "WinUI", "Progpu": "ProGPU", "Opengl": "OpenGL", "Direct2d": "Direct2D", "Fb": "Framebuffer"}


def constants(entry: dict) -> list:
    """The constants of an enumeration (`enums`) with their documentation and values."""
    kind = "u64" if entry.get("flags") else entry.get("type", "i32")
    source = "\n".join((ROOT / path).read_text(encoding="utf-8") for path in entry["of"])
    found = re.findall(rf"((?:^///[^\n]*\n)*)^(?:pub(?:\(crate\))? )?const {entry.get('prefix', '')}([A-Z]\w*): {kind} = ((?:1 << )?-?\d+);", source, re.M)
    return [(doc, "".join(WORDS.get(part, part) for part in (word.capitalize() for word in name.split("_"))), value.replace("1 <<", "1UL <<")) for doc, name, value in found]


GENERATED = ["// <auto-generated/>", "// Generated by scripts/generate_avalonia_bridge.py from the Rust source. Do not edit by hand.", "#nullable enable", "#pragma warning disable CS1591"]


def csharp_shared(table: dict) -> str:
    """The enumerations of the constants of Rust, the records of a frame in shared memory, and the functions FerroUI has the address of."""
    out = [*GENERATED, "using System;", "using System.Runtime.CompilerServices;", "using System.Runtime.InteropServices;", "", "namespace FerroUI.Avalonia.Interop;", ""]
    for entry in table["enums"]:
        members = constants(entry)
        out += [f"/// <summary>{code(entry['doc'])}</summary>", *(["[Flags]"] if entry.get("flags") else []), f"public enum {entry['name']}{' : ulong' if entry.get('flags') else ''}", "{"]
        if entry.get("flags"):
            out.append("    None = 0,")
        for doc, name, value in members:
            out += [*(documentation(doc, "    ") if doc else []), f"    {name} = {value},"]
        out += ["}", ""]
    return "\n".join([*out, *csharp_frames(), "", *csharp_entries(table)]) + "\n"


def csharp_frames() -> list:
    """The writer of the records of a frame that have no text: a function of the C ABI writes each to the memory of its thread, and .NET to its own."""
    source = FRAMES.read_text(encoding="utf-8")
    numbers = dict(re.findall(r"const (OP_\w+): u32 = (\d+);", source))
    out = ["public sealed unsafe partial class FerroSharedFrameBuffer", "{"]
    records = re.findall(ITEM + r'pub extern "C" fn ferro_frame_\w+\(([^)]*)\) -> FerroStatus \{\n    write_words\((OP_\w+), \[([^\]]*)\]\)\n\}', source, re.M)
    out += [f"    private const uint {pascal(name)} = {numbers[name]};" for name in [*(op for _, _, op, _ in records), "OP_TEXT16"]]
    for doc, rust, op, _ in records:
        arguments = re.findall(r"(\w+): (\w+)", rust)
        # 0 is no key, and no property.
        taken = ", ".join(f"{imported(kind)} {name_of(camel(name))}{' = 0' if name in ('key', 'value_property') else ''}" for name, kind in arguments)
        value = {"f64": "BitConverter.DoubleToInt64Bits({0})", "bool": "{0} ? 1 : 0"}
        out += ["", *documentation(doc, "    "), f"    public void {pascal(op[3:])}({taken})", "    {", f"        {'ref long words = ref ' if arguments else ''}Record({pascal(op)}, {len(arguments)});"]
        out += [f"        {f'Unsafe.Add(ref words, {at})' if at else 'words'} = {value.get(kind, '{0}').format(name_of(camel(name)))};" for at, (name, kind) in enumerate(arguments)] + ["    }"]
    return [*out, "}"]


def csharp_entries(table: dict) -> list:
    """The functions of .NET FerroUI has the address of (`entries`): each has the parameters of the Rust type of the callback, calls a method of its
    class with them, memory with its length as a span, and gives what that throws to `failed`. With `object` the method is one of the object whose weak
    handle comes first; with `answer` it returns nothing, and that is the answer."""
    out = []
    for entry in table["entries"]:
        rust = callbacks()[entry["type"]]
        arguments, _, returned = rust[rust.index("(") + 1:].partition(")")
        returned = imported(returned.strip()[2:]) if "->" in returned else "void"
        arguments = [(name_of(camel(name)), imported(kind)) for name, kind in re.findall(r"(\w+): ([^,]+)", arguments)]
        taken = ", ".join(f"{'byte' if kind == 'bool' else kind} {name}" for name, kind in arguments)
        passed, at = [], 1 if entry.get("object") else 0
        while at < len(arguments):
            name, kind = arguments[at]
            has_length = at + 1 < len(arguments) and re.fullmatch(r"\w*(?:count|length)", arguments[at + 1][0], re.I)
            as_type = entry.get("as", {}).get(name)
            passed.append(f"new ReadOnlySpan<{kind[:-1]}>({name}, (int){arguments[at + 1][0]})" if has_length else f"({as_type}){name}" if as_type else f"{name} != 0" if kind == "bool" else name)
            at += 2 if has_length else 1
        target = f"(GCHandle.FromIntPtr((nint){arguments[0][0]}).Target as {entry['object']})?." if entry.get("object") else ""
        call, answer = f"{target}{entry['calls']}({', '.join(passed)})", entry.get("answer", "0")
        gives = returned != "void" and "answer" not in entry
        out += [f"{'sealed ' if entry.get('object') else ''}unsafe partial class {entry['in']}", "{", "    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]",
                f"    private static {'byte' if returned == 'bool' else returned} {entry['name']}({taken})", "    {",
                f"        try {{ {'return ' if gives else ''}{call}{' ? (byte)1 : (byte)0' if gives and returned == 'bool' else ''}; }}",
                f"        catch (Exception e) {{ {entry.get('failed', 'FerroElementBridge.Failed')}(e); }}", *([] if returned == "void" else [f"        return {answer};"]), "    }", "}", ""]
    return out[:-1]


def csharp_backends(table: dict) -> str:
    """A method of the builder of an application for each platform and each renderer FerroUI has."""
    out = [*GENERATED, "using Avalonia;", "using FerroUI.Avalonia.Interop;", "", "namespace FerroUI.Avalonia.Backends;", "", "public static partial class FerroBackendAppBuilderExtensions", "{"]
    for entry in table["enums"]:
        if "backend" in entry:
            out += [f"    public static AppBuilder UseFerro{name}(this AppBuilder builder) => {entry['backend']}(builder, {entry['name']}.{name});" for _, name, _ in constants(entry) if name != "Auto"]
    return "\n".join([*out, "}", ""])


def csharp_places(entry: dict) -> list:
    """What an object of FerroUI has of a member, read where it is: a struct of Rust says where (`places`). What .NET wrote comes first, unless the
    member is `still` whatever that was."""
    source = (ROOT / next(path for path, names in entry["of"].items())).read_text(encoding="utf-8")
    struct = next(iter(entry["of"].values()))
    out = ["", *documentation(re.search(ITEM + rf"pub struct {struct} ", source, re.M)[1], ""), f"public static unsafe class {entry['in']}", "{", f"    private static readonly {struct} s_places = FerroImports.{struct}();", ""]
    for name, place, kind, *how in entry["members"]:
        at = f"(element + (nint)s_places.{pascal(place)})"
        value = f"(*(byte*){at} & s_places.{pascal(kind[4:])}) != 0" if kind.startswith("bit ") else f"*({kind}*){at}"
        first = "" if "still" in how else "FerroChanges.TakeIfPending(); "
        out += ["    [MethodImpl(MethodImplOptions.AggressiveInlining)]", f"    public static {'bool' if kind.startswith('bit ') else kind} {name}(nint element) {{ {first}return {value}; }}"]
    return [*out, "}"]


def wrapped(table: list, static: str = "static ") -> list:
    """Calls of FerroUI as members in C#, of the table or of `FerroImports`: a wrapper that may run code of .NET waits for what that throws. After the
    name of the call: `plain`, it runs none; `reads`, nor does it, but what .NET wrote comes first; `start`, FerroUI is started first; `ignore`, its
    status says nothing; `did`, the status is whether it did it; `number`, a result below 0 is a failure; `pair`, it writes two numbers; `value`, it
    writes what it is asked for, nothing where there is none; `as X`, the result is one of the enumeration `X`; `of x`, the object of .NET has the handle `x`."""
    functions = dict(re.findall(r"^    (\w+): (ferro_\w+),$", API_TABLE.read_text(encoding="utf-8"), re.M))
    out = []
    for name, call, *how in table:
        text, rust, returned = rust_functions()[functions.get(call) or f"ferro_avalonia_{call}"]
        arguments = [(camel(one), " ".join(kind.split())) for one, kind in re.findall(r"(\w+): ([^,]+)", rust)]
        taken, given, pins, value_type, is_text = [], [], [], None, False
        own = next((step[3:] for step in how if step.startswith("of ")), None)
        while arguments:
            one, kind = arguments.pop(0)
            if one == own:
                given.append("Handle")
                continue
            if "value" in how and not arguments:
                value_type = imported(kind)[:-1]
                given.append("&value")
                continue
            has_length = arguments and arguments[0][1] in ("i64", "i32") and re.fullmatch(r"\w*(?:[lL]ength|[cC]ount|units|capacity)", arguments[0][0])
            if kind == "*mut f64" and "pair" in how:
                value_type = "(double X, double Y)"
                given.append("pair")
            elif kind in ("*mut f64", "*mut FerroHandle"):
                item = imported(kind)[:-1]
                taken.append(f"Span<{item}> {name_of(one)}")
                pins.append(f"fixed ({item}* __{one} = {name_of(one)}) ")
                given.append(f"__{one}")
            elif kind == "*mut c_char" and has_length:
                # The text it writes, and where its length goes.
                arguments = arguments[2:]
                is_text = True
                given += ["text.Room", "text.Size", "text.Length"]
            elif kind in ("*const c_char", "*const u8") and has_length:
                length = arguments.pop(0)
                taken.append(f"string? {one}")
                pins.append(f"fixed (byte* __{one} = {one} is null ? default : FerroBound.Utf8({one}, stackalloc byte[256], out __{length[0]})) ")
                given += [f"__{one}", f"{'(int)' if length[1] == 'i32' else ''}__{length[0]}"]
                how = [*how, f"long __{length[0]} = 0;"]
            elif kind == "*const u16" and has_length:
                arguments.pop(0)
                taken.append(f"string? {one}")
                pins.append(f'fixed (char* __{one} = {one} ?? "") ')
                given += [f"__{one}", f"{one}?.Length ?? 0"]
            elif kind in ("*const FerroHandle", "*const i32", "*const i64") and has_length:
                item = imported(kind)[:-1]
                arguments.pop(0)
                taken.append(f"ReadOnlySpan<{item}> {one}")
                pins.append(f"fixed ({item}* __{one} = {one}) ")
                given += [f"__{one}", f"{one}.Length"]
            else:
                taken.append(f"{'int' if kind == 'u32' else imported(kind)} {name_of(one)}")
                given.append(f"{name_of(one)} ? (byte)1 : (byte)0" if kind == "bool" and call in functions else f"(uint){name_of(one)}" if kind == "u32" else name_of(one))
        value = f"{'FerroNative.Api->' if call in functions else 'FerroImports.'}{pascal(call)}({', '.join(given)})"
        kind, body = {
            "bool": ("bool", f"return {value}{' != 0' if call in functions else ''};"), "*mut c_void": ("IFerroElement?", f"return FerroElementBridge.Of({value});"), "": ("void", f"{value};"),
            "i64": ("long", f"return {value};"), "f64": ("double", f"return {value};"), "FerroHandle": ("ulong", f"return {value};"),
        }.get(returned, ("bool", f"return {value} >= 0;") if "did" in how else ("void", f"{value};" if "ignore" in how else f"FerroNative.Check({value});"))
        if kind_of := next((step[3:] for step in how if step.startswith("as ")), None):
            kind, body = kind_of, f"return ({kind_of}){value};"
        if "number" in how:
            body = f"long number = {value}; if (number < 0) FerroNative.Check((int)number); return number;"
        before = (["FerroNative.EnsureUiInitialized();"] if "start" in how else []) + (["FerroChanges.TakeIfPending();"] if "reads" in how else [])
        before += [step for step in how if step.endswith(";")]
        if "value" in how:
            kind, before, body = value_type, [*before, f"{value_type} value = default;"], body + " return value;"
        elif value_type:
            kind, before, body = value_type, [*before, "double* pair = stackalloc double[2];"], body + " return (pair[0], pair[1]);"
        if is_text:
            before += ["byte* room = stackalloc byte[256];", "var text = new FerroBound.Text(room, 256);", "int status;"]
            kind, body = "string", f"do status = {value}; while (text.Grow(status)); return status == 0 ? text.Take() : string.Empty;"
        if pins:
            body = "".join(pins) + (f"{{ {body} }}" if value_type else body)
        out += documentation(text, "    ")
        if "plain" in how and not before:
            out += [f"    public {static}{kind} {name}({', '.join(taken)}) {{ {body} }}", ""]
            continue
        inside = [f"        {body}"] if "plain" in how or "reads" in how else ["        FerroElementBridge.Enter();", f"        try {{ {body} }}", "        finally { FerroElementBridge.Leave(); }"]
        out += [f"    public {static}{kind} {name}({', '.join(taken)})", "    {", *(f"        {step}" for step in before), *inside, "    }", ""]
    return out


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 if a file is stale")
    check = parser.parse_args().check
    table = json.loads(TABLE.read_text())
    calls = [Call(entry) for entry in table["calls"]]
    stale = 0
    for path, text in ((RUST, rust(table, calls)), (CSHARP, csharp(table, calls)),
                       (CSHARP_SHARED, csharp_shared(table)), (CSHARP_BACKENDS, csharp_backends(table)),
                       (RUST_EVENTS, rust_events(table)), (CSHARP_EVENTS, csharp_events(table)),
                       (CSHARP_MEMBERS, csharp_members(table)), (CSHARP_CALLS, csharp_calls(calls)), (CSHARP_IMPORTS, csharp_imports(table)),
                       (CSHARP_ARGUMENTS, csharp_arguments(table, "Avalonia.Base")),
                       (CSHARP_CONTROL_ARGUMENTS, csharp_arguments(table, "Avalonia.Controls")), (CSHARP_TABLE, csharp_table(table))):
        if path.exists() and path.read_text() == text:
            continue
        stale += 1
        if check:
            print(f"{path.relative_to(ROOT)} is stale: run python3 scripts/generate_avalonia_bridge.py", file=sys.stderr)
        else:
            path.parent.mkdir(exist_ok=True)
            path.write_text(text)
            print(f"{path.relative_to(ROOT)} written")
    return 1 if check and stale else 0


if __name__ == "__main__":
    sys.exit(main())
