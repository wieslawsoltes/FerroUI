#!/usr/bin/env python3
"""The calls between FerroUI and the .NET objects of `FerroUI.DotNet`, written on both sides from one
table (`bindings/dotnet/bridge.json`): the struct of function pointers, its empty form for the tests and
the hooks in Rust (`managed_calls.rs`); the same struct, the receivers and the interface of an element in
C# (`FerroManagedCalls.g.cs`); and the events of the input: what they carry, the slots that call an
override, the listeners that call the handlers (`managed_events.rs`, `InputEvents.g.cs`).

What .NET knows of FerroUI is declared from the Rust source itself: the functions and structs of the files in
`imports` (`FerroImports.g.cs`), the constants of `enums` and the records of a frame (`FerroShared.g.cs`), and
the functions of .NET FerroUI gets the address of, by the Rust type of the callback (`entries`). Calls that need
no more than what comes before and after every call are members of a class (`wrappers`, `parts`), and what the
layout knows is read where a struct of Rust says it is (`places`). Where the library itself may be is in the table
too (`library`), and what a culture of .NET is sent as follows from the order in which Rust reads it. What .NET does itself in
shared memory is written in Rust once, and here in C# (`dotnet_shared_code.py`). All that is in one number (`layout`), which both sides have and
compare when the library is loaded.

The two sides agree on nothing but the order and the types of the pointers, which no compiler checks, so
neither is written by hand. A receiver catches what the object throws: nothing unwinds through FerroUI.

    python3 scripts/generate_dotnet_bridge.py            # writes the files
    python3 scripts/generate_dotnet_bridge.py --check    # exit 1 if one is stale
"""

import argparse
import collections
import fnmatch
import functools
import json
import re
import sys

from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import dotnet_shared_code

from check_dotnet_boundary import number_of

ROOT = Path(__file__).resolve().parent.parent
TABLE = ROOT / "bindings/dotnet/bridge.json"
RUST = ROOT / "bindings/dotnet/native/src/managed_calls.rs"
RUST_CELLS = ROOT / "bindings/dotnet/native/src/cells.rs"
CSHARP = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Interop/Generated/FerroManagedCalls.g.cs"
CSHARP_SHARED = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Interop/Generated/FerroShared.g.cs"
PACKAGES = ROOT / "bindings/dotnet/Directory.Build.props"
SHARED_CODE = ROOT / "bindings/dotnet/native/src/shared.rs"
CSHARP_SHARED_CODE = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Interop/Generated/FerroSharedCode.g.cs"
CSHARP_BACKENDS = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Backends/Generated/FerroBackendExtensions.g.cs"
FRAMES = ROOT / "src/FerroUI.CApi/frame.rs"
RUST_OPTIONS = ROOT / "bindings/dotnet/native/src/given_options.rs"
RUST_EVENTS = ROOT / "bindings/dotnet/native/src/managed_events.rs"
# With the hand-written files: the generator of the API leaves out what it finds there.
CSHARP_EVENTS = ROOT / "bindings/dotnet/src/FerroUI.Base/Runtime/InputEvents.g.cs"
CSHARP_ARGUMENTS = ROOT / "bindings/dotnet/src/FerroUI.Base/Runtime/InputArguments.g.cs"
CSHARP_CONTROL_ARGUMENTS = ROOT / "bindings/dotnet/src/FerroUI.Controls/Runtime/InputArguments.g.cs"
CSHARP_IMPORTS = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Interop/Generated/FerroImports.g.cs"
CSHARP_CELLS = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Interop/Generated/FerroCells.g.cs"
CSHARP_MEMBERS = ROOT / "bindings/dotnet/src/FerroUI.Controls/Runtime/ElementMembers.g.cs"
CSHARP_SOURCES = ROOT / "bindings/dotnet/src"
CSHARP_CALLS = ROOT / "bindings/dotnet/src/FerroUI.Base/Runtime/ElementCalls.g.cs"
CSHARP_CHANGED = "bindings/dotnet/src/{0}/Runtime/Changed.g.cs"
DRAWING = ROOT / "bindings/dotnet/native/src/drawing.rs"
FIGURES = ROOT / "bindings/dotnet/native/src/managed_media.rs"
CSHARP_RECEIVERS = ROOT / "bindings/dotnet/src/FerroUI.Base/Runtime/Receivers.g.cs"
CSHARP_DRAWING = ROOT / "bindings/dotnet/src/FerroUI.Base/Runtime/DrawingCalls.g.cs"
CSHARP_CONTROL_RECEIVERS = ROOT / "bindings/dotnet/src/FerroUI.Controls/Runtime/Receivers.g.cs"
CSHARP_CONTROL_ANSWERS = ROOT / "bindings/dotnet/src/FerroUI.Controls/Runtime/Answers.g.cs"
CSHARP_LISTS = ROOT / "bindings/dotnet/src/FerroUI.Controls/Runtime/Lists.g.cs"

# type: Rust, C# pointer, C# parameter of the interface, how a receiver passes it on
TYPES = {
    "f64": ("f64", "double", "double", "{0}"),
    "i32": ("i32", "int", "int", "{0}"),
    "i64": ("i64", "long", "long", "{0}"),
    "bool": ("bool", "byte", "bool", "{0} != 0"),
    "rect": ("*const f64", "FerroRect*", "in FerroRect", "in *{0}"),
    "handle": ("FerroHandle", "ulong", "ulong", "{0}"),
    "element": ("FerroHandle", "ulong", "Visual?", "ElementOf({0}) as Visual"),
    "object": ("*mut c_void", "void*", "object?", "ObjectOf({0})"),
    "out f64": ("*mut f64", "double*", "out double", "out *{0}"),
    "out i64": ("*mut i64", "long*", "out long", "out *{0}"),
    "in_out f64": ("*mut f64", "double*", "FerroRoom<double>", "new FerroRoom<double>({0}, 4)"),
    "input": ("*mut InputEvent", "FerroInputEvent*", "ref FerroInputEvent", "ref *{0}"),
    "form": ("*mut crate::managed_object::Form", "FerroObjectForm*", "ref FerroObjectForm", "ref *{0}"),
    "memory": ("*const c_void", "void*", "nint", "(nint){0}"),
}
# Memory with its length, `ints(count)`: Rust, C# pointer, C# (`FerroRoom`). A length that is an argument itself crosses beside it only.
SPANS = {
    "out u8": ("*mut u8", "byte*", "FerroRoom<byte>"),
    "handles": ("*const FerroHandle", "ulong*", "FerroRoom<ulong>"),
    "objects": ("*const c_void", "void*", "FerroRoom<nint>"),
    "ints": ("*const i32", "int*", "FerroRoom<int>"),
    "utf8": ("*const u8", "byte*", "FerroRoom<byte>"),
}
# type of a field of the input event: Rust, C#
FIELDS = {
    "i32": ("i32", "int"), "u32": ("u32", "uint"), "i64": ("i64", "long"), "u64": ("u64", "ulong"), "f64": ("f64", "double"),
    "f64*4": ("[f64; 4]", "FerroRect"), "data": ("*mut c_void", "nint"), "text": ("*const u8", "nint"),
    "properties": ("FerroBasePointerPointProperties", "FerroBasePointerPointProperties"), "form": ("crate::managed_object::Form", "FerroObjectForm"),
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
        # The source of the functions that may answer with it.
        self.answers = entry.get("answers")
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

    def member(self) -> str:
        args = ", ".join(f"{kind[2]} {camel(name)}" for name, kind in self.told)
        return f"Element{pascal(self.name)}({args})"

    def of_object(self) -> list:
        """The member of every object of .NET, for its class to override, or what it does where that is the same for all."""
        returns = RETURNS[self.returns][3]
        outs = "".join(f"{camel(name)} = default; " for name, kind in self.told if kind[2].startswith("out "))
        body = f"=> {self.does};" if self.does else "{ " + outs + ("" if returns == "void" else "return default; ") + "}"
        return [f"        /// <summary>{code(self.doc)}</summary>", f"        internal {'' if self.does else 'virtual '}{returns} {self.member()} {body}", ""]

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
    out = ["//! The calls FerroUI makes into .NET. Generated by `scripts/generate_dotnet_bridge.py` from",
           "//! `bindings/dotnet/bridge.json`: do not edit.", "",
           "use crate::managed_events::InputEvent;", "use ferroui_capi::{FerroHandle, FerroStatus};",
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
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>",
           "#nullable enable", "using System;", "using System.Runtime.CompilerServices;", "using System.Runtime.InteropServices;", "",
           "namespace FerroUI.DotNet.Interop;", "",
           "/// <summary>The members of an element .NET takes part in: the slots of its virtual table that call it.</summary>",
           "[Flags]", "public enum FerroHooks : uint", "{", "    None = 0,"]
    for bit, (name, doc) in enumerate(table["hooks"]):
        out += [f"    /// <summary>{code(doc)}</summary>", f"    {name} = 1 << {bit},"]
    out += ["}"]
    out += ["", "/// <summary>The events of the input .NET takes part in.</summary>", "public enum FerroInput", "{"]
    out += [f"    {pascal(event['name'])}," for event in table["events"]]
    out += ["}", "", "/// <summary>What an event of the input carries.</summary>", "[StructLayout(LayoutKind.Sequential)]",
            "public struct FerroInputEvent", "{"]
    for name, kind, doc in table["input_event"]:
        out += [f"    /// <summary>{code(doc)}</summary>", f"    public {FIELDS[kind][1]} {pascal(name)};"]
    out += ["}", "", "/// <summary>What FerroUI calls of .NET (`ManagedCallbacks`).</summary>",
            "[StructLayout(LayoutKind.Sequential)]", "public unsafe struct FerroManagedCallbacks", "{"]
    out += [f"    public {call.pointer()} {pascal(call.name)};" for call in calls]
    out += ["}", "", "public static unsafe partial class FerroElementBridge", "{",
            "    /// <summary>Gives FerroUI what it calls of .NET, before the first object.</summary>", "    internal static void Register()", "    {",
            "        var calls = new FerroManagedCallbacks", "        {"]
    out += [f"            {pascal(call.name)} = &On{pascal(call.name)}," for call in calls if call.to]
    out += ["        };", "        Elements(&calls);", "        FerroNative.Check(FerroNative.Api->ManagedCallbacks(&calls));", "    }", "",
            "    /// <summary>Adds what is called of an element: the assembly that has their class sets it before its first object. FerroUI gets none until then.</summary>",
            "    public static delegate*<FerroManagedCallbacks*, void> Elements;", "", "    public static object? ObjectOf(void* data) => data != null ? GCHandle.FromIntPtr((nint)data).Target : null;", ""]
    for call in calls:
        if call.to:
            out += call.receiver()
    out += wrapped(table["wrappers"], model=table)
    out[-1] = "}"
    for entry in table["parts"]:
        if "package" not in entry:
            out += ["", f"unsafe partial {entry.get('kind', 'class')} {entry['in']}", "{", *wrapped(entry["calls"], "" if entry.get("objects") else "static ", entry, table)]
            out[-1] = "}"
    for entry in table["places"]:
        out += csharp_places(entry)
    return "\n".join(out) + "\n"


def answers_of(call: Call) -> list:
    """What takes the status of a function of FerroUI that may answer with this call instead of making it (`answers`, which has the source): the numbers
    there is room for, and the member that is called when they are there. The first of them has the third argument, with the second in its upper half."""
    source = (ROOT / call.answers).read_text(encoding="utf-8")
    room = sum(map(int, re.search(r"const TOLD_NUMBERS: usize = ([\d +]+);", source)[1].split("+")))
    return ["        /// <summary>The numbers there is room for in what FerroUI answers with, where it need not call.</summary>", f"        internal const int ToldNumbers = {room};", "",
            f"        /// <summary>Takes the status of a write: what waits in <paramref name=\"told\"/> is heard as <see cref=\"Element{pascal(call.name)}\"/>, and what went wrong is thrown.</summary>",
            "        [MethodImpl(MethodImplOptions.AggressiveInlining)]", "        internal unsafe void Answered(FerroProperty property, int status, ulong* told)", "        {",
            "            if (status != 0) Hear(property, status, told);", "        }", "", "        [MethodImpl(MethodImplOptions.NoInlining)]",
            "        private unsafe void Hear(FerroProperty property, int status, ulong* told)", "        {",
            f"            if (status == (int)FerroStatus.Told) Element{pascal(call.name)}(property.Id, (int)(*told >> 32), (int)*told, (nint)(told + 1));",
            "            else FerroNative.Check(status);", "        }", ""]


def csharp_calls(calls: list) -> str:
    """What FerroUI calls of an object: members of all objects of .NET, and the functions that call them. Those are beside the class, so that a call
    is one of a virtual member, with no look for an interface."""
    calls = [call for call in calls if call.is_member]
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "using System;", "using System.Runtime.CompilerServices;",
           "using System.Runtime.InteropServices;", "using FerroUI.Data;", "using FerroUI.DotNet.Interop;", "using static FerroUI.DotNet.Interop.FerroElementBridge;", "", "namespace FerroUI", "{",
           "    /// <summary>Memory of FerroUI for as long as a call: a span, for a member another class may override that is made as the program runs, which can have none.</summary>",
           "    internal readonly unsafe struct FerroRoom<T>(void* at, int length) where T : unmanaged", "    {",
           "        public ref T this[int index] => ref Span[index];",
           "        public static implicit operator Span<T>(FerroRoom<T> room) => room.Span;", "        public static implicit operator ReadOnlySpan<T>(FerroRoom<T> room) => room.Span;",
           "        private Span<T> Span => new(at, length);", "    }", "",
           "    public unsafe partial class FerroObject", "    {"]
    for call in calls:
        out += call.of_object()
        if call.answers:
            out += answers_of(call)
    out[-1] = "    }"
    received = [call for call in calls if not call.to]
    out += ["", "    /// <summary>The functions FerroUI calls for an object of .NET: the data is the weak handle it got with the object.</summary>",
            "    internal static unsafe class ElementReceivers", "    {",
            "        /// <summary>Before the first object of .NET, and before anything else here that has FerroUI begin: FerroUI gets the functions with its thread, of which the dispatcher hears then.</summary>",
            "        static ElementReceivers()", "        {", "            Elements = &Fill;", "            FerroNative.WhenStarted(Threading.Dispatcher.UseFerro);", "        }", "",
            "        /// <summary>FerroUI has the functions of the class from now on.</summary>", "        internal static void Start() { }", "",
            "        private static void Fill(FerroManagedCallbacks* calls)", "        {",
            *(f"            calls->{pascal(call.name)} = &On{pascal(call.name)};" for call in received), "        }", "",
            "        private static FerroObject? Of(void* data) => Unsafe.As<FerroObject?>(ObjectOf(data));", ""]
    for call in received:
        out += [f"    {line}" if line else line for line in call.receiver()]
    out[-1] = "    }"
    return "\n".join([*out, "}", ""])


def csharp_changed(classes: dict, raised: dict) -> str:
    """What a class of .NET tells of its properties when FerroUI changed one (`changed`), by the full name of the class and the property:
    `OnX` is a member that takes the value before and the new one, `OnX Args` one that takes arguments made of the two, as `RaiseEvent` does,
    and `X Args` an event with such arguments. A third word is the member of the values that makes them what the arguments take. `Args:Event`
    are the arguments of a routed event, which take the two as lists of what is there where the third word is `items`, and take them before the event where it is
    `first`. `=Y` gives another property the new value. `X()` and `X(EventArgs)` are members without the values that a class of an application may override: it has
    every change told then. An event such a member raises (`raised`) is there without the class, too. A member that is written with what it takes, as
    `OnX(change)` or `OnX(now)`, is the class's own and gets that; one with other types, as `OnX(Decimal,Decimal)` or `OnX(FerroPropertyChangedEventArgs)`,
    may be overridden as well, and takes the two values or the change; `sender:OnX Args` takes the object before them; `X:Kind` takes the member of the enumeration `Kind` with the name of the property, and the new value.
    `+= X` has the member `X` hear the changes of the collection that is the value, and `+=` alone sends FerroUI, which has a copy of it, the collection again."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "#pragma warning disable CS8604", "using System;", "using FerroUI;", ""]
    for full, properties in classes.items():
        space, name = full.rsplit(".", 1)
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {"]
        called = {owned: entry for owned, entry in properties.items() if re.fullmatch(r"\w+\((?:[A-Z][\w,?.]*)?\)", str(entry))}
        if called:
            out += ["        internal override bool OverridesMemberFor(FerroProperty property) => base.OverridesMemberFor(property)",
                    *(f"            || property == {owned}Property && {overridden(entry)}" for owned, entry in called.items())]
            out[-1] += ";"
            out += [f"        private protected override void OnChangedForHearers(FerroProperty property) {{ if (property == {owned}Property) _extra?.{raised[name][member].split()[0]}?.Invoke(this, EventArgs.Empty); }}"
                    for owned, member in ((owned, entry.partition("(")[0]) for owned, entry in called.items()) if member in raised.get(name, {})]
        out += ["        private protected override void OnOwnPropertyChanged(FerroPropertyChangedEventArgs change)", "        {", "            base.OnOwnPropertyChanged(change);"]
        for owned, entry in called.items():
            member, _, types = entry.removesuffix(")").partition("(")
            taken = {"": "", "EventArgs": "EventArgs.Empty", "FerroPropertyChangedEventArgs": "change"}.get(types)
            values = f"{{ var (before, now) = change.ValuesOf({owned}Property); {member}(before, now); }}"
            out.append(f"            if (change.Property == {owned}Property) {values if taken is None else f'{member}({taken});'}")
        for owned, entries in ((owned, entries) for owned, entries in properties.items() if owned not in called):
            entries = [entries] if isinstance(entries, str) else entries
            out += [f"            if (change.Property == {owned}Property)", "            {"]
            if not all(entry.endswith(")") and "now" not in entry and "before" not in entry for entry in entries):
                out.append(f"                var (before, now) = change.ValuesOf({owned}Property);")
            for entry in entries:
                if entry.startswith("+="):
                    heard = entry[2:].strip() or f"Send{owned}"
                    out += [f"                if (before is System.Collections.Specialized.INotifyCollectionChanged old) old.CollectionChanged -= {heard};",
                            f"                if (now is System.Collections.Specialized.INotifyCollectionChanged from) from.CollectionChanged += {heard};"]
                    continue
                if entry.endswith(")"):
                    out.append(f"                {entry};")
                    continue
                if ":" in entry and " " not in entry:
                    out.append(f"                {entry.replace(':', '(')}.{owned}, now);")
                    continue
                member, arguments, turned = (entry.split() + ["", ""])[:3]
                sender, member = ("this, ", member.removeprefix("sender:")) if member.startswith("sender:") else ("", member)
                if member.startswith("="):
                    out.append(f"                SetCurrentValue({member[1:]}Property, now);")
                    continue
                arguments, _, routed = arguments.partition(":")
                values = ", ".join(f"{value} is {{ }} {value}Item ? new[] {{ {value}Item }} : []" if turned == "items" else value + (f".{turned}()" if turned not in ("", "first") else "") for value in ("before", "now"))
                taken = (values, routed) if turned == "first" else (routed, values if turned or not routed else "")
                given = f"new {arguments}({', '.join(filter(None, taken))})" if arguments else values
                out.append(f"                {member}({sender}{given});" if member.startswith(("On", "Raise")) else f"                {member}?.Invoke(this, {given});")
            out.append("            }")
        out.append("        }")
        out += [f"        private void Send{owned}(object? now, System.Collections.Specialized.NotifyCollectionChangedEventArgs e) => SyncPropertyToFerro({owned}Property, null, now);"
                for owned, entry in properties.items() if entry == "+="]
        out += ["    }", "}", ""]
    return "\n".join(out)


def csharp_navigates(classes: dict) -> list:
    """The ways a control navigates (`navigates`), in the order `ferro_dotnet_page_go` numbers them: each with the transition of the control and
    with one that is given. `page` is one that takes a page, `parameter` one that also takes what the page gets, `result` one that gives a page.
    One that `waits` is no task: it takes the pages it names."""
    out = []
    for full, ways in classes.items():
        space, name = full.rsplit(".", 1)
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {",
                "        private static Page Given(Page page, [System.Runtime.CompilerServices.CallerArgumentExpression(nameof(page))] string? name = null) => page ?? throw new System.ArgumentNullException(name);"]
        for number, (way, words) in enumerate(ways.items()):
            if "waits" in words:
                taken = words.split()[:-1]
                out.append(f"        public void {way}({', '.join('Page ' + one for one in taken)}) => Go({number}, {', '.join(f'Given({one})' for one in taken)}).GetAwaiter().GetResult();")
                continue
            page, given = ("Page page", ", Given(page)") if "page" in words else ("", "")
            head = f"        public System.Threading.Tasks.Task{'<Page?>' if 'result' in words else ''} {way}Async("
            transition = "FerroUI.Animation.IPageTransition? transition"
            out += [f"{head}{page}) => Go({number}{given});", f"{head}{', '.join(filter(None, (page, transition)))}) => Go({number}{given or ', null'}, null, true, transition);"]
            if "parameter" in words:
                out.append(f"{head}{page}, {transition}, object? parameter) => Go({number}{given}, null, true, transition, parameter);")
        out += ["    }", "}", ""]
    return out


SPREAD = {"Size": ("Width", "Height"), "Vector": ("X", "Y")}


def asked_call(returned: str, method: str, *types: str) -> str:
    """A method FerroUI asks for: its arguments are the numbers that were given and the element, which one that needs it is not called without."""
    given, at, needs = [], 0, ""
    for one in types:
        if one.rstrip("?") == "Control":
            given.append("target as Control" if one.endswith("?") else "element")
            needs = needs if one.endswith("?") else "target is Control element && "
        elif one.endswith("?"):
            given.append(f"target as {one[:-1]}")
        elif one == "bool":
            given.append(f"values[{at}] != 0")
            at += 1
        elif one == "Rect":
            given.append(f"new Rect({', '.join(f'values[{at + part}]' for part in range(4))})")
            at += 4
        else:
            given.append(f"({one})(int)values[{at}]")
            at += 1
    call = f"asked.{method}({', '.join(given)})"
    if returned == "index":
        return f"{needs.removesuffix(' && ')} ? {call} + 1 : 0"
    return f"{needs}{call} ? 1 : 0" if returned == "is" else f"(long)(({call} as Visual)?.FerroHandle ?? 0)"


def csharp_asked(asked: dict) -> list:
    """The members of an interface FerroUI asks an object of .NET for (`asked`), by the numbers the Rust side has for them: what is read has its
    type, `set` one that is written, `flags` some that are one answer, `at` an entry of a list, `raise` a method that raises an event, `hears` the event
    itself as long as the first value says so, `is` a method that answers yes or no, `do` one that answers nothing, `element` one that gives an element, `index` one that gives an index
    (one more than it is), `each` one that gives several elements and `change` one that is told the change of the items. Another object than the element
    is asked `of` a member of it, and with `numbers` for two of them."""
    out = []
    for full, ask in asked.items():
        space, name = full.rsplit(".", 1)
        numbers, member, heard = ask.get("numbers"), ask["member"], []
        head = f"int {member}(int member, int first, int last)" if numbers else f"long {member}(int member, FerroRoom<double> values, Visual? target)"
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {",
                f"        internal override {head}", "        {",
                *(["            System.ReadOnlySpan<int> values = [first, last];"] if numbers else []), f"            if ({ask.get('of', 'this')} is not {ask['interface']} asked) return 0;", "            switch (member)", "            {"]
        for number, entry in enumerate(ask["members"]):
            kind, *words = entry.split()
            if kind == "flags":
                line = f"return {' | '.join(f'(asked.{word} ? {1 << bit} : 0)' for bit, word in enumerate(words))};"
            elif kind == "set":
                line = f"asked.{words[0]} = {'values[0] != 0' if words[1] == 'bool' else 'values[0]' if words[1] == 'int' else f'new {words[1]}(values[0], values[1])'}; return 1;"
            elif kind == "do":
                line = f"asked.{words[0]}({', '.join(f'({one})values[{at}]' for at, one in enumerate(words[1:]))}); return 1;"
            elif kind in ("int", "at"):
                line = f"return asked.{words[0]}{'[values[0]]' if kind == 'at' else ''};"
            elif kind == "raise":
                line = f"asked.{words[0]}(System.EventArgs.Empty); return 1;"
            elif kind == "hears":
                line = f"if (values[0] != 0) asked.{words[0]} += Told{words[0]}; else asked.{words[0]} -= Told{words[0]}; return 1;"
                heard += ["", f"        private void Told{words[0]}(object? sender, System.EventArgs e) => FerroElementBridge.{words[1]}(FerroHandle);"]
            elif kind == "bool":
                line = f"return asked.{words[0]} ? 1 : 0;"
            elif kind == "each":
                line = f"if (asked.{words[0]}() is not {{ }} all) return 0; FerroImports.PanelGive([.. System.Linq.Enumerable.Select(all, static one => one.FerroHandle)]); return 1;"
            elif kind == "change":
                line = f"asked.{words[0]}(asked.Items, asked.ItemsControl?.Change ?? FerroUI.Collections.EventArgsCache.ResetCollectionChanged); return 1;"
            elif kind in SPREAD:
                line = f"(values[0], values[1]) = ({', '.join(f'asked.{words[0]}.{part}' for part in SPREAD[kind])}); return 1;"
            else:
                line = f"return {asked_call(kind, *words)};"
            out.append(f"                case {number}: {line}")
        out += ["                default: return 0;", "            }", "        }", *heard, "    }", "}", ""]
    return out


def called_line(call: "Call", entry: str) -> str:
    """What one entry of `called` does, as statements."""
    entry, _, answer = entry.partition(" > ")
    member, *words = entry.split()
    kinds, needs, given, made, asked = dict(call.told), [], [], "", ""
    for word in words:
        if word.endswith("EventArgs"):
            made = word
            continue
        turned, _, names = word.rpartition(":")
        values = [camel(name) for name in names.split(",")]
        if turned in ("item", "first"):
            one = f"{values[0]}[0]" if kinds[names][2] == "FerroRoom<int>" else values[0]
            given.append(f"ItemAt({one})" if turned == "item" else one)
        elif turned == "string":
            given.append(f"System.Text.Encoding.UTF8.GetString({values[0]})")
        elif turned.endswith("Exception"):
            given.append(f"new {turned}({'null, ' if 'OutOfRange' in turned else ''}System.Text.Encoding.UTF8.GetString({values[0]}))")
        elif turned == "this":
            given.append(names)
        elif turned == "out":
            given.append(f"out var {values[0]}There")
            asked = f"{values[0]} = FerroElementBridge.TemplateId({values[0]}There); "
        elif kinds.get(names) is TYPES["memory"] and turned.endswith("?"):
            given.append(f"At({values[0]}) as {turned[:-1]}")
        elif kinds.get(names) is TYPES["memory"]:
            needs.append(f"At({values[0]}) is not {turned} {values[0]}There")
            given.append(f"{values[0]}There")
        else:
            given.append(f"new {turned}({', '.join(values)})" if len(values) > 1 else f"({turned}){values[0]}" if turned else values[0])
    returned = RETURNS[call.returns][3]
    is_said = answer in ("false", "true", "0")
    before = f"if ({' || '.join(needs)}) return{'' if returned == 'void' else ' default'}; " if needs else ""
    if made:
        made = f"new {made}({', '.join(given)})"
        if not is_said and returned != "void":
            before, made = f"{before}var args = {made}; ", "args"
        # An event has the object that raises it as well.
        given = ["this", made] if member.endswith("?") else [made]
    said = f"{member}.Invoke({', '.join(given)})" if member.endswith("?") else f"{member}({', '.join(given)})"
    if returned == "void":
        return f"{before}{said};"
    if is_said:
        return f"{before}{said}; return {answer};"
    if answer.startswith("throw "):
        thrown, when = answer.removeprefix("throw ").split(" if ")
        return f"{before}{said}; if (args.{when}) throw args.{thrown}; return 0;"
    if made:
        return f"{before}{said}; return args.{answer}{' ? 1 : 0' if returned == 'int' else ''};"
    if asked:
        return f"{before}var answer = {said}; {asked}return answer;"
    if answer == "bool":
        return f"{before}return {said}{' == true' if member.endswith('?') else ''} ? 1 : 0;"
    if answer == "text":
        room = next(camel(name) for name, kind in call.told if kind[0] == "*mut u8")
        return f"{before}return FerroElementBridge.Write({said}, {room});"
    return f"{before}return {f'({said} as {answer})' if answer else said}{'?.FerroHandle ?? 0' if call.returns == 'handle' else ''};"


def built_lines(head: str, entry: str) -> list:
    """An object has a template of .NET built (`Type.Build arguments > built`): it keeps what that gives, and FerroUI gets the root and the names. A scope of 0
    asks for a part of the object, which the class above it builds."""
    made, *given = entry.removesuffix(" > built").split()
    template, method = made.rsplit(".", 1)
    return ["        private StyledElement? _templateChild;", "        private INameScope? _templateScope;", "", head, "        {",
            "            if (scope == 0 && template != null) return base.ElementBuildTemplate(template, scope);",
            f"            var built = (template as {template})?.{method}({', '.join(given)});",
            "            (_templateChild, _templateScope) = (built?.Result, built?.NameScope);",
            "            return Primitives.TemplatedControl.Built(scope, _templateChild, _templateScope);", "        }"]


def csharp_called(classes: dict, calls: list) -> list:
    """The members of a class FerroUI calls with a function for them (`called`), by the name of the call: a member, `X?` for something that is called where it is
    there, and what it takes: arguments of the call by their names, `Type:name` one as another type, `Type:a,b` a value made of several, `string:name` a text,
    `XException:name` an error with that text, `item:name` the item at an index, `first:name` the first of several numbers, `out:name` an object the member gives, by the number FerroUI has for it, and
    `this:X` a member of the class. For an element FerroUI names by its place,
    nothing happens when it has no object. A word that ends with `EventArgs` makes those of the others; `X?` is an event then. The answer after `>` is a value, a member of the arguments,
    `bool` or `text` for a number that says that, or the type of an element; `throw X if Y` throws a member of the arguments where another says so. A call for several things has an entry for each, by its number or its name; `> built` is for a template (`built_lines`); `null` is a call without what it is for."""
    known, out = {call.name: call for call in calls}, []
    for full, members in classes.items():
        space, name = full.rsplit(".", 1)
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {"]
        for called, entry in members.items():
            call = known[called]
            head = f"        internal override {RETURNS[call.returns][3]} {call.member()}"
            if isinstance(entry, str) and entry.endswith(" > built"):
                out += [*([""] if out[-1] != "    {" else []), *built_lines(head, entry)]
                continue
            if isinstance(entry, str):
                out.append(f"{head} {{ {called_line(call, entry)} }}")
                continue
            what, returns = camel(call.told[0][0]), call.returns != "void"
            above = f"base.Element{pascal(call.name)}({', '.join(camel(name) for name, _ in call.told)})"
            out += [head, "        {", f"            switch ({what})", "            {",
                    *(f"                case {number if number.isdigit() or number == 'null' else f'(int){number}'}: {{ {called_line(call, one)}{'' if returns else ' break;'} }}" for number, one in entry.items()),
                    f"                default: {f'return {above};' if returns else f'{above}; break;'}", "            }", "        }"]
        out += ["    }", "}", ""]
    return out


def is_slot(member: dict) -> bool:
    """Whether a class of .NET can override the member; others are only called, are events FerroUI raises (`signal`) or answer (`asks`), or are what FerroUI
    tells or asks an object by, which is no member of its class there (`told`)."""
    return not member.get("call") and not member.get("signal") and "asks" not in member and "told" not in member


def hook_of(member: dict) -> str:
    """The bit that says a class overrides the member: one of its own (`hook`) for a member FerroUI runs often, so that it asks no class that only overrides others."""
    return member.get("hook", "Members")


def asks_of(table: dict, name: str = "") -> list:
    """The members of a class that answer FerroUI (`asks`, with the type of the answer), or of all, by their numbers. FerroUI asks an object only
    where its class is one of an application that overrides the member, which a bit of its own says (`hook`)."""
    return [(i, member) for i, member in enumerate(table["members"]) if "asks" in member and name in ("", member["class"])]


def asks_hooks(table: dict, name: str) -> list:
    return [f"(IsOfApplication(nameof({m['name']})) ? FerroHooks.{m['hook']} : 0)" for _, m in asks_of(table, name)]


def csharp_asks(table: dict, name: str) -> list:
    """The members of a class that answer FerroUI: the class of FerroUI answers for one nobody overrides, and for `base.`."""
    asked = asks_of(table, name)
    if not asked:
        return []
    return ["", *(f"        protected virtual {m['asks']} {m['name']} {{ get {{ FerroChanges.TakeIfPending(); return FerroImports.{function_of(m)}(FerroHandle); }} }}" for i, m in asked), "",
            "        internal override bool ElementMemberIs(int member) => member switch { " + ", ".join(f"{i} => {m['name']}" for i, m in asked) + ", _ => base.ElementMemberIs(member) };"]


# The numbers the room of a call has (`ROOM` in `managed_input.rs`).
ROOM = 13

# The values a member takes (`given`) and answers with (`answers`) that lie in the room of its call, each at a number of its own: the type in Rust, the
# type in .NET, how many numbers it has, and how .NET reads and writes it at `{0}` where that is no plain value of the type (`Laid` in `managed_input.rs`).
# A name with `&` is what a member of FerroUI only borrows, and one after `ref ` what it changes in its place; one with `?` there may be none of.
LAID = {
    "bool": ("bool", "bool", 1),
    "f64": ("f64", "double", 1),
    "i32": ("i32", "int", 1),
    "Point": ("ferroui_base::Point", "global::FerroUI.Point", 2),
    "PixelPoint": ("ferroui_base::PixelPoint", "global::FerroUI.PixelPoint", 1),
    "Decimal": ("ferroui_base::utilities::Decimal", "decimal", 2),
    "Option<Decimal>": ("Option<ferroui_base::utilities::Decimal>", "decimal?", 3, "*{0} != 0 ? *(decimal*)({0} + 1) : null", "*{0} = {1} is null ? 0 : 1; *(decimal*)({0} + 1) = {1} ?? 0;"),
    "NavigationType": ("ferroui_controls::NavigationType", "global::FerroUI.Controls.NavigationType", 1),
    "PlatformHandle": ("std::rc::Rc<dyn ferroui_base::platform::IPlatformHandle>", "global::FerroUI.Platform.IPlatformHandle", 4, "HandleAt({0})", "PutHandle({0}, {1});"),
    "Size": ("ferroui_base::Size", "global::FerroUI.Size", 2),
    "Rect": ("ferroui_base::Rect", "global::FerroUI.Rect", 4),
    "Thickness": ("ferroui_base::Thickness", "global::FerroUI.Thickness", 4),
    "Color": ("ferroui_base::media::Color", "global::FerroUI.Media.Color", 1),
    "ValidSpinDirections": ("ferroui_controls::ValidSpinDirections", "global::FerroUI.Controls.ValidSpinDirections", 1),
    "NavigationDirection": ("ferroui_base::input::NavigationDirection", "global::FerroUI.Input.NavigationDirection", 1),
    "text": ("String", "string?", 2, "global::System.Text.Encoding.UTF8.GetString(*(byte**){0}, (int)*(long*)({0} + 1))",
             "{{ var __text = FerroImports.PeerText({1}); *(byte**){0} = (byte*)__text->Data; *(long*)({0} + 1) = __text->Whole; }}"),
    "(bool, IInputElement?)": ("(bool, Option<ferroui_base::Ref<ferroui_base::input::InputElement>>)", "(bool, global::FerroUI.Input.IInputElement?)", 3,
                               "(*(bool*){0}, *({0} + 1) != 0 ? (global::FerroUI.Input.IInputElement)At(*(nint*)({0} + 2))! : null)",
                               "*(bool*){0} = {1}.Item1; *({0} + 1) = {1}.Item2 is null ? 0 : 1; *(ulong*)({0} + 2) = ({1}.Item2 as global::FerroUI.FerroObject)?.FerroHandle ?? 0;"),
    # Its handle, which .NET owns when it gets one.
    "TextLayout": ("std::rc::Rc<ferroui_base::media::text_formatting::TextLayout>", "global::FerroUI.Media.TextFormatting.TextLayout", 1, "new global::FerroUI.Media.TextFormatting.TextLayout(*(ulong*){0})",
                   "*(ulong*){0} = {1}?.FerroHandle ?? 0;"),
    # What was drawn with it before is drawn when FerroUI goes on with it.
    "DrawingContext": ("crate::custom_draw::Drawing", "global::FerroUI.Media.DrawingContext", 1, "new global::FerroUI.Media.FerroDrawingContext(*(long*){0})",
                       "FerroChanges.TakeIfPending(); *(long*){0} = ({1} as global::FerroUI.Media.FerroDrawingContext)?.Drawing ?? 0;"),
}
LAID |= {name: (f"ferroui_base::Ref<{rust}>", net, 1, f"({net})At(*(nint*){{0}})!", "*(ulong*){0} = ({1} as global::FerroUI.FerroObject)?.FerroHandle ?? 0;") for name, rust, net in (
    ("Control", "ferroui_controls::Control", "global::FerroUI.Controls.Control"),
    ("Grid", "ferroui_controls::Grid", "global::FerroUI.Controls.Grid"),
    ("StyledElement", "ferroui_base::StyledElement", "global::FerroUI.StyledElement"),
    ("InputElement", "ferroui_base::input::InputElement", "global::FerroUI.Input.InputElement"),
    ("IInputElement", "ferroui_base::input::InputElement", "global::FerroUI.Input.IInputElement"),
    ("Geometry", "ferroui_base::media::Geometry", "global::FerroUI.Media.Geometry"))}
LAID |= {f"{name}?": (f"Option<{rust}>", f"{net.rstrip('?')}?", numbers + 1, f"*{{0}} != 0 ? {read.replace('{0}', '({0} + 1)')} : null", f"*{{0}} = {{1}} is null ? 0 : 1; {write.replace('{0}', '({0} + 1)')}")
         for name, (rust, net, numbers, *ways) in LAID.items() if len(ways) == 2 and name not in ("Option<Decimal>", "PlatformHandle") for read, write in [ways]}

# How a member of FerroUI takes what it borrows: the type, how that becomes a value for the room, and how it is lent from one.
LENT = {f"&{name}{mark}": (name + mark, *ways) for name, whole, part in (("text", "str", "str"), ("Control", LAID["Control"][0], ""), ("IInputElement", LAID["IInputElement"][0], ""))
        for mark, ways in (("", (f"&{whole}", "{0}.to_owned()" if part else "{0}.clone()", "&{0}")),
                           ("?", (f"Option<&{whole}>", "{0}.map(str::to_owned)" if part else "{0}.cloned()", "{0}.as_deref()" if part else "{0}.as_ref()")))}
# One the member takes as the object itself.
LENT["&&Control"] = ("Control", "&ferroui_controls::Control", "{0}.to_ref()", "&{0}")
LENT["&DrawingContext"] = ("DrawingContext", "&mut ferroui_base::media::DrawingContext<'_>", "{0}", "{0}")


def laid(kind: str) -> tuple:
    """What `LAID` says of the type of a value, however a member takes it."""
    return LAID[kind.removeprefix("ref ").lstrip("&")]


def is_ref(kind: str) -> bool:
    return kind.startswith("ref ")


def taken_by(kind: str) -> str:
    """The type a member of FerroUI takes for a value."""
    return LENT[kind][1] if kind in LENT else f"&mut {laid(kind)[0]}" if is_ref(kind) else LAID[kind][0]


def laid_from(name: str, kind: str) -> str:
    """The value for the room of what a member of FerroUI takes, which it may still use after."""
    if kind in LENT:
        return LENT[kind][2].format(name)
    return f"{name}.clone()" if laid(kind)[0].startswith(("std::rc", "String", "Option<String", "ferroui_base::Ref", "Option<ferroui_base::Ref")) else name


def lent_from(name: str, kind: str) -> str:
    """What a member of FerroUI takes, from the value of the room."""
    return LENT[kind][3].format(name) if kind in LENT else f"&mut {name}" if is_ref(kind) else name


def drawn_of(member: dict) -> str:
    """The name of the context a member draws with, or nothing."""
    return next((name for name, kind, _ in given_of(member) if kind == "&DrawingContext"), "")


def is_laid(member: dict) -> bool:
    """Whether a member takes or answers with values that lie in the room of its call."""
    return "given" in member or "answers" in member


def given_of(member: dict) -> list:
    """What a member takes (`given`): the name and the type of each, and the number it lies at."""
    out, at = [], 0
    for part in filter(None, member.get("given", "").split(", ")):
        name, kind = part.split(": ")
        out.append((name, kind, at))
        at += laid(kind)[2]
    assert at <= ROOM and LAID.get(member.get("answers"), (0, 0, 0))[2] + sum(laid(kind)[2] for _, kind, _ in out if is_ref(kind)) <= ROOM, member
    return out


def back_of(member: dict) -> list:
    """What a member changes in its place, as `given_of`: it lies behind the answer when the member has run."""
    out, at = [], LAID[member["answers"]][2] if "answers" in member else 0
    for name, kind, _ in given_of(member):
        if is_ref(kind):
            out.append((name, kind, at))
            at += laid(kind)[2]
    return out


def room_at(number: int) -> str:
    return f"(__room + {number})" if number else "__room"


def net_type(kind: str) -> str:
    return laid(kind)[1]


def laid_read(kind: str, at: str) -> str:
    known = laid(kind)
    return known[3].format(at) if len(known) > 3 else f"*({known[1]}*){at}"


def laid_write(kind: str, at: str, value: str) -> str:
    known = laid(kind)
    return known[4].format(at, value) if len(known) > 3 else f"*({known[1]}*){at} = {value};"


def laid_parameters(member: dict) -> str:
    """What such a member takes in .NET."""
    return ", ".join(f"{'ref ' if is_ref(kind) else ''}{net_type(kind)} {camel(name)}" for name, kind, _ in given_of(member))


def camel(name: str) -> str:
    return pascal(name)[:1].lower() + pascal(name)[1:]


def access_of(member: dict) -> str:
    """How .NET declares a member (`access`); an abstract one has a body in each class that is no base class only (`overrides`)."""
    access = member.get("access", "protected")
    return access if "virtual" in access or "abstract" in access else f"{access} virtual"


def function_of(member: dict) -> str:
    """The import of the function that calls a member (`member_function`)."""
    return f"Member{pascal(snake(member['class']))}{pascal(member['slot'])}"


def calls_member(member: dict) -> str:
    """The body of a member that is a call of the one of FerroUI: what .NET wrote is there first, and what a handler of .NET threw is thrown here."""
    return (f"{{ FerroElementBridge.Enter(); int status = FerroImports.{function_of(member)}(FerroHandle); FerroElementBridge.Leave(); FerroNative.Check(status); }}")


def csharp_laid(member: dict, access: str) -> str:
    """A member with such values: the class of FerroUI does it for one nobody overrides, and for `base.`."""
    given, answers = given_of(member), member.get("answers")
    written = "".join(laid_write(kind, room_at(at), camel(name)) + " " for name, kind, at in given)
    read = "".join(f" {camel(name)} = {laid_read(kind, room_at(at))};" for name, kind, at in back_of(member))
    read += f" return {laid_read(answers, '__room')};" if answers else ""
    head = f"        {access} {LAID[answers][1] if answers else 'void'} {member['name']}({laid_parameters(member)})"
    return f"{head};" if "abstract" in access else (f"{head} {{ unsafe {{ double* __room = stackalloc double[{ROOM}]; "
            f"{written}FerroNative.Check(FerroImports.{function_of(member)}(FerroHandle, __room));{read} }} }}")


def csharp_told(number: int, member: dict) -> str:
    """FerroUI tells an object something, or asks it: `told` is what that does with what is `given`, by the names in .NET, or gives (`answers`)."""
    given = "".join(f"var {camel(name)} = {laid_read(kind, room_at(at))}; " for name, kind, at in given_of(member))
    does = f"{net_type(member['answers'])} __answer = {member['told']}; {laid_write(member['answers'], '__room', '__answer')}" if "answers" in member else f"{member['told']};"
    return f"                case {number}: unsafe {{ double* __room = (double*)System.Runtime.CompilerServices.Unsafe.AsPointer(ref values[0]); {given}{does} }} break;"


def csharp_laid_call(number: int, member: dict) -> str:
    """FerroUI calls the member of the class of an application."""
    kept = "".join(f"{net_type(kind)} __{camel(name)} = {laid_read(kind, room_at(at))}; " for name, kind, at in given_of(member) if is_ref(kind))
    # What was drawn with a context is there when the member is done.
    drawn = drawn_of(member)
    kept += "".join(f"using var __{camel(name)} = {laid_read(kind, room_at(at))}; " for name, kind, at in given_of(member) if name == drawn)
    called = f"{kept}{{}}{member['name']}({', '.join(f'ref __{camel(name)}' if is_ref(kind) else f'__{camel(name)}' if name == drawn else laid_read(kind, room_at(at)) for name, kind, at in given_of(member))});"
    answered = f"{called.format('var __answer = ')} {laid_write(member['answers'], '__room', '__answer')}" if "answers" in member else called.format("")
    answered += "".join(f" {laid_write(kind, room_at(at), f'__{camel(name)}')}" for name, kind, at in back_of(member))
    return f"                case {number}: unsafe {{ double* __room = (double*)System.Runtime.CompilerServices.Unsafe.AsPointer(ref values[0]); {answered} }} break;"


def declared_types(member: dict) -> list:
    """The types of what a member takes in .NET (`declared`), where FerroUI's takes something else."""
    return [part.rsplit(" ", 1)[0] for part in member["declared"].split(", ")]


def declared_delegate(member: dict) -> str:
    """The type of the delegate such a member, or one that takes an event, is told from the own one by."""
    return f"System.Action<{', '.join(declared_types(member) if 'declared' in member else [member['args']])}>"


def laid_delegate(member: dict) -> str:
    """The type of the delegate a member of a class of an application is told from the own one by; one of its own (`laid_declared`) where a value is changed in its place."""
    if back_of(member):
        return f"{member['name']}Member"
    kinds = [net_type(kind) for _, kind, _ in given_of(member)] + ([LAID[member["answers"]][1]] if "answers" in member else [])
    return f"System.{'Func' if 'answers' in member else 'Action'}{f'<{", ".join(kinds)}>' if kinds else ''}"


def laid_declared(member: dict) -> str:
    return f"        private delegate {LAID[member['answers']][1] if 'answers' in member else 'void'} {laid_delegate(member)}({laid_parameters(member)});"


def slot_of(member: dict) -> str:
    return f"{snake(member['class'])}_{member['slot']}_slot"


def classes_of(table: dict, called: bool = False) -> list:
    """The classes with overridable members, a base before what derives from it; with `called`, all with members."""
    return list(dict.fromkeys(member["class"] for member in table["members"] if (called and "asks" not in member) or is_slot(member)))


def feature_of(table: dict, name: str) -> str:
    """The attribute of what needs a class of a crate that is a feature of the library (the third word of `classes`), with a line of its own."""
    return f'#[cfg(feature = "{table["classes"][name][2]}")]' if len(table["classes"][name]) > 2 else ""


def package_of(table: dict, name: str) -> str:
    """The package of .NET a class is in: the fourth word of `classes`, for one in neither of the first two; none for FerroUI.Controls."""
    crate = table["classes"][name][0].split("::")[0]
    return table["classes"][name][3] if len(table["classes"][name]) > 2 else "FerroUI.Base" if crate == "ferroui_base" else ""


def discover_cold_vtable_slots() -> dict[str, set[str]]:
    """Return `{ClassName: {slot_name, ...}}` for every `cold { fn slot(...); }` block declared in
    `ferro_class!` invocations under `src/`."""
    cold: dict[str, set[str]] = {}
    class_re = re.compile(r"ferro_class!\s*\{\s*([A-Za-z_][A-Za-z0-9_]*)\s*:")
    for path in sorted((ROOT / "src").rglob("*.rs")):
        text = path.read_text(encoding="utf-8", errors="ignore")
        if "cold {" not in text or "ferro_class!" not in text:
            continue
        for match in class_re.finditer(text):
            cls = match.group(1)
            # Find the matching closing brace of `ferro_class! { ... }`.
            start = text.find("{", match.start())
            depth = 0
            end = start
            for i in range(start, len(text)):
                ch = text[i]
                if ch == "{":
                    depth += 1
                elif ch == "}":
                    depth -= 1
                    if depth == 0:
                        end = i
                        break
            block = text[start:end + 1]
            c_match = re.search(r"\bcold\s*\{", block)
            if not c_match:
                continue
            c_start = block.find("{", c_match.start())
            c_depth = 0
            c_end = c_start
            for i in range(c_start, len(block)):
                ch = block[i]
                if ch == "{":
                    c_depth += 1
                elif ch == "}":
                    c_depth -= 1
                    if c_depth == 0:
                        c_end = i
                        break
            cold_block = block[c_start:c_end + 1]
            slots = set(re.findall(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*\(", cold_block))
            if slots:
                cold.setdefault(cls, set()).update(slots)
    return cold


def slot_field(cls: str, slot: str, cold: dict[str, set[str]]) -> str:
    return f"cold.{slot}" if slot in cold.get(cls, ()) else slot


def member_function(table: dict, m: dict, cold: dict[str, set[str]]) -> list:
    """The function .NET calls a member of a class of FerroUI by: for `base.` of an override, or the member itself where nothing overrides it. Each has one
    of its own, so that a program the library is linked into has the members of the classes it uses. None for an event, for what only FerroUI calls, and for an
    abstract member no class of these packages has (`overrides`): it has no `base.`."""
    if "abstract" in m.get("access", "") and "overrides" not in m:
        return []
    if m.get("signal") or "routed" in m or "told" in m or "parameters" in m and "again" not in m and not is_laid(m) and "changes" not in m:
        return []
    field = slot_field(m["class"], m["slot"], cold)
    own, returned, runs, failed = f"(original(this).{field})", "FerroStatus", "run_member", 'crate::managed::not_supported("the library was built without this class")'
    with_values = is_laid(m) or "changes" in m
    body = f"object.downcast_ref::<{m['class']}>()"
    if "asks" in m:
        returned, runs, failed = "bool", "ask_member", "false"
        body += f".is_some_and(|this| {own}(this))"
    elif is_laid(m):
        given = given_of(m)
        names = "".join(f"{'mut ' if is_ref(kind) else ''}{name}, " for name, kind, _ in given).strip()
        call = f"{m.get('base', own)}(this{''.join(f', {lent_from(name, kind)}' for name, kind, _ in given)})"
        call = f"{{ let answer = {call}; (answer, {', '.join(name for name, _, _ in back_of(m))}) }}" if back_of(m) else call
        call = f"{drawn}.draw(|{drawn}| {call})" if (drawn := drawn_of(m)) else call
        body += f".map(|this| crate::managed_input::answer_with(value, |({names}): ({''.join(laid(kind)[0] + ', ' for _, kind, _ in given).strip()})| {call})).is_some()"
    elif "changes" in m:
        body += f".map(|this| {{ let place = value.cast::<ferroui_base::media::{m['changes']}>(); place.write({own}(this, place.read())) }}).is_some()"
    elif "again" in m:
        # What it took is at hand while .NET runs its member.
        body += f".map(|this| {m['again']}(|e| {own}(this, e))).is_some()"
    else:
        call = m.get("does", f"this.{m['slot']}()") if m.get("call") else f"{own}(this{', None' if 'takes' in m else ', None, None' if 'changed' in m else ''})"
        body += f".map(|this| {call}).is_some()"
    if with_values:
        run = [f"// SAFETY: the caller's: {'a value of the type lies there' if 'changes' in m else '.NET has the room for all of them'}.", f"unsafe {{ crate::managed_input::run_member_with(element, value, |object, value| {body}) }}"]
    else:
        run = [f"crate::managed_input::{runs}(element, |object| {body})"]
    if feature := feature_of(table, m["class"]):
        run = [feature, "{", *("    " + line for line in run), "}", feature.replace("cfg(", "cfg(not(").replace(")]", "))]"), "{", f"    let _ = {'(element, value)' if with_values else 'element'};", f"    {failed}", "}"]
    head = f"extern \"C\" fn ferro_dotnet_member_{snake(m['class'])}_{m['slot']}(element: FerroHandle{', value: *mut c_void' if with_values else ''}) -> {returned} {{"
    said = "What the class `{0}` of FerroUI answers for `{1}`" if "asks" in m else "`{1}` of the class `{0}` of FerroUI"
    safety = ["///", "/// # Safety", "/// `value` is a value of the type the member takes." if "changes" in m else "/// `value` is the room of the call ([`crate::managed_input::ROOM`]), with what the member takes."] if with_values else []
    return [f"/// {said.format(m['class'], m['slot'])}, whatever overrides it in .NET. UI thread only.", *safety, "#[no_mangle]", f"pub {'unsafe ' if with_values else ''}{head}",
            *("    " + line for line in run), "}", ""]


def rust_members(table: dict, cold: dict[str, set[str]]) -> list:
    """The members of `members` on the side of FerroUI: the slot .NET answers in, and what runs for `base.`, which is the member of the FerroUI class or the
    function of `base`. What `around` says is done before .NET answers and after."""
    out = [f"pub const MEMBER_{upper(m['class'])}_{m['slot'].upper()}: i32 = {i};" for i, m in enumerate(table["members"])] + [""]
    for name, handler in table["handlers"].items():
        out += [f"/// The number of the first member of a handler (`{name}` of `handlers`), above those of `members`.", f"pub const HANDLER: i32 = {HANDLER};"]
        out += [f"pub const HANDLER_{snake(member).upper()}: i32 = {i};" for i, member in handler_numbers(handler).items()] + [""]
    for m in table["members"]:
        if not is_slot(m):
            continue
        field = slot_field(m["class"], m["slot"], cold)
        out += [attribute for attribute in [feature_of(table, m["class"])] if attribute]
        if "changes" in m:
            # One that takes a value and returns another of the same type: .NET changes it in its place.
            kind = "ferroui_base::media::" + m["changes"]
            out += [f"fn {slot_of(m)}(this: &{m['class']}, value: {kind}) -> {kind} {{", "    let mut values = [value];",
                    f"    if crate::managed_input::overridden_with(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}, &mut values) {{", "        values[0]", "    } else {",
                    f"        (original_table(this).{field})(this, value)", "    }", "}", ""]
            continue
        if is_laid(m):
            # What it takes and what it answers lie in the room of the call; what it changes in its place follows the answer.
            given, answers, back = given_of(m), LAID[m["answers"]][0] if "answers" in m else "", back_of(m)
            taken, names = "".join(f", {name}: {taken_by(kind)}" for name, kind, _ in given), "".join(f", {name}" for name, _, _ in given)
            asked = f"crate::managed_input::asked_with(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}, ({''.join(laid_from(name, kind) + ', ' for name, kind, _ in given).strip()}))"
            if drawn := drawn_of(m):
                asked = f"crate::custom_draw::Drawing::with({drawn}, |{drawn}| {asked})"
            own = f"{m['base'] if 'base' in m else f'(original_table(this).{field})'}(this{names})"
            out += [f"fn {slot_of(m)}(this: &{m['class']}{taken}){f' -> {answers}' if answers else ''} {{"]
            if back:
                out += [f"    let Some((answer, {', '.join(f'{name}_now' for name, _, _ in back)})) = {asked} else {{", f"        return {own};", "    };",
                        *(f"    *{name} = {name}_now;" for name, _, _ in back), "    answer", "}", ""]
            elif "around" in m:
                out += [f"    {m['around']};", f"    let answer = {asked};", f"    {m['around']};", f"    answer.unwrap_or_else(|| {own})", "}", ""]
            else:
                out += [f"    {asked}", f"        .unwrap_or_else(|| {own})", "}", ""]
            continue
        if "routed" in m:
            # It takes an event: .NET has the arguments of it as for any other.
            out += [f"fn {slot_of(m)}(this: &{m['class']}, e: &{m['args']}) {{", f"    if !crate::by_event::told(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}, e) {{",
                    f"        (original_table(this).{field})(this, e);", "    }", "}", ""]
            continue
        if "changed" in m:
            # .NET tells the member of the change of its own property, with the objects that are its values (`changed` of the bridge).
            count = len(m["declared"].split(", "))
            out += [f"fn {slot_of(m)}(this: &{m['class']}, {', '.join(f'{name}: {m["changed"]}' for name in ('before', 'now')[:count])}) {{", "    if crate::managed::peer_data(this.upcast()).is_none() {",
                    f"        (original_table(this).{field})(this, {', '.join(('before', 'now')[:count])});", "    }", "}", ""]
            continue
        if "parameters" in m:
            # What it takes stays here: .NET gets one number of it, and asks for the rest while the call runs (`within`).
            taken = [part.strip() for part in m["parameters"].split(",") if part.strip()]
            passed = "".join(", " + part.split(":")[0] for part in taken)
            out += [f"fn {slot_of(m)}(this: &{m['class']}{''.join(', ' + part for part in taken)}) {{", *([f"    let _within = {m['within']};"] if "within" in m else []),
                    f"    if !crate::managed_input::overridden_with(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}, &mut [{m.get('value', '0i64')}]) {{",
                    f"        (original_table(this).{field})(this{passed});", "    }", "}", ""]
            continue
        taken, given = (f", e: Option<&{m['takes']}>", ", e") if "takes" in m else ("", "")
        out += [f"fn {slot_of(m)}(this: &{m['class']}{taken}) {{", f"    if !overridden_member(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}) {{",
                f"        (original_table(this).{field})(this{given});", "    }", "}", ""]
    out += ["/// Replaces the members of a table a class of .NET overrides.", "///", "/// # Safety",
            "/// `table` is a copy of the table of the most-derived class of `object`.",
            "pub(crate) unsafe fn patch_members(table: *mut u8, object: &FerroObject) {"]
    for name in dict.fromkeys(m["class"] for m in table["members"] if is_slot(m) and hook_of(m) == "Members"):
        attribute = feature_of(table, name)
        cls_members = [m for m in table["members"] if m["class"] == name and is_slot(m) and hook_of(m) == "Members"]
        hot_m = [m for m in cls_members if m["slot"] not in cold.get(name, ())]
        cold_m = [m for m in cls_members if m["slot"] in cold.get(name, ())]
        out += [*(["    " + attribute] if attribute else []), f"    if object.is::<{name}>() {{", "        // SAFETY: a table starts with the one of its base class.",
                f"        let table = unsafe {{ &mut *(table as *mut <{name} as ObjectType>::VTable) }};"]
        out += [f"        table.{m['slot']} = {slot_of(m)};" for m in hot_m]
        if cold_m:
            out += ["        let mut cold = *table.cold;"]
            out += [f"        cold.{m['slot']} = {slot_of(m)};" for m in cold_m]
            out += ["        table.cold = Box::leak(Box::new(cold));"]
        out += ["    };" if attribute else "    }"]
    out += ["}", ""]
    for _, m in asks_of(table):
        field = slot_field(m["class"], m["slot"], cold)
        out += [f"fn {slot_of(m)}(this: &{m['class']}) -> {m['asks']} {{", f"    asked_member(this.upcast(), MEMBER_{upper(m['class'])}_{m['slot'].upper()}).unwrap_or_else(|| (original_table(this).{field})(this))", "}", ""]
    out += ["/// Replaces the members of a table a class of .NET answers for, each where `hooks` has the bit of it.", "///", "/// # Safety",
            "/// `table` is a copy of the table of the most-derived class of `object`.", "pub(crate) unsafe fn patch_asked(table: *mut u8, object: &FerroObject, hooks: u32) {"]
    for m in table["members"]:
        if "hook" not in m:
            continue
        # A class of FerroUI that seals the member runs its own.
        sealed = "".join(f" && !object.is::<{o['class']}>()" for o in table["members"] if o["slot"] == m["slot"] and str(o.get("call")).startswith("sealed"))
        out += [f"    if hooks & crate::managed_calls::HOOK_{upper(m['hook'])} != 0 && object.is::<{m['class']}>(){sealed} {{", "        // SAFETY: a table starts with the one of its base class."]
        if m["slot"] in cold.get(m["class"], ()):
            out += [f"        let table = unsafe {{ &mut *(table as *mut <{m['class']} as ObjectType>::VTable) }};",
                    "        let mut cold = *table.cold;",
                    f"        cold.{m['slot']} = {slot_of(m)};",
                    "        table.cold = Box::leak(Box::new(cold));", "    }"]
        else:
            out += [f"        unsafe {{ (*(table as *mut <{m['class']} as ObjectType>::VTable)).{m['slot']} = {slot_of(m)} }};", "    }"]
    out += ["}", ""]
    for m in table["members"]:
        out += member_function(table, m, cold)
    out += ["/// Runs a member of the FerroUI class of an element that takes an event (`routed` in `members`). False: it has no such member.", "pub(crate) fn call_member_by(object: &FerroObject, member: i32, args: &dyn IRoutedEventArgs) -> bool {", "    match member {"]
    for m in table["members"]:
        if "routed" in m and not m.get("signal"):
            field = slot_field(m["class"], m["slot"], cold)
            args = "Some(args.as_routed_event_args())" if m["args"] == "RoutedEventArgs" else f"args.downcast_ref::<{m['args']}>()"
            out += [*("        " + attribute for attribute in [feature_of(table, m["class"])] if attribute),
                    f"        MEMBER_{upper(m['class'])}_{m['slot'].upper()} => object.downcast_ref::<{m['class']}>().zip({args}).map(|(this, e)| (original(this).{field})(this, e)).is_some(),"]
    out += ["        _ => false,", "    }", "}", ""]
    signals = [m for m in table["members"] if m.get("signal")]
    number_of = lambda m: f"MEMBER_{upper(m['class'])}_{m['slot'].upper()}"
    out += ["/// The events that call a member a class of .NET can override (`signal` in `members` with a name).",
            f"pub(crate) const OVERRIDDEN_SIGNALS: &[i32] = &[{', '.join(number_of(m) for m in signals if m['signal'] is not True)}];", "",
            "/// Has FerroUI tell .NET one of the events of an object that have no arguments, or values (`signal` in `members`), until the subscription ends.",
            "/// `None` for an object without the event.",
            "pub(crate) fn connect_signal(object: &Ref<FerroObject>, member: i32) -> Option<Subscription> {", "    match member {"]
    for m in signals:
        number = number_of(m)
        # One with a number: that is above the number of the member. One with values of a type gives them where they lie.
        # A list of them is there for the call.
        handler = (f"{{ let tell = crate::managed_input::signal_{'lists' if m['values'][0].endswith('[]') else 'values'}(object, {number}); move |e| tell([{', '.join(m['values'][1:])}]) }}" if "values" in m
                   else f"{{ let tell = crate::managed_input::signal_with(object, {number}); move |{f"e: &{m['event']}" if 'event' in m else 'e' if 'e.' in m['value'] else '_'}| tell({m['value']}) }}" if "value" in m
                   else f"crate::by_event::signal::<{m['args']}>(object, {number})" if "routed" in m
                   else f"crate::managed_input::signal(object, {number})")
        # `sender`: FerroUI gives the object too, which .NET knows. `shared`: it is the event of this interface, with a handler that is shared; the object
        # has what implements it where there is `by`.
        handler = f"{{ let tell = {handler}; move |_, e| tell(e) }}" if m.get("sender") else f"std::rc::Rc::new({handler})" if m.get("shared") else handler
        # A crate beside the controls gives what ends the subscription when it is disposed of, and an interface does.
        made = f"{m['shared']}::{m['slot']}({'&*own' if 'by' in m else 'this'}, {handler})" if m.get("shared") else f"this.{m['slot']}({handler})"
        out += [*("        " + attribute for attribute in [feature_of(table, m["class"])] if attribute),
                f"        {number} => object.downcast_ref::<{m['class']}>(){f".and_then(|this| this.{m['by']}()).map(|own|" if 'by' in m else '.map(|this|'} {f'Subscription::from({made})' if feature_of(table, m['class']) or m.get('shared') else made}),"]
    return out + ["        _ => None,", "    }", "}", ""]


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
    # An event that is `of` another class, which applications do not see, comes to a member of the input with arguments of any class.
    # The events of a class of controls are in its part (class_parts.rs), so that a program has those of the classes it uses.
    def of_part(event: dict) -> bool:
        return event.get("owner", "Control") != "Control" and table["classes"][event["owner"]][0].startswith("ferroui_controls")

    events = table["events"]
    members = [event for event in events if event.get("member", True)]
    taken = {event["args"] for event in members} | {m["args"] for m in table["members"] if "routed" in m}
    routed = sorted(taken & {"CancelRoutedEventArgs", "RoutedEventArgs"})
    # Arguments of the controls are beside their classes.
    beside = sorted(name for name in taken if "in" in table["arguments"].get(name, {}))
    args = sorted((taken - {*beside, *routed}) | {event["of"] for event in events if "of" in event})
    owners = sorted(({event["owner"] for event in events if "owner" in event and (event in members or not of_part(event))} | set(classes_of(table, called=True)) | {m["class"] for _, m in asks_of(table)}) - {"InputElement"})
    modules = sorted({table["classes"][name][0] for name in owners})
    out = ["//! The events of the input .NET takes part in. Generated by `scripts/generate_dotnet_bridge.py` from",
           "//! `bindings/dotnet/bridge.json`: do not edit.", "",
           "use crate::managed::{original, original_table, InputTable};", "use crate::managed_input::{asked_member, overridden, overridden_member};",
           f"use ferroui_base::input::{{{', '.join(args)}, InputElement}};", f"use ferroui_base::interactivity::{{{', '.join(sorted(['IRoutedEventArgs', 'RoutedEvent', *routed]))}}};",
           "use ferroui_capi::{FerroHandle, FerroStatus};", "use ferroui_capi_base::FerroBasePointerPointProperties;",
           "use ferroui_base::reactive::Subscription;", "use ferroui_base::{FerroObject, ObjectType, Ref, Upcast};",
           *(line for module in modules for named in [[*(name for name in owners if table["classes"][name][0] == module), *(beside if module == "ferroui_controls" else [])]]
             for line in (feature_of(table, named[0]), f"use {module}::{{{', '.join(named)}}};" if len(named) > 1 else f"use {module}::{named[0]};") if line),
           "use std::ffi::c_void;", "",
           "/// What an event of the input carries.", "#[repr(C)]", "#[derive(Clone, Copy)]", "pub struct InputEvent {"]
    for name, kind, doc in table["input_event"]:
        out += [f"    /// {doc}", f"    pub {name}: {FIELDS[kind][0]},"]
    out += ["}", ""]
    out += [f"pub const {event['name'].upper()}: i32 = {i};" for i, event in enumerate(events)]
    out += ["", "// The classes of the raw events of .NET."]
    out += [f"pub const {upper(name)}: i32 = {number};" for number, name in enumerate(table["raw"], 1)]
    out += ["", "/// An event of the input by its number.", "pub(crate) fn input_event(kind: i32) -> Option<RoutedEvent> {", "    Some(match kind {"]
    out += [f"        {event['name'].upper()} => " + (f'crate::class_parts::event("{event["owner"]}", "{pascal(event["name"])}")?,' if of_part(event)
                                                      else f"{event.get('of', event.get('owner', 'InputElement'))}::{event['name']}_event().as_routed_event(),") for event in events]
    out += ["        _ => return None,", "    })", "}", "", "/// The number of an event of the input, by the class that has it and its name.",
            "pub(crate) fn number_of(owner: &str, name: &str) -> Option<i32> {", "    Some(match (owner, name) {"]
    out += [f'        ("{event.get("owner", "InputElement")}", "{pascal(event["name"])}") => {event["name"].upper()},' for event in events]
    out += ["        _ => return None,", "    })", "}", ""]
    cold = discover_cold_vtable_slots()
    for event in members:
        name, kind = event["name"], event["args"]
        owner = event.get("owner", "InputElement")
        field = slot_field(owner, f"on_{name}", cold)
        out += [f"fn {name}_slot(this: &{owner}, e: &{'dyn IRoutedEventArgs' if 'of' in event else kind}) {{", f"    if !overridden(this.upcast(), e, {name.upper()}) {{",
                f"        (original_table(this).{field})(this, e);", "    }", "}", ""]
    out += ["/// Replaces the members of the input in a table.", "pub(crate) fn patch(table: &mut InputTable) {"]
    input_ev = [event for event in members if "owner" not in event]
    hot_in = [event for event in input_ev if f"on_{event['name']}" not in cold.get("InputElement", ())]
    cold_in = [event for event in input_ev if f"on_{event['name']}" in cold.get("InputElement", ())]
    out += [f"    table.on_{event['name']} = {event['name']}_slot;" for event in hot_in]
    if cold_in:
        out += ["    let mut cold = *table.cold;"]
        out += [f"    cold.on_{event['name']} = {event['name']}_slot;" for event in cold_in]
        out += ["    table.cold = Box::leak(Box::new(cold));"]
    out += ["}", ""]
    for hook, owned in hooked(members).items():
        owner = owned[0]["owner"]
        hot_o = [event for event in owned if f"on_{event['name']}" not in cold.get(owner, ())]
        cold_o = [event for event in owned if f"on_{event['name']}" in cold.get(owner, ())]
        out += [f"/// Replaces the members of a table for `HOOK_{upper(hook)}`.", f"pub(crate) fn patch_{snake(hook)}(table: &mut <{owner} as ObjectType>::VTable) {{"]
        out += [f"    table.on_{event['name']} = {event['name']}_slot;" for event in hot_o]
        if cold_o:
            out += ["    let mut cold = *table.cold;"]
            out += [f"    cold.on_{event['name']} = {event['name']}_slot;" for event in cold_o]
            out += ["    table.cold = Box::leak(Box::new(cold));"]
        out += ["}", ""]
    out += ["/// Runs the member of the FerroUI class of an element for the event `kind`.",
            "pub(crate) fn call_original(this: &InputElement, args: &dyn IRoutedEventArgs, kind: i32) {", "    let table = original(this);", "    match kind {"]
    for event in members:
        if "owner" in event:
            owner = event["owner"]
            field = slot_field(owner, f"on_{event['name']}", cold)
            out += [f"        {event['name'].upper()} => {{", f"            let object: &FerroObject = this.upcast();",
                    f"            if let Some((this, e)) = object.downcast_ref::<{owner}>().zip(args.downcast_ref::<{event['args']}>()) {{",
                    f"                (original(this).{field})(this, e);", "            }", "        }"]
            continue
        field = slot_field("InputElement", f"on_{event['name']}", cold)
        if "of" in event:
            out += [f"        {event['name'].upper()} => (table.{field})(this, args),"]
            continue
        out += [f"        {event['name'].upper()} => {{", f"            if let Some(e) = args.downcast_ref::<{event['args']}>() {{",
                f"                (table.{field})(this, e);", "            }", "        }"]
    out += ["        _ => {}", "    }", "}", ""]
    out += rust_members(table, cold)
    # What only .NET calls has a function and needs no number here; what is written by hand may name one.
    named = "\n".join([*(line for line in out if not line.startswith("pub const MEMBER_")), *(path.read_text(encoding="utf-8") for path in sorted(RUST_EVENTS.parent.glob("*.rs")) if path != RUST_EVENTS)])
    named = set(re.findall(r"\bMEMBER_\w+", named))
    return "\n".join(line for line in out if not line.startswith("pub const MEMBER_") or line[len("pub const "):line.index(":")] in named)


def csharp_members(table: dict, package: str = "") -> str:
    """The members of the classes of a package; of FerroUI.Controls and FerroUI.Base with none."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>",
           "#nullable enable", "using System.Collections.Generic;", "using System.Collections.Specialized;", "using FerroUI.Automation.Peers;", "using FerroUI.Controls.Presenters;", "using FerroUI.Media;",
           "using FerroUI.Input;", "using FerroUI.Interactivity;", "using FerroUI.DotNet.Interop;", ""]
    if package:
        out = [line for line in out if not (line.startswith("using FerroUI.") and not line.startswith("using FerroUI.DotNet."))]
        return "\n".join(out + csharp_member_classes(table, package))
    for hook, owned in hooked([event for event in table["events"] if event.get("member", True)]).items():
        name = owned[0]["owner"]
        out += [f"namespace {table['classes'][name][1]}", "{", f"    public partial class {name}", "    {",
                *(f"        protected virtual void On{pascal(e['name'])}({e['args']} e) => CallElementMember(FerroInput.{pascal(e['name'])}, e);" for e in owned),
                "", f"        /// <summary>What FerroUI has to call for an application that overrides one of them.</summary>", f"        private FerroHooks Overridden{hook}() =>",
                "            " + " || ".join(f"IsOfApplication((System.Action<{e['args']}>)On{pascal(e['name'])})" for e in owned) + f" ? FerroHooks.{hook} : 0;",
                "", "        internal override void CallInputMember(FerroInput kind, RoutedEventArgs e)", "        {", "            switch (kind)", "            {",
                *(f"                case FerroInput.{pascal(e['name'])}: On{pascal(e['name'])}({'' if e['args'] == 'RoutedEventArgs' else '(' + e['args'] + ')'}e); break;" for e in owned),
                "                default: base.CallInputMember(kind, e); break;", "            }", "        }", "    }", "}", ""]
    out += csharp_overrides(table, "ferroui_controls")
    out += csharp_navigates(table["navigates"])
    out += csharp_called(table["called"], [Call(entry) for entry in table["calls"]])
    out += csharp_asked(table["asked"])
    out += csharp_happens(table["happens"])
    out += csharp_member_classes(table, "") + csharp_handlers(table)
    return "\n".join(out)


# The number of the first member of a handler an element has (`handlers`), above those of `members`.
HANDLER = 0x4000


def handler_numbers(handler: dict) -> dict:
    """The members of a handler of `handlers` by their numbers: those with an event FerroUI routes (`events`), whose places are the bits that say a class
    overrides them, then the others (`members`), the functions it was given (`given`), and what its interface is called for with the element (`calls`)."""
    return dict(enumerate([*handler["events"], *handler["members"], *handler["given"], *handler["calls"]], HANDLER))


def handler_of(table: dict, name: str) -> dict:
    """What an element does for the members of its handler, where one of `handlers` is `of` it: `event`, `calls` and `given` have the cases of the three calls."""
    for kind, handler in table["handlers"].items():
        element, held = handler["of"].split(".")
        if element != name:
            continue
        numbers = {member: number for number, member in handler_numbers(handler).items()}
        its = f"({held} as global::{handler['in']}.{kind})"
        return {"event": [f"                case >= {HANDLER}: return {its}?.ByEvent(what, of, e) == true;"],
                "calls": [f"                case {numbers[member]}: {its}?.{member}({given}); break;" for member, (_, given, _) in handler["members"].items() if given]
                + [f"                case {numbers[member]}: {held}.{member}(this); break;" for member in handler["calls"]],
                "given": [f"                case {numbers[member]}: {{ var given = System.Runtime.InteropServices.MemoryMarshal.Cast<double, long>(values); {its}?.On{member}({', '.join(f'({one.split()[0]})given[{at}]' for at, one in enumerate(taken.split(', ')))}); break; }}"
                          for member, (taken, _) in handler["given"].items()]}
    return {}


def csharp_handlers(table: dict) -> list:
    """The classes of `handlers`: FerroUI has the handler, and asks the object of .NET for what its class overrides."""
    out = []
    for name, handler in table["handlers"].items():
        numbers = {member: number for number, member in handler_numbers(handler).items()}
        asked = {member: entry.split()[0] for member, entry in handler["events"].items()} | {member: "System.EventArgs" for member, (_, given, _) in handler["members"].items() if given}
        out += [f"namespace {handler['in']}", "{", f"    public partial class {name}", "    {",
                "        /// <summary>What a class of an application overrides, a bit for each member.</summary>",
                f"        private uint Overridden => GetType() == typeof({name}) ? 0 :", " |\n".join(f"            (FerroObject.IsOfApplication((System.Action<object?, {args}>){member}) ? {1 << numbers[member] - HANDLER}u : 0)" for member, args in asked.items()) + ";", ""]
        for member, entry in handler["events"].items():
            args, event = entry.split()
            out.append(f"        protected internal virtual void {member}(object? sender, {args} e) {{ InputElement.ByEvent(FerroHandle, sender as Visual, e, FerroByEvent.Member + {numbers[member]}, {event}); System.GC.KeepAlive(_ferro); }}")
        out += [f"        protected internal virtual void {member}({taken}) {{ FerroCalls.HandlerBase(FerroHandle, {numbers[member]}, {value}); System.GC.KeepAlive(_ferro); }}" for member, (taken, _, value) in handler["members"].items()]
        out += [f"        internal void On{member}({taken}) => {member}({given});" for member, (taken, given) in handler["given"].items()]
        # What a member hears of .NET (`heard`), from the first of the calls to the last.
        out += [f"        private System.IDisposable? _{member[0].lower()}{member[1:]};" for member in handler["heard"]]
        hears = {handler["calls"][0]: [f"_{member[0].lower()}{member[1:]} = {source} is {{ }} heard ? FerroUI.Reactive.Observable.Subscribe(heard, {member}) : null;" for member, source in handler["heard"].items()],
                 handler["calls"][-1]: [f"_{member[0].lower()}{member[1:]}?.Dispose();" for member in handler["heard"]]}
        out += [f"        public void {member}({handler['of'].split('.')[0]} menu) {{ {' '.join([f'FerroCalls.Handler{member}(FerroHandle, menu.FerroHandle); System.GC.KeepAlive(_ferro);', *hears.get(member, [])])} }}" for member in handler["calls"]]
        out += ["", "        /// <summary>A member FerroUI calls by an event, which the class overrides.</summary>",
                "        internal bool ByEvent(FerroByEvent what, Visual sender, RoutedEventArgs e)", "        {", "            switch (what - FerroByEvent.Member)", "            {",
                *(f"                case {numbers[member]}: {member}(sender, {'' if entry.startswith('RoutedEventArgs ') else f'({entry.split()[0]})'}e); return true;" for member, entry in handler["events"].items()),
                "                default: return false;", "            }", "        }", "    }", "}", ""]
    return out


def csharp_with_values(members: list, others: list = []) -> list:
    """The members of a class that take more than their number: values both sides have in the same form (`changes`, `values`), or one number (`parameters`)."""
    out = ["        internal override void ElementMemberWith(int member, FerroRoom<double> values)", "        {"]
    out += ["            long value = System.BitConverter.DoubleToInt64Bits(values[0]);"] if any("parameters" in m for _, m in members) else []
    out += ["            switch (member)", "            {"]
    for i, m in members:
        if is_laid(m):
            out.append(csharp_told(i, m) if "told" in m else csharp_laid_call(i, m))
            continue
        if "parameters" in m:
            out.append(f"                case {i}: {m['name']}({m.get('args', '')}); {m['after'] + '; ' if 'after' in m else ''}break;")
            continue
        if "values" in m and m["values"][0].endswith("[]"):
            # The values of a list lie in the form FerroUI has them in.
            taken = [m["first"]] * ("first" in m) + [f"global::FerroUI.Abi.FerroUI_Controls.FerroAbi.FerroBase{m['values'][0][:-2]}.List(given[{2 * at}], given[{2 * at + 1}])" for at in range(len(m["values"]) - 1)]
            out.append(f"                case {i}: {{ var given = System.Runtime.InteropServices.MemoryMarshal.Cast<double, nint>(values); {handlers_of(m)}?.Invoke(this, new {m['args']}({', '.join(taken)})); break; }}")
            continue
        kind = "global::FerroUI." + KIND_TYPES[m["changes"] if "changes" in m else m["values"][0]]
        given = f"System.Runtime.InteropServices.MemoryMarshal.Cast<double, {kind}>(values)"
        if "changes" in m:
            out.append(f"                case {i}: {{ var given = {given}; given[0] = {m['name']}(given[0]); break; }}")
            continue
        arguments = f"new {m['args']}({', '.join(f'given[{at}]' for at in range(len(m['values']) - 1))})"
        out.append(f"                case {i}: {{ var given = {given}; {f'{handlers_of(m)}?.Invoke(this, {arguments})' if m['signal'] is True else f'{m["signal"]}({arguments})'}; break; }}")
    return out + [*others, "                default: base.ElementMemberWith(member, values); break;", "            }", "        }"]


def handlers_of(member: dict) -> str:
    """The field with the handlers of an event of `members`."""
    return f"_{member['name'][0].lower()}{member['name'][1:]}Handlers"


def signal_args(member: dict) -> str:
    """The type of what the member takes that raises such an event, nothing for one that takes nothing."""
    return member["args"] if "values" in member or "routed" in member else re.sub(r"^new (\w+)\(.*$", r"\1", member.get("args", "")).removesuffix(".Empty")


def csharp_signals(signals: list) -> list:
    """The events of a class FerroUI raises (`signal`), each of which it tells from the first handler on, and the members that raise them."""
    out = []
    for i, m in signals:
        given = signal_args(m) or "System.EventArgs"
        kind, field = m.get("handler", "System.EventHandler" + ("" if given == "System.EventArgs" else f"<{given}>")), handlers_of(m)
        out += [f"        private {kind}? {field};",
                # `of`: the class has the event through this interface only.
                f"        {f'event {kind}? global::{m["of"]}.' if 'of' in m else f'public event {kind}? '}{m['name']} {{ add {{ if ({field} is null) FerroElementBridge.HearSignal(FerroHandle, {i}); {field} += value; }} remove => {field} -= value; }}"]
        if m["signal"] is not True:
            taken, e = (f"{given} e", "e") if "args" in m else ("", "System.EventArgs.Empty")
            out.append(f"        protected virtual void {m['signal']}({taken}) => {field}?.Invoke(this, {e});")
    return out


def has_overrides(table: dict, name: str) -> bool:
    """Whether the hooks of a class are written with its `overrides`."""
    return name in table["overrides"] or bool(asks_of(table, name)) and name != "InputElement"


def member_hooks(table: dict, name: str) -> list:
    """The hooks a class has for its `members`: where an application overrides one, or one that raises an event."""
    members = [m for m in table["members"] if m["class"] == name]
    own, of_its_own = [], {}
    for m in members:
        if m.get("signal") or m.get("call") or "asks" in m or "told" in m or "parameters" in m and "declared" not in m:
            continue
        colors = "global::FerroUI." + KIND_TYPES[m["changes"]] if "changes" in m else ""
        delegate = (laid_delegate(m) if is_laid(m) else declared_delegate(m) if "routed" in m or "declared" in m else f"System.Func<{colors}, {colors}>" if colors
                    else f"System.Action{f'<{m["takes"]}?>' if 'takes' in m else ''}")
        (own if hook_of(m) == "Members" else of_its_own.setdefault(m["hook"], [])).append(f"IsOfApplication(({delegate}){m['name']})")
    # What takes parameters and is not declared here is abstract: an application has it.
    hooks = ["FerroHooks.Members"] if any("parameters" in m and "declared" not in m for m in members) else [f"({' || '.join(own)} ? FerroHooks.Members : 0)"] if own else []
    raised = [f"IsOfApplication((System.Action{f'<{given}>' if (given := signal_args(m)) else ''}){m['signal']})" for m in members if m.get("signal") and m["signal"] is not True]
    return hooks + [f"({' || '.join(ones)} ? FerroHooks.{hook} : 0)" for hook, ones in of_its_own.items()] + ([f"({' || '.join(raised)} ? FerroHooks.Signals : 0)"] if raised else [])


def csharp_member_classes(table: dict, package: str) -> list:
    """The members of the classes of a package FerroUI has a slot, a call or an event for (`members`)."""
    out = []
    for name in classes_of(table, called=True):
        if package_of(table, name) != package:
            continue
        with_values = [(i, m) for i, m in enumerate(table["members"]) if m["class"] == name and ("changes" in m or "values" in m or "parameters" in m or is_laid(m))]
        changed = [(i, m) for i, m in with_values if "changes" in m]
        routed = [(i, m) for i, m in enumerate(table["members"]) if m["class"] == name and "routed" in m]
        declared = [(i, m) for i, m in enumerate(table["members"]) if m["class"] == name and "declared" in m and not m.get("call")]
        members = [(i, m["name"], m.get("takes")) for i, m in enumerate(table["members"])
                   if m["class"] == name and is_slot(m) and not {"changes", "parameters", "routed", "declared"} & set(m) and not is_laid(m)]
        signals = [(i, m) for i, m in enumerate(table["members"]) if m["class"] == name and m.get("signal")]
        called = [(i, m) for i, m in enumerate(table["members"]) if m["class"] == name and m.get("call")]
        is_unsafe = any("?" in entry for entry in table["trees"].get(name, {}).values())
        out += [f"namespace {table['classes'][name][1]}", "{", f"    public {'unsafe ' if is_unsafe else ''}partial class {name}", "    {"]
        out += [f"        {access_of(table['members'][i])} void {member}({f'{taken}? e' if taken else ''}){';' if 'abstract' in access_of(table['members'][i]) else f' {calls_member(table["members"][i])}'}" for i, member, taken in members]
        out += [csharp_laid(m, access_of(m)) for i, m in with_values if is_laid(m) and is_slot(m)]
        out += [laid_declared(m) for _, m in with_values if back_of(m)]
        out += [f"        {access_of(m)} void {m['name']}({m['args']} {m.get('taken', 'e')}) => ByEvent(FerroHandle, this, {m.get('taken', 'e')}, FerroByEvent.Member + {i}, {m['routed']});" for i, m in routed if not m.get("signal")]
        out += [f"        {access_of(m)} void {m['name']}({m['declared']}) {calls_member(m)}" for i, m in declared]
        out += [f"        {'' if '.' in m['name'] else 'public '}{m['call'] + ' ' if m['call'] is not True else ''}void {m['name']}({m.get('declared', '')}) {calls_member(m)}" for i, m in called]
        for i, m in changed:
            kind = "global::FerroUI." + KIND_TYPES[m["changes"]]
            out.append(f"        protected virtual {kind} {m['name']}({kind} value) {{ unsafe {{ FerroNative.Check(FerroImports.{function_of(m)}(FerroHandle, &value)); }} return value; }}")
        out += csharp_signals(signals)
        if name in table["kept"]:
            kept, said = table["kept"][name]
            out += ["", f"        /// <summary>{said}</summary>", f"        private {kept};"]
        if not members and not signals and not with_values and not routed and not declared:
            out += ["    }", "}", ""]
            continue
        handler = handler_of(table, name)
        if (hooks := member_hooks(table, name)) and not has_overrides(table, name) and name != "InputElement":
            out += ["", "        private protected override FerroHooks OverriddenMembers() =>", f"            base.OverriddenMembers() | {' | '.join(hooks)};"]
        out += [""] + csharp_with_values(with_values, handler.get("given", [])) if with_values or handler else []
        if routed:
            out += ["", "        internal override bool ByEvent(FerroByEvent what, Visual of, RoutedEventArgs e)", "        {", "            switch (what - FerroByEvent.Member)", "            {",
                    *(f"                case {i}: {handlers_of(m) + '?.Invoke(this, ' if m.get('signal') else m['name'] + '('}{'' if m['args'] == 'RoutedEventArgs' else '(' + m['args'] + ')'}e); return true;" for i, m in routed),
                    *handler.get("event", []), "                default: return base.ByEvent(what, of, e);", "            }", "        }"]
        signals = [(i, m) for i, m in signals if "values" not in m and "routed" not in m]
        declared = [(i, m) for i, m in declared if "parameters" not in m and "changed" not in m]
        if not members and not signals and not declared:
            out += ["    }", "}", ""]
            continue
        out += ["", "        internal override void ElementMember(int member)", "        {", "            int value = member >> 16;", "            switch (member & 0xFFFF)", "            {"]
        out += [f"                case {i}: {member}({'null' if taken else ''}); break;" for i, member, taken in members]
        out += [f"                case {i}: {m['name']}({m['args']}); break;" for i, m in declared]
        out += [f"                case {i}: {f'{handlers_of(m)}?.Invoke(this, {m.get("args", "System.EventArgs.Empty")})' if m['signal'] is True else f"{m['signal']}({m.get('args', '')})"}; break;" for i, m in signals]
        out += [*handler.get("calls", []), "                default: base.ElementMember(member); break;", "            }", "        }", "    }", "}", ""]
    for i, m in enumerate(table["members"]):
        for name in m.get("overrides", []) if package_of(table, m["class"]) == package else []:
            access = re.sub("abstract|virtual", "override", m["access"])
            out += [f"namespace {table['classes'][name][1]}", "{", f"    public partial class {name}", "    {",
                    csharp_laid(m, access) if is_laid(m) else f"        {access} void {m['name']}() {calls_member(m)}", "    }", "}", ""]
    return out


def overridden(members: str) -> str:
    """The condition that a class of an application overrides one of `members`, each as `Name(Types)` or `Name(Types):Returned`, or `Name(*)` where there is
    one of the name."""
    member = r"(\w+)\(([\w,.<>?]*|\*)\)(?::([\w.<>?]+))?"
    if not re.fullmatch(rf"{member}(?: {member})*", members):
        return members
    found = re.findall(member, members)
    types = [(name, ", ".join(part for part in (taken.replace(",", ", "), returned) if part), returned) for name, taken, returned in found]
    return " || ".join(f"IsOfApplication({name})" if given == "*" else f"IsOfApplication((System.{'Func' if returned else 'Action'}{f'<{given}>' if given else ''}){name})" for name, given, returned in types)


# What the arguments of an event of the trees are made of: the condition that goes before, and the arguments.
TREE_ARGUMENTS = {
    "LogicalTreeAttachmentEventArgs": (" when At(one) is ILogicalRoot root", "root, At(source) as ILogical ?? this, At(other) as ILogical"),
    "VisualTreeAttachmentEventArgs": ("", "At(other) as Visual, SourceOf(At(one) as Visual ?? this)"),
}


def csharp_trees(events: dict) -> list:
    """What an element does when something happens to it in a tree (`trees`), by the number `managed_trees.rs` tells it with: a member, what that takes,
    and the event that is raised after it, with what is called before the member and a `+`. After `=` is a property whose value was the first of the two
    elements and is the other, and their type."""
    out = ["", "        internal override void ElementTree(int what, nint one, nint other, nint source)", "        {", "            switch (what)", "            {"]
    for number, entry in events.items():
        member, taken, event = (entry.split() + ["", ""])[:3]
        condition, made = TREE_ARGUMENTS.get(taken, ("", ""))
        two = f"(At(one) as {taken})!, (At(other) as {taken})!"
        if member.startswith("="):
            said = f"RaisePropertyChanged({member[1:]}Property, {two});"
        elif event:
            said = f"var e{number} = new {taken}({made}); {member}(e{number}); _extra?.{event}?.Invoke(this, e{number});"
        else:
            parts = member.split("+")
            prefix = "".join(
                f"if (NativeRecord != 0 && (((FerroRecord*)NativeRecord)->Hooks & (uint)FerroHooks.{part.split('?', 1)[0]}) != 0) {part.split('?', 1)[1]}; "
                if "?" in part else f"{part}; "
                for part in parts[:-1]
            )
            said = f"{prefix}{parts[-1]}({f'new({made})' if made else two if taken else ''});"
        out.append(f"                case {number}{condition}: {said} break;")
    return [*out, "                default: base.ElementTree(what, one, other, source); break;", "            }", "        }"]


def field_of(event: str) -> str:
    """The field with the handlers of an event of a control."""
    return f"_{event[0].lower()}{event[1:]}"


def csharp_raised(members: dict, is_base: bool) -> list:
    """The members that raise an event of `subscribed` (`raised`): the event, its arguments, and the member that is called first. One that starts with
    `Element` is called by FerroUI."""
    out = []
    for member, entry in members.items():
        event, args, first = (entry.split() + ["", ""])[:3]
        raises = f"{f'_extra?.{event}' if is_base else field_of(event)}?.Invoke(this, {'e' if args else 'System.EventArgs.Empty'});"
        kind = "internal override" if member.startswith("Element") else "protected virtual"
        body = [f"        {kind} void {member}({args} e)", "        {", f"            {first}(e);", f"            {raises}", "        }"] if first else [f"        {kind} void {member}({f'{args} e' if args else ''}) => {raises}"]
        out += ["", *body]
    return out


def csharp_elements(members: dict, calls: list) -> list:
    """What an element does when FerroUI calls it (`elements`), by the name of the call: a member with what it takes, which is made of all the call has, where a
    drawing context is known by its number. `Event?(XEventArgs Y)` raises an event of the rare ones with arguments made of a `Y`, which lies there as it is. What a
    member answers goes to the places the call has for it; after `>` is the wrapper FerroUI's own member is called with, which is what the member does by itself, as
    `MeasureOverride(Size availableSize): Size > BaseMeasure`. After `=` is a property whose value was the first of the two the call has and is the other, and
    their type."""
    out, bases = [], []
    for call in calls:
        if call.name not in members:
            continue
        member, words, answer, base = re.fullmatch(r"(=?\w+\??)[( ]([\w ]*)\)?(?:: (\w+))?(?: > (\w+))?", members[call.name]).groups()
        given = [camel(name) for name, kind in call.told if not kind[2].startswith("out ")]
        answers = [camel(name) for name, kind in call.told if kind[2].startswith("out ")]
        taken, _, named = words.partition(" ")
        if member.startswith("="):
            body = [f"RaisePropertyChanged({member[1:]}Property, {', '.join(f'Unsafe.BitCast<{kind[2].split()[-1]}, {taken}>({camel(name)})' for name, kind in call.told)});"]
        elif member.endswith("?"):
            body = [f"_extra?.{member}.Invoke(this, new {taken}(Unsafe.BitCast<{call.told[0][1][2].split()[-1]}, {named}>({given[0]})));"]
        elif answer:
            body = [f"var answer = {member}(new {taken}({', '.join(given)}));", f"({', '.join(answers)}) = answer;"]
        elif taken:
            body = [f"using var made = new Ferro{taken}({given[0]});", f"{member}(made);"]
        else:
            body = [f"{member}();"]
        if base:
            parts = [f"{named}.{pascal(name)}" for name, kind in call.told if not kind[2].startswith("out ")]
            bases += ["", f"        protected virtual {answer} {member}({taken} {named})", "        {",
                      f"            var answer = FerroElementBridge.{base}(FerroHandle, {', '.join(parts)});", f"            return new {answer}(answer.X, answer.Y);", "        }"]
        args = ", ".join(f"{kind[2]} {camel(name)}" for name, kind in call.told)
        out += ["", f"        internal override void Element{pascal(call.name)}({args})", "        {", *(f"            {line}" for line in body), "        }"]
    return bases + out


def csharp_extra(fields: list) -> list:
    """What an element has once somebody uses it, a type and a name each, in the one object it has for all of that: the handlers of its events and its resources."""
    return ["namespace FerroUI", "{", "    internal sealed partial class ElementExtra", "    {", *(f"        public {kind}? {name};" for kind, name in fields), "    }", "}", ""]


def csharp_overrides(table: dict, crate: str) -> list:
    """What FerroUI calls an object of a class for (`overrides`), by the members an application overrides; what those answer that FerroUI asks with an
    event and an element it came to (`by_event`), by what is asked, the first that takes the event; and the events FerroUI tells an
    object of once it is asked (`subscribed`): the type of the arguments, what asks at the first handler, and what ends that at the last. Then
    what the members of `raised` and `trees` do."""
    out = []
    for name in dict.fromkeys([*table["overrides"], *table["subscribed"], *table["by_event"], *table["trees"], *(m["class"] for _, m in asks_of(table) if m["class"] != "InputElement")]):
        if table["classes"][name][0].split("::")[0] != crate:
            continue
        is_unsafe = any("?" in entry for entry in table["trees"].get(name, {}).values())
        out += [f"namespace {table['classes'][name][1]}", "{", f"    public {'unsafe ' if is_unsafe else ''}partial class {name}", "    {"]
        if has_overrides(table, name):
            hooks = [f"({overridden(members)} ? FerroHooks.{hook} : 0)" for hook, members in table["overrides"].get(name, {}).items()] + asks_hooks(table, name)
            hooks += member_hooks(table, name)
            hooks += [f"Overridden{hook}()" for hook, owned in hooked([event for event in table["events"] if event.get("member", True)]).items() if owned[0]["owner"] == name]
            out += ["        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers()", *(f"            | {hook}" for hook in hooks)]
            out[-1] += ";"
        if name in table["by_event"]:
            asked = [(what, *re.fullmatch(r"(\w+)\((\w+),(\w+)\)", member).groups()) for what, members in table["by_event"][name].items() for member in members.split()]
            out += ["", "        internal override bool ByEvent(FerroByEvent what, Visual of, RoutedEventArgs e) => (what, e) switch", "        {",
                    *(f"            (FerroByEvent.{what}, {args} args) => {member}(({element})of, args)," for what, member, element, args in asked), "            _ => false,", "        };"]
        out += csharp_asks(table, name)
        for event, (args, asks, *ends) in table["subscribed"].get(name, {}).items():
            if crate != "ferroui_base":
                # The handlers of a control are in a field of its own.
                kind, field = f"System.EventHandler{f'<{args}>' if args else ''}?", field_of(event)
                out += ["", f"        private {kind} {field};",
                        f"        public event {kind} {event} {{ add {{ {asks}; {field} += value; }} remove => {field} -= value; }}"]
                continue
            add = f"if (_extra?.{event} is null) {asks};" if ends else f"{asks};"
            remove = f"if (_extra?.{event} is null) return;" if ends else "if (_extra is null) return;"
            out += ["", f"        public event System.EventHandler{f'<{args}>' if args else ''}? {event}", "        {", "            add", "            {", f"                {add}",
                    f"                Extra.{event} += value;", "            }", "            remove", "            {", f"                {remove}", f"                _extra.{event} -= value;",
                    *([f"                if (_extra.{event} is null) {ends[0]};"] if ends else []), "            }", "        }"]
        out += csharp_raised(table["raised"].get(name, {}), crate == "ferroui_base")
        out += csharp_trees(table["trees"][name]) if name in table["trees"] else []
        out += csharp_elements(table["elements"].get(name, {}), [Call(entry) for entry in table["calls"]])
        out += ["    }", "}", ""]
    if crate == "ferroui_base":
        out += csharp_extra([(f"System.EventHandler{f'<{args}>' if args else ''}", event)
                             for name, events in table["subscribed"].items() if table["classes"][name][0].split("::")[0] == "ferroui_base" for event, (args, *_) in events.items()])
    return out


def csharp_member_of(events: list, prefix: str, parts: dict) -> list:
    """The member of a class each of the events is for; it takes the arguments, or a part of them."""
    return ["        internal override void CallInputMember(FerroInput kind, RoutedEventArgs e)", "        {", "            switch (kind)", "            {",
            *(f"                case FerroInput.{pascal(event['name'])}: {prefix}{pascal(event['name'])}((({event['args']})e){parts[event['name']]}); break;" if parts.get(event["name"])
              else f"                case FerroInput.{pascal(event['name'])}: {prefix}{pascal(event['name'])}(({event['args']})e); break;" for event in events),
            "            }", "        }", ""]


def csharp_events(table: dict) -> str:
    events = table["events"]
    members = [event for event in events if event.get("member", True) and "owner" not in event]
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>",
           "#nullable enable", "using FerroUI.Interactivity;", "using FerroUI.DotNet.Interop;", "",
           "namespace FerroUI.Input", "{", "    public partial class InputElement", "    {",
           "        // The events are there, and FerroUI finds them, once there is an element.", "        static InputElement() { }",
           *(f'        internal static readonly RoutedEvent {pascal(event["name"])} = RoutedEvent.Register<InputElement, {event["args"]}>("{pascal(event["name"])}", RoutingStrategies.{event["route"]});' for event in members if "of" in event), "",
           "        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (" + overridden(" ".join(f"On{pascal(e['name'])}({e['args']})" for e in members)) + " ? FerroHooks.Input : 0)"
           + "".join(f" | {hook}" for hook in asks_hooks(table, "InputElement") + member_hooks(table, "InputElement")) + ";",
           "", *csharp_member_of(members, "On", {})]
    for event in members:
        out += [f"        protected virtual void On{pascal(event['name'])}({event['args']} e) => CallElementMember(FerroInput.{pascal(event['name'])}, e);"]
    recognizers = [event for event in members if "recognizer" in event]
    out += [*csharp_asks(table, "InputElement"), "    }", "}", "", "namespace FerroUI.Input.GestureRecognizers", "{", "    public partial class GestureRecognizer", "    {",
            *csharp_member_of(recognizers, "", {event["name"]: event["recognizer"] for event in recognizers})[:-1], "    }", "}", "", *csharp_overrides(table, "ferroui_base"), "namespace FerroUI", "{", "    /// <summary>The properties whose changes FerroUI tells .NET, by the name of the class.</summary>",
            "    internal static class ReportedProperties", "    {", "        /// <summary>The classes, each with its properties: a text, which a program need not compile.</summary>", "        private const string Known ="]
    known = [f"|{owner}={','.join(names)}" for owner, names in table["reports"].items()]
    out += [*(f'            "{"".join(known[at:at + 5])}" +' for at in range(0, len(known), 5)), '            "|";', "",
            "        public static string[] Of(string type)", "        {", "            int at = Known.IndexOf($\"|{type}=\", StringComparison.Ordinal) + type.Length + 2;",
            "            return at < type.Length + 2 ? [] : Known[at..Known.IndexOf('|', at)].Split(',');", "        }", "",
            "        /// <summary>The value a property had before a change, and the one it has now.</summary>",
            "        internal static (T Before, T Now) ValuesOf<T>(this FerroPropertyChangedEventArgs change, FerroProperty<T> _) => change.GetOldAndNewValue<T>();", "    }"]
    out += ["}", ""]
    return "\n".join(out)


# what an argument is made of that no member has: C#
WHOLE = {"event": "routedEvent", "source": "(source as Interactive)!", "pointer": "Pointer.Of(in input)", "root": "(InputElement.ElementOf(input.Root) ?? source?.VisualRoot)!",
         "position": "new Point(input.X, input.Y)", "timestamp": "input.Timestamp", "properties": "Unsafe.BitCast<FerroBasePointerPointProperties, PointerPointProperties>(input.Properties)",
         "modifiers": "(KeyModifiers)input.Modifiers"}
WHOLE["last"] = "new PointerEventArgs(" + ", ".join(WHOLE[part] for part in ("event", "source", "pointer", "root", "position", "timestamp", "properties", "modifiers")) + ")"
# how FerroUI gets such a part from the arguments of a pointer .NET raises: C#
PARTS = {"pointer": "if ({0}.Pointer is {{ }} pointer) input.Pointer = Pointer.Own(pointer).Id; ",
         "root": "root = {0}._eventPresentationSource?.RootVisual; ", "position": "if ({0}.GetPosition(null) is var position) (input.X, input.Y, input.HasPosition) = (position.X, position.Y, 1); ",
         "timestamp": "input.Timestamp = {0}.Timestamp; ", "properties": "input.Properties = Unsafe.BitCast<PointerPointProperties, FerroBasePointerPointProperties>({0}.Properties); ",
         "modifiers": "input.Modifiers = (int){0}.KeyModifiers; "}
PAIRS = {"position": ("X", "Y"), "delta": ("DeltaX", "DeltaY")}
# the texts of an event, each with the place .NET writes it to
TEXT_PLACES = {"text": 0, "key_text": 1, "alternate_text": 2, "platform": 3}
# the numbers the platform of a key may say, by their bits in `reported`
REPORTED = {"ScanCode": ("ScanCode", 2), "VirtualKey": ("VirtualKey", 4), "Modifiers": ("PlatformModifiers", 8)}


def made(entry: str) -> str:
    """An argument from the event FerroUI routes: a whole of it, `Member Type word`, or `Member = value` for what is always the same."""
    if entry in WHOLE:
        return WHOLE[entry]
    if " = " in entry:
        return entry.split(" = ")[1]
    _, kind, word = entry.split()
    if word in PAIRS:
        return f"new {kind}({', '.join('input.' + part for part in PAIRS[word])})"
    if kind == "string":
        return f"InputElement.TextOf(input.{pascal(word)}, input.{pascal(word)}Length)!"
    if word == "platform":
        numbers = ", ".join(f"{member} = (input.Reported & {bit}) != 0 ? input.{field} : null" for member, (field, bit) in REPORTED.items())
        return f"input.Reported == 0 ? null : new {kind[:-1]}(InputElement.TextOf(input.Platform, input.PlatformLength)!) {{ {numbers} }}"
    if word == "contact":
        return "Unsafe.BitCast<FerroRect, Rect>(input.Contact)"
    if word == "transfer":
        return f"new {kind}((ulong)input.Transfer)"
    if word == "client":
        return "NativeTextInput.Of(in input.Client, e.Client)"
    if kind == "object":
        field, _, at = word.partition(".")
        return f"global::FerroUI.Controls.NativeResources.Read((ValueForm*)input.{pascal(field)} + {at})!"
    if word.endswith("_focus"):
        return f"(InputElement.ElementOf(input.{pascal(word)}) as {kind})!"
    field = "input." + ".".join(pascal(part) for part in word.split("."))
    if kind.endswith("?"):
        return f"{field} < 0 ? null : ({kind[:-1]}){field}"
    return field if kind in ("int", "double") else f"{field} != 0" if kind == "bool" else f"({kind}){field}"


def read(entry: str, of: str = "e.") -> str:
    """The word of the event for a member of the arguments .NET raises, `` for one that is not read."""
    if entry in WHOLE or " = " in entry:
        return ""
    member, kind, word = entry.split()
    # An object goes to .NET only.
    if kind == "object":
        return ""
    value = of + member
    if kind == "IDataTransfer":
        return f"{{ ulong data; FerroNative.Check(FerroImports.TransferHandle(FerroData.Given({value}), &data)); input.{pascal(word)} = (long)data; }} "
    if word in PAIRS:
        first, second = ("Width", "Height") if kind == "Size" else ("X", "Y")
        return f"({', '.join('input.' + part for part in PAIRS[word])}) = ({value}.{first}, {value}.{second}); "
    if kind == "string":
        return f"FerroImports.EventText((FerroInputEvent*)Unsafe.AsPointer(ref input), {TEXT_PLACES[word]}, {value}); "
    if word == "platform":
        bits = " | ".join(f"(platform.{member} is null ? 0 : {bit})" for member, (_, bit) in REPORTED.items())
        numbers = " ".join(f"input.{field} = platform.{member} ?? 0;" for member, (field, _) in REPORTED.items())
        return f"if ({value} is {{ }} platform) {{ {read('Format string platform', 'platform.')}{numbers} input.Reported = 1 | {bits}; }} "
    if word == "point":
        return (f"input.Properties = new() {{ Twist = {value}.Twist, Pressure = {value}.Pressure, XTilt = {value}.XTilt, YTilt = {value}.YTilt, "
                f"ContactRect = Unsafe.BitCast<Rect, FerroBaseRect>({value}.ContactRect) }}; ")
    if word == "contact":
        return f"input.Contact = Unsafe.BitCast<Rect, FerroRect>({value}); "
    if word == "client":
        return f"NativeTextInput.Give({value}, ref input.Client); "
    if word == "transfer":
        return f"input.Transfer = {value if kind == 'long' else f'(long)({value}?.FerroHandle ?? 0)'}; "
    if word.endswith("_focus"):
        return f"input.{pascal(word)} = InputElement.HandleOf({value}); "
    field = "input." + ".".join(pascal(part) for part in word.split("."))
    return f"{field} = {value if kind in ('int', 'double') else f'{value} ? 1 : 0' if kind == 'bool' else f'(int?){value} ?? -1' if kind.endswith('?') else f'(int){value}'}; "


def csharp_raw(table: dict) -> list:
    """What FerroUI gets of a raw event .NET made (`raw`), by the class, the derived ones first: one that has a class among its words has the words of that, too.
    What a word with `back` behind it says is another after the event."""
    back = {name: [word.removesuffix(" back") for word in words if word.endswith(" back")] for name, words in table["raw"].items()}
    out = ["", "        /// <summary>Writes a raw event as FerroUI reads it, its class as the kind (`ferro_dotnet_device_process`). False: only .NET has such events.</summary>",
           "        internal static bool Raw(global::FerroUI.Input.Raw.RawInputEventArgs raw, ref FerroInputEvent input)", "        {",
           "            (input.Timestamp, input.Handled) = (raw.Timestamp, raw.Handled ? 1 : 0);", "            switch (raw)", "            {"]
    for number, (name, words) in enumerate(table["raw"].items(), 1):
        all_words = [word for part in words for word in table["raw"].get(part, [part])]
        out += [f"                case global::FerroUI.Input.Raw.{name} e: input.Kind = {number}; {''.join(read(word.removesuffix(' back')) for word in all_words)}return true;"]
    return [*out, "                default: return false;", "            }", "        }", "",
            "        /// <summary>Writes into a raw event what a device changed of it.</summary>",
            "        internal static void Changed(global::FerroUI.Input.Raw.RawInputEventArgs raw, in FerroInputEvent input)", "        {",
            "            raw.Handled = (input.Handled & 1) != 0;",
            *(f"            if (raw is global::FerroUI.Input.Raw.{name} e) {' '.join(f'e.{word.split()[0]} = {made(word)};' for word in words)}" for name, words in back.items() if words), "        }"]


def csharp_arguments(table: dict, package: str) -> str:
    """How the arguments of an event are made from what FerroUI routes, and read where .NET raises them (`arguments`): `new` and `set` are what
    their constructor and their initializer take, `make` an expression in place of both, and `from` the arguments of a pointer among them.
    Between two handlers go the property that stops what the event announces (`cancel`, or `stop` where a member does it), a value a handler
    may change (`change`) and one it may set to another element (`gives`). `of` names the event whose arguments these are although it is declared with a class
    below theirs."""
    own = {name: entry for name, entry in table["arguments"].items() if entry.get("in", "FerroUI.Base") == package}
    is_base = package == "FerroUI.Base"
    above = [f'"{entry["of"]}"' for name, entry in table["arguments"].items() if "of" in entry and name not in own]
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "using System;",
           "using System.Collections.Generic;", "using System.Runtime.CompilerServices;", "using FerroUI.Input;", "using FerroUI.Input.TextInput;", "using FerroUI.Interactivity;",
           "using FerroUI.Media;", "using FerroUI.DotNet.Interop;", ""]
    coercers = coercers_of(SLOTS.read_text(encoding="utf-8"))
    if not is_base:
        out += [*coercer_entries(coercers, f"{package}.InputArgumentsOfControls", True), ""]
    if is_base:
        out += ["namespace FerroUI.Interactivity", "{",
                "    /// <summary>What there is to know of a class of arguments of the events FerroUI routes: how .NET makes them, what of them FerroUI gets where .NET",
                "    /// raises them, and what a handler may change, from FerroUI and back.</summary>",
                "    internal sealed unsafe record InputArguments(InputArguments.Maker Make, InputArguments.Reader Read, InputArguments.Taker? Take = null, InputArguments.Giver? Give = null)", "    {",
                "        internal delegate RoutedEventArgs Maker(RoutedEvent routedEvent, Visual? source, in FerroInputEvent input);",
                "        internal delegate bool Reader(RoutedEventArgs args, ref FerroInputEvent input, ref Visual? root);",
                "        internal delegate void Taker(RoutedEventArgs args, in FerroInputEvent input);",
                "        internal delegate void Giver(RoutedEventArgs args, ref FerroInputEvent input);", "",
                "        /// <summary>Those of an event of an application: only .NET reads its arguments. In a class of its own, for the programs that raise one.</summary>",
                "        internal static class OfApplication { internal static readonly InputArguments Plain = OfRoutedEventArgs(); }",
                "        /// <summary>Those of the package above, and the class they are in, which keeps their code.</summary>",
                "        internal static delegate*<Type, string?, InputArguments?> Above;", "        internal static Type? In;",
                "        private static InputArguments? Others(Type type, string? name) => Above == null ? null : Above(type, name);", ""]
    else:
        out += [f"namespace {package}", "{", "    internal static unsafe class InputArgumentsOfControls", "    {", "        /// <summary>The assembly below gets what it needs of this one: before the first object of a class of this assembly, before an event with arguments of this assembly is there, and",
                "        /// before markup or a theme gives an object. All of these call `Give`.</summary>",
                "        static InputArgumentsOfControls()", "        {", "            InputArguments.Above = &Of;", "            InputArguments.In = typeof(InputArgumentsOfControls);",
                "            global::FerroUI.DotNet.Generated.FerroUI_Controls_Classes.Add();", "        }", "", "        internal static void Give() { }", "",
                "        // `FerroCoercers`, for the types of this assembly.", *coercer_classes(coercers, True), ""]
    out += ["        /// <summary>What there is to know of a class of arguments: a program compiles the methods of those it uses.</summary>",
            f"        {'internal' if is_base else 'private'} static InputArguments? Of(Type type, string? name = null)", "        {",
            *([f"            if (name is {' or '.join(above)}) return Others(type, name);"] if is_base and above else []),
            # A statement for each: the compiler ahead of time leaves out what is after a comparison with a type the program does not have.
            *(f"            if ({f'name == "{entry["of"]}"' if "of" in entry else f'type == typeof({name})'}) return Of{name}();" for name, entry in sorted(own.items(), key=lambda one: "of" not in one[1])),
            f"            return {'Others(type, name)' if is_base else 'null'};", "        }"]
    for name, entry in own.items():
        given = entry.get("new", [])
        make = entry.get("make") or (f"input.HasPosition == 0 ? new {name}() : new {name}({made('last')})" if given == ["last?"] else f"new {name}({', '.join(made(part) for part in given)})")
        if entry.get("set"):
            make += " { " + ", ".join(f"{part.split()[0]} = {made(part)}" for part in entry["set"]) + " }"
        parts_of = "".join(part.format("last") for part in PARTS.values())
        pointer = f"if ({entry['from']} is {{ }} last) {{ {parts_of}}} " if "from" in entry else PARTS["pointer"].format("e") if "pointer" in given else ""
        # What `gives` names is written after this.
        words = pointer + "".join(read(part) for part in [*given, *entry.get("set", [])] if part != "last?" and part.split()[0] != entry.get("gives", " ").split(" ")[0])
        parts = [f"static (routedEvent, source, in input) => {make}",
                 "static (args, ref input, ref root) => " + (f"{{ if (args is not {name} e) return false; {words}return true; }}" if words else f"args is {name}")]
        cancel, change = entry.get("cancel"), entry.get("change", [])
        if cancel or change:
            takes = (f"if ((input.Handled & 2) != 0) e.{entry['stop']}; " if "stop" in entry else f"e.{cancel} = (input.Handled & 2) != 0; " if cancel else "")
            takes += "".join(f"e.{part.split()[0]} = {made(part)}; " for part in change)
            gives = f"if (e.{cancel}) input.Handled |= 2; " if cancel else ""
            gives += "".join(read(part) for part in change)
            if "gives" in entry:
                member, word = entry["gives"].split()
                gives += f"if (InputElement.ElementOf(input.{pascal(word)}) != e.{member}) (input.{pascal(word)}, input.Handled) = (InputElement.HandleOf(e.{member}), input.Handled | 4); "
            parts += [f"static (args, in input) => {{ if (args is not {name} e) return; {takes}}}", f"static (args, ref input) => {{ if (args is not {name} e) return; {gives}}}"]
        out += ["", f"        private static InputArguments Of{name}() => new(", *(f"            {part}," for part in parts[:-1]), f"            {parts[-1]});"]
    return "\n".join([*out, *(csharp_raw(table) if is_base else []), "    }", "}", ""])


def code(text: str) -> str:
    """Text with `code` as the XML of a comment."""
    parts = text.replace("&", "&amp;").replace("<", "&lt;").split("`")
    return "".join(f"<c>{part}</c>" if i % 2 else part for i, part in enumerate(parts))


# a type of a Rust function: C#
IMPORTED = {
    "isize": "nint", "f64": "double", "f32": "float", "i32": "int", "u32": "uint", "i64": "long", "u64": "ulong", "bool": "bool",
    "FerroHandle": "ulong", "FerroStatus": "int", "c_void": "void", "u8": "byte", "u16": "char", "c_char": "byte",
    "InputEvent": "FerroInputEvent", "AtomicU32": "uint", "AtomicBool": "bool", "AtomicU64": "ulong", "AtomicI64": "long", "usize": "nuint", "Record": "FerroRecord", "SlotProperty": "FerroSlotProperty", "Made": "FerroMade", "Released": "FerroReleased",
    "FerroDotNetApiTable": "FerroDotNetApiTableNative", "Bound": "nint",
    # What .NET has by its address only.
    "Binding": "void", "BindingPath": "void", "Link": "void", "FerroProperty": "void", "FerroObject": "void", "StyleBase": "void", "TypeInfo": "void",
    "Jobs": "void", "DispatcherFrame": "void", "DispatcherTimer": "void",
    "Form": "FerroObjectForm", "ObjectData": "void*", "Color": "void",
    # The structs with another name in C#.
    "FerroSignalTable": "FerroSignalTableNative", "FerroDotNetRing": "FerroDotNetRingNative",
}


@functools.cache
def rust_sources() -> list:
    """The sources of the C ABI and of the library of this package."""
    return [path.read_text(encoding="utf-8") for folder in ("src/FerroUI.CApi", "bindings/dotnet/native/src") for path in sorted((ROOT / folder).glob("*.rs"))]


@functools.cache
def callbacks() -> dict:
    """The callback types by their names."""
    named = r"^(?:pub(?:\(crate\))? )?type (\w+) =\s+(?:Option<)?(unsafe extern \"C\" fn\([^;]*?)>?;"
    return {name: rust for source in rust_sources() for name, rust in re.findall(named, source, re.M)}


def imported(rust: str) -> str:
    """The C# type of a type of a Rust function: an array behind a pointer is a pointer to its first item."""
    rust = rust.strip()
    if rust.startswith("Cell<"):
        # One number is no text.
        return "ushort" if rust == "Cell<u16>" else imported(rust[len("Cell<"):-1])
    if rust.startswith("Option<"):
        # A function that may be null.
        return imported(rust[len("Option<"):-1])
    rust = re.sub(r"\w+: ", "", callbacks().get(rust, rust))
    if rust.startswith("unsafe extern") or rust.startswith("extern"):
        arguments, _, returned = rust[rust.index("(") + 1:].partition(")")
        types = [imported(argument) for argument in arguments.split(",") if argument.strip()]
        returned = imported(returned.strip()[2:]) if "->" in returned else "void"
        return f"delegate* unmanaged[Cdecl]<{', '.join('byte' if kind == 'bool' else kind for kind in types + [returned])}>"
    pointer = re.match(r"\*(?:const|mut) (.*)", rust)
    if pointer:
        item = re.match(r"\[(\w+); \d+\]", pointer[1])
        return imported(item[1] if item else pointer[1]) + "*"
    # A type of a crate goes by its own name.
    rust = rust.rsplit("::", 1)[-1]
    return IMPORTED.get(rust, rust)


def once(pairs: list) -> dict:
    """An object of the table. A merge can leave an entry in it twice, of which only the last would count."""
    found = dict(pairs)
    if len(found) != len(pairs):
        twice = sorted({key for key, _ in pairs if sum(key == other for other, _ in pairs) > 1})
        raise SystemExit(f"{TABLE.name} has {', '.join(twice)} twice")
    return found


def name_of(text: str) -> str:
    return "@" + text if text in ("object", "this", "base", "lock", "event", "ref", "params", "string", "class", "out", "in", "namespace", "default") else text


def documentation(text: str, prefix: str) -> list:
    """The documentation above a Rust item as a summary."""
    lines = [line.strip()[3:].strip() for line in text.splitlines()]
    lines = lines[:lines.index("# Safety")] if "# Safety" in lines else lines
    # Links of the documentation of Rust are words here.
    text = re.sub(r"\[?`([^`]*)`\]?(?:\(crate::[^)]*\))?", r"`\1`", " ".join(line for line in lines if line and not re.fullmatch(r"\[`[^`]*`\]: \S+", line)))
    lines = wrap("<summary>" + code(text) + "</summary>", prefix + "/// ")
    return lines


def spans_of(rust: str, arguments: list, has_pointers: bool) -> tuple:
    """What a function takes with spans in place of memory and its length, and strings in place of texts, what it passes on, and what it
    pins, with what comes before that; no pins where it has other pointers and may not."""
    taken, passed, pins, before, at = [], [], [], [], 0
    while at < len(arguments):
        kind, argument = arguments[at].rsplit(" ", 1)
        length = re.fullmatch(r"(int|long) (\w*(?:[cC]ount|[lL]ength|[cC]apacity))", arguments[at + 1]) if at + 1 < len(arguments) else None
        if length and re.search(rf"\b{snake(argument.lstrip('@'))}: \*const c_char\b", rust):
            taken.append(f"string? {argument}")
            before.append(f"long __{length[2]} = 0;")
            pins.append(f"fixed (byte* __{argument.lstrip('@')} = {argument} is null ? default : FerroBound.Utf8({argument}, stackalloc byte[256], out __{length[2]})) ")
            passed += [f"__{argument.lstrip('@')}", f"{'(int)' if length[1] == 'int' else ''}__{length[2]}"]
            at += 2
            continue
        if re.fullmatch(r"(?:int|double|byte|ulong|char|Ferro\w+)\*", kind) and length:
            # The lengths of several blocks that share one follow the last of them: those have no spans.
            is_read = re.search(rf"\b{snake(argument.lstrip('@'))}: \*const", rust)
            taken.append(f"{'ReadOnlySpan' if is_read else 'Span'}<{kind[:-1]}> {argument}")
            pins.append(f"fixed ({kind} __{argument.lstrip('@')} = &MemoryMarshal.GetReference({argument})) ")
            passed += [f"__{argument.lstrip('@')}", f"{argument}.Length"]
            at += 2
            continue
        # What else is an address stays one, beside a text.
        if "*" in kind and kind != "void*" and not has_pointers and not re.search(r"\*const c_char\b", rust):
            return [], [], [], []
        taken.append(arguments[at].replace("[MarshalAs(UnmanagedType.U1)] ", ""))
        passed.append(argument)
        at += 1
    return taken, passed, pins, before


def uncleared(steps: list) -> list:
    """What stands above a member whose buffer for a text need not be cleared: it is written before it is read."""
    return ["    [System.Runtime.CompilerServices.SkipLocalsInit]"] if any("stackalloc byte[256]" in step for step in steps) else []


def with_spans(name: str, returned: str, rust: str, arguments: list, doc: list) -> list:
    """A function that takes memory and its length takes a span too, and one that takes a text and its length a string, so that who calls it
    needs no pointer. No span at all is null, an empty one is not."""
    if not re.search(r"\*(?:const|mut) (?:i32|f64|u8|u16|c_char|Ferro\w+)\b", rust):
        return []
    taken, passed, pins, before = spans_of(rust, arguments, False)
    call = f"{'' if returned == 'void' else 'return '}{name}({', '.join(passed)});"
    return ["", *doc, *uncleared(pins), f"    public static {returned} {name}({', '.join(taken)})", "    {", *(f"        {one}" for one in before), f"        {''.join(pins)}{call}", "    }"] if pins else []


def without_answer(name: str, returned: str, arguments: list) -> list:
    """A function that may answer with a change (`told`) without room for one: it calls for each."""
    taken = [argument.replace("[MarshalAs(UnmanagedType.U1)] ", "") for argument in arguments[:-1]]
    return ["", f"    /// <summary>The same, which has every change told before it returns.</summary>",
            f"    public static {returned} {name}({', '.join(taken)}) => {name}({', '.join(argument.rsplit(' ', 1)[1] for argument in taken)}, null);"]


def with_list(name: str, returned: str, rust: str, arguments: list, doc: list) -> list:
    """A function that gives a list (`FerroSlice`) returns the items too, and throws where it fails."""
    if returned != "int" or not arguments or not arguments[-1].startswith("FerroSlice* "):
        return []
    taken, passed, pins, before = spans_of(rust, arguments[:-1], True)
    if any("*" in argument and not argument.startswith("void*") for argument in taken):
        return []
    passed = [f"(void*){one}" if argument.startswith("void*") else one for one, argument in zip(passed, taken)] if len(passed) == len(taken) else passed
    taken = [re.sub(r"^void\* ", "nint ", argument) for argument in taken]
    return ["", *doc, f"    public static T[] {name}<T>({', '.join(taken)}) where T : unmanaged", "    {", *(f"        {one}" for one in before),
            "        FerroSlice items;", f"        {''.join(pins)}FerroNative.Check({name}({''.join(one + ', ' for one in passed)}&items));", "        return items.Take<T>();", "    }"]


# The line a function begins with that takes what .NET wrote itself (`take_first` in `changes.rs`).
TAKES_FIRST = "\n    crate::changes::take_first!();\n"


def guarded(name: str, returned: str, rust: str, arguments: list, doc: list, how: str, takes: bool) -> list:
    """A function that may run code of .NET (`guarded` of the table): what .NET wrote is there first, which it sees to itself with `takes`, and what that
    code threw is thrown here. Its status is checked, as that of an operation with `operation`, or given with `status`; with `numbers` the addresses of
    objects are numbers."""
    taken, passed, pins, before = spans_of(rust, arguments, True)
    if how == "numbers":
        how, passed = "", [f"(void*){one}" if f"void* {one}" in taken else one for one in passed]
        taken = [re.sub(r"^void\* ", "nint ", argument) for argument in taken]
    call = f"FerroImports.{name}({', '.join(passed)})"
    # Nothing is thrown through a call of FerroUI, so none of it needs a `finally`.
    kind, after = returned, "return result;" if returned != "void" else ""
    if rust.endswith("FerroStatus") and how != "status":
        returned, after = "void", "FerroNative.Check(result);" if not how else "if (result != 0) FerroBound.ThrowOperation(result);"
    return ["", *doc, *uncleared(pins), f"    public static {returned} {name}({', '.join(taken)})", "    {", *(f"        {one}" for one in before), f"        FerroElementBridge.{'Begin' if takes else 'Enter'}();",
            *([f"        {kind} result;"] if after and pins else []), f"        {''.join(pins)}{'result = ' if after and pins else f'{kind} result = ' if after else ''}{call};", "        FerroElementBridge.Leave();", *([f"        {after}"] if after else []), "    }"]


def enumerated(table: dict, doc: str, rust: str) -> str:
    """The C# type of a field: a number whose documentation names the constants it is one of (`FERRO_X_*`) is of their enumeration."""
    names = re.findall(r"`(FERRO_\w+_)\*`", doc) if rust == "i32" else []
    return next((entry["name"] for entry in table["enums"] if entry.get("prefix") in names), None) or imported(rust)


def csharp_imports(table: dict) -> str:
    functions, structs, calls = [], [], []
    item = r"((?:^ *///[^\n]*\n)+)(?:^ *#\[[^\n]*\n)*"
    for path, names in table["imports"].items():
        source = rust_cells() if ROOT / path == RUST_CELLS else rust_events(table) if ROOT / path == RUST_EVENTS else (ROOT / path).read_text(encoding="utf-8")
        for found in re.finditer(item + r"pub (struct|union) (\w+) \{\n(.*?)^\}", source, re.M | re.S):
            if not re.search(r"#\[repr\(C\b", found[0]) or names and found[3] not in names:
                continue
            # The members of a union lie at the same place.
            is_union = found[2] == "union"
            structs += documentation(found[1], "") + (["[StructLayout(LayoutKind.Explicit)]"] if is_union else []) + [f"public unsafe partial struct {imported(found[3])}", "{"]
            # A struct of FerroUI that is named here is all of its fields, also those FerroUI reads by functions.
            public = "(?:pub )?" if names else "pub "
            for doc, field, rust in re.findall(rf"((?:^ *///[^\n]*\n)*)^ *{public}(\w+): ((?:Option<)?unsafe extern[^)]*\)(?: -> [^,\n]+)?|.+),$", found[4], re.M):
                structs += [*(documentation(doc, "    ") if doc else []), f"    {'[FieldOffset(0)] ' if is_union else ''}public {enumerated(table, doc, rust)} {pascal(field)};"]
            structs += ["}", ""]
        for found in re.finditer(item + r'pub (?:unsafe )?extern "C" fn (ferro_(?:dotnet_)?(\w+))\(((?:(?!^\}).)*?)\)(?: -> ([^{\n)]+))? \{', source, re.M | re.S):
            if names and not any(fnmatch.fnmatchcase(found[2], name) for name in names):
                continue
            arguments = []
            for argument in re.findall(r"(\w+): ((?:unsafe extern[^)]*\)(?: -> \w+)?|[^,()]+))", found[4]):
                kind = imported(argument[1])
                arguments.append(("[MarshalAs(UnmanagedType.U1)] " if kind == "bool" else "") + f"{kind} {name_of(camel(argument[0]))}")
            returned = imported(found[5] or "c_void")
            functions += [""] + documentation(found[1], "    ")
            functions.append(f'    [LibraryImport(FerroNative.LibraryName, EntryPoint = "{found[2]}")]')
            # A function of this library says it itself: the names in the table are those of the C ABI, and this may have one of the same name.
            if found[3] in own_leaves():
                functions.append("    [SuppressGCTransition]")
            if returned == "bool":
                functions.append("    [return: MarshalAs(UnmanagedType.U1)]")
            functions.append(f"    public static partial {returned} {pascal(found[3])}({', '.join(arguments)});")
            if arguments and arguments[-1] == "ulong* told":
                functions += without_answer(pascal(found[3]), returned, arguments)
            functions += with_spans(pascal(found[3]), returned, found[4], arguments, documentation(found[1], "    "))
            functions += with_list(pascal(found[3]), returned, found[4], arguments, documentation(found[1], "    "))
            if found[3] in table["guarded"]:
                calls += guarded(pascal(found[3]), returned, f"{found[4]} {(found[5] or '').strip()}", arguments, documentation(found[1], "    "), table["guarded"][found[3]],
                                 TAKES_FIRST in source[found.end():source.index("\n}\n", found.end())])
    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_dotnet_bridge.py from the Rust source. Do not edit by hand.",
        "#nullable enable",
        "#pragma warning disable CS1591",
        "using System;",
        "using System.Runtime.InteropServices;",
        "",
        "namespace FerroUI.DotNet.Interop;",
        "",
        *structs,
        "/// <summary>What .NET calls of FerroUI beside the table of functions.</summary>",
        "public static unsafe partial class FerroImports",
        "{",
        *functions[1:],
        "}",
        "",
        "/// <summary>Those of them that may run code of .NET, whose exceptions they throw.</summary>",
        "public static unsafe class FerroCalls",
        "{",
        *calls[1:],
        "}",
        "",
    ])


SLOTS = ROOT / "bindings/dotnet/native/src/slots.rs"
PEERS = ROOT / "bindings/dotnet/native/src/managed_automation.rs"
CSHARP_KINDS = ROOT / "bindings/dotnet/src/FerroUI.Base/Runtime/ValueKinds.g.cs"
# The types of .NET for those of `kinds!`, and those .NET does not read where they lie: FerroUI has them in another form.
KIND_TYPES = {
    "f64": "double", "i32": "int", "i64": "long", "Color": "Media.Color", "HslColor": "Media.HslColor", "HsvColor": "Media.HsvColor", "FontWeight": "Media.FontWeight",
    "Decimal": "decimal", "Option<Decimal>": "decimal?", "Option<bool>": "bool?",
    "f32": "float", "u8": "byte", "i16": "short", "u16": "ushort", "u32": "uint", "u64": "ulong",
    "Option<DateTime>": "DateTime?", "Option<DateTimeOffset>": "DateTimeOffset?", "SignedDuration": "TimeSpan", "Option<SignedDuration>": "TimeSpan?", "Duration": "TimeSpan",
}
# The types of kinds that are in FerroUI.Controls, which has the entries for them itself.
KINDS_ELSEWHERE = ("GridLength", "SelectionMode")
KINDS_APART = ("Decimal", "Option<Decimal>", "Option<bool>", "DateTime", "Option<DateTime>", "DateTimeOffset", "Option<DateTimeOffset>", "SignedDuration", "Option<SignedDuration>")


def flags_of(source: str) -> int:
    """The first kind of flags in the table of Rust, which come after all others."""
    return int(re.search(r"^pub(?:\(crate\))? const FLAGS: u32 = (\d+);", source, re.M)[1])


def coercers_of(source: str) -> list[tuple[str, str, str]]:
    """The numbers of the kinds, their types in .NET and the functions a program has where it has a function that coerces values of the type (`coercers!`)."""
    return [(number, KIND_TYPES.get(rust, "Input." + rust if rust.startswith("XY") else rust), function)
            for number, rust, function in re.findall(r"^    (\d+) => (.+): (ferro_dotnet_coerces_\w+);$", source, re.M)]


def coercer_entries(coercers: list[tuple[str, str, str]], holder: str, is_elsewhere: bool) -> list[str]:
    """The entries of the type map: a program has one where it makes a function of the type `StyledPropertyMetadata.CoerceValue` has."""
    plain = ("double", "bool", "int", "decimal", "float", "byte", "short", "ushort", "uint", "ulong", "DateTime", "DateTimeOffset", "TimeSpan")
    space = "FerroUI.Controls." if is_elsewhere else "FerroUI."
    names = [(number, name if name.rstrip("?") in plain else space + name) for number, name, _ in coercers if (name in KINDS_ELSEWHERE) == is_elsewhere]
    return [f'[assembly: System.Runtime.InteropServices.TypeMap<FerroClassMap>("coerces {number}", typeof({holder}.Kind{number}), typeof(Func<FerroUI.FerroObject, {name}, {name}>))]'
            for number, name in names]


def coercer_classes(coercers: list[tuple[str, str, str]], is_elsewhere: bool) -> list[str]:
    """What the entries are."""
    return [f"        [Kind{number}] internal sealed class Kind{number} : FerroClass {{ public override void Enter() => FerroKinds.{function}(); }}"
            for number, name, function in coercers if (name in KINDS_ELSEWHERE) == is_elsewhere]


def csharp_kinds() -> str:
    """The kinds of the values both sides have in the same memory, from the table in Rust. The type of a length of a grid is in another assembly."""
    source = SLOTS.read_text(encoding="utf-8")
    kinds = re.findall(r"^    (\d+) => (.+),$", source[source.index("\nkinds! {"):], re.M)
    numbers = {rust: number for number, rust in kinds}
    # Those of which a program has only the ones it uses.
    by_use = re.findall(r"^    \d+ => (.+): (ferro_dotnet_kind_\w+);$", source, re.M)
    coercers = coercers_of(source)
    # Flags are enumerations of any assembly, which FerroUI has the names of (`FerroEnums`).
    flags = flags_of(source)
    known = [(number, KIND_TYPES.get(rust, rust)) for number, rust in kinds if rust not in ("ManagedObject", "Option<Ref<Control>>", "GridLength", "i64", "Duration") and int(number) < flags]
    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_dotnet_bridge.py from the Rust source. Do not edit by hand.",
        "#nullable enable",
        "using FerroUI.DotNet.Interop;",
        "",
        *coercer_entries(coercers, "FerroUI.FerroCoercers", False),
        "",
        "namespace FerroUI",
        "{",
        "    /// <summary>The kind the values of a type have in the slots of FerroUI (<c>slots.rs</c>).</summary>",
        "    internal static class ValueKind<TValue>",
        "    {",
        f"        internal const uint Object = {numbers['ManagedObject']}, Element = {numbers['Option<Ref<Control>>']}, Number = {numbers['i64']}, Length = {numbers['GridLength']}, Flags = {flags};",
        "",
        "        /// <summary>The kind of a type this assembly does not have, once it was asked for.</summary>",
        "        private static uint Given;",
        "",
        "        /// <summary>An object, unless both sides know a form of the values.</summary>",
        "        internal static uint Of",
        "        {",
        "            [MethodImpl(MethodImplOptions.AggressiveInlining)]",
        "            get => !typeof(TValue).IsValueType ? Object",
        *(f"                : typeof(TValue) == typeof({name}) ? {number}u" for number, name in known),
        "                : typeof(TValue).IsEnum || typeof(TValue) == typeof(long) ? Number : Given != 0 ? Given : Ask();",
        "        }",
        "        private static uint Ask() => Given = typeof(TValue).FullName == \"FerroUI.Controls.GridLength\" && OwnAssemblies.Contains(typeof(TValue)) ? Length : Object;",
        "",
        "        /// <summary>Has a program the library is linked into know what is done with the values of the type: before a property with them is registered.</summary>",
        "        internal static void Enter()", "        {", "            if (!FerroNative.IsLinked) return;",
        *(f"            if (typeof(TValue) == typeof({KIND_TYPES.get(rust, rust)})) FerroKinds.{function}();" for rust, function in by_use),
        "        }",
        "",
        "        /// <summary>Both sides have the values in the same form, or they are references.</summary>",
        "        internal static bool IsKnown",
        "        {",
        "            [MethodImpl(MethodImplOptions.AggressiveInlining)]",
        "            get => !typeof(TValue).IsValueType || Of != Object && !IsApart;",
        "        }",
        "",
        "        /// <summary>FerroUI has the values in a form of its own: .NET asks for them.</summary>",
        "        internal static bool IsApart",
        "        {",
        "            [MethodImpl(MethodImplOptions.AggressiveInlining)]",
        f"            get => Of is {' or '.join(numbers[name] for name in KINDS_APART)};",
        "        }",
        "    }",
        "",
        "    /// <summary>The functions that have a program know what is done with the values of a type (<c>slots.rs</c>).</summary>",
        "    internal static class FerroKinds",
        "    {",
        *(f"        [System.Runtime.InteropServices.DllImport(FerroNative.LibraryName, ExactSpelling = true)] internal static extern void {function}();" for function in [function for _, function in by_use] + [function for *_, function in coercers]),
        "    }",
        "",
        "    /// <summary>What has FerroUI ask .NET what a value is coerced to, by the kind of the values: a program the library is linked into has it for the types it makes a function",
        "    /// for that takes and gives one.</summary>",
        "    internal static class FerroCoercers",
        "    {",
        "        private static ulong s_entered;",
        "",
        "        /// <summary>FerroUI asks .NET from now on what the values of a property are coerced to, for the objects of a class.</summary>",
        "        internal static unsafe void Give(FerroProperty property, void* known, void* type, uint kind, int id)",
        "        {",
        "            if (FerroNative.IsLinked && (s_entered >> (int)kind & 1) == 0)",
        "            {",
        "                s_entered |= 1UL << (int)kind;",
        '                FerroClassMap.Enter("coerces " + kind.ToString(System.Globalization.CultureInfo.InvariantCulture));',
        "            }",
        "            // A function that takes more than an `FerroObject` can be in its place, and is of another type: a program is not known to have it when it is trimmed.",
        "            if (!FerroImports.PropertyCoerce(known, type, kind, id) && FerroNative.IsLinked && kind != 1)",
        '                throw new InvalidOperationException($"The function that coerces the values of {property} has to be one that takes an FerroObject.");',
        "        }",
        "",
        *coercer_classes(coercers, False),
        "    }",
        "}",
        "",
    ])


def lent(rust: str, entries: dict) -> dict | None:
    """The row of `lent` for a parameter that is the place of a struct with one."""
    return entries.get(rust.removeprefix("*mut ").rsplit("::", 1)[-1]) if rust.startswith("*mut ") else None


def csharp_lent(form: str, entry: dict) -> list:
    """The part of a class whose object has for one call the values of a struct that lies in FerroUI (`lent`): what makes the object of them, and what writes
    those back that the class lets others set. A property is `Type Name`, and its place the field with that name. An element is there as its address, and `record`
    says that the original is one."""
    space, _, name = entry["class"].rpartition(".")
    gets, sets = ([one.split(" ") for one in entry[key].split(", ")] for key in ("gets", "sets"))
    read = lambda kind, of: f"(FerroObject.At((nint)form->{of}) as {kind})!" if kind in entry.get("elements", "").split(", ") else f"*({kind}*)&form->{of}"
    return [f"namespace {space}", "{", f"    public unsafe partial {'record' if entry.get('record') else 'class'} {name}", "    {", "        /// <summary>The object of what lies there for a call.</summary>",
            f"        internal {name}({form}* form) => ({', '.join(of for _, of in gets + sets)}) = ({', '.join(read(kind, of) for kind, of in gets + sets)});", "",
            "        /// <summary>Puts there what was set.</summary>",
            f"        internal void Into({form}* form) => ({', '.join(f'*({kind}*)&form->{of}' for kind, of in sets)}) = ({', '.join(of for _, of in sets)});", "    }", "}", ""]


def csharp_answers(entries: dict, lent_out: dict) -> str:
    """What FerroUI calls of a class of .NET (`answers` of the table), from the struct of Rust with the addresses: each member gets the
    objects it is about (`ObjectData`), and what it throws goes to who made the call that led here. One with an object and the place of a struct of `lent` calls
    the function of an application the object is, with an object of what lies there."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from the Rust source</auto-generated>", "#nullable enable", "using System;",
           "using System.Runtime.CompilerServices;", "using System.Runtime.InteropServices;", "using FerroUI.DotNet.Interop;", ""]
    for path, classes in entries.items():
        source = (ROOT / path).read_text(encoding="utf-8")
        for struct, name in classes.items():
            body = re.search(rf"^pub struct {struct} \{{\n(.*?)^\}}", source, re.M | re.S)[1]
            fields = re.findall(r"((?:^ *///[^\n]*\n)+) *pub (\w+): (unsafe extern[^;]*?\)(?: -> [^;\n]*?)?),$", body, re.M | re.S)
            space, _, name = name.rpartition(".")
            out += [f"namespace {space}", "{", f"    internal static unsafe partial class {name}", "    {", f"        static {name}()", "        {",
                    f"            var calls = new {struct} {{ {', '.join(f'{pascal(field)} = &Call{pascal(field)}' for _, field, _ in fields)} }};",
                    f"            FerroImports.{struct}(&calls);", "        }", "",
                    "        private static object? ObjectOf(void* data) => data == null ? null : GCHandle.FromIntPtr((nint)data).Target;"]
            for text, field, rust in fields:
                arguments, _, returned = rust[rust.index("(") + 1:].partition(")")
                kinds = [argument.strip() for argument in arguments.split(",") if argument.strip()]
                returned = returned.replace("->", "").strip()
                taken = ", ".join(f"{'byte' if kind == 'bool' else imported(kind)} a{i}" for i, kind in enumerate(kinds))
                given = lent(kinds[-1], lent_out) if kinds else None
                call = f"{pascal(field)}({', '.join(f'ObjectOf(a{i})' if kind == 'ObjectData' else f'default(FerroHeld).Read(in *a{i}, 0)' if kind == '*const Form' else f'a{i} != 0' if kind == 'bool' else f'a{i}' for i, kind in enumerate(kinds))})"
                step = f"{call};" if not returned else f"return {call} ? (byte)1 : (byte)0;" if returned == "bool" else f"return {call};"
                if given:
                    space_of = given["class"].rpartition(".")[0]
                    step = f"if (default(FerroHeld).Read(in *a0, 0) is {space_of}.{given['calls']} known) {{ var lent = new {given['class']}(a1); known(lent); lent.Into(a1); }}"
                out += ["", *documentation(text, "        "), "        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]",
                        f"        private static {'byte' if returned == 'bool' else imported(returned) if returned else 'void'} Call{pascal(field)}({taken})", "        {",
                        f"            try {{ {step} }}", f"            catch (Exception e) {{ FerroElementBridge.Failed(e);{' return 0;' if returned else ''} }}", "        }"]
            out += ["    }", "}", ""]
    for form, entry in lent_out.items():
        out += csharp_lent(form, entry)
    return "\n".join(out)


# An event of an object with resources: the type of its handler, what FerroUI tells for it (`ferro_dotnet_resources_watch`), and what the handlers get.
RESOURCE_EVENTS = {
    "ResourcesChanged": ("EventHandler<ResourcesChangedEventArgs>", 1, "new(number)"),
    "ActualThemeVariantChanged": ("EventHandler", 2, "EventArgs.Empty"),
    "OwnerChanged": ("EventHandler", 4, "EventArgs.Empty"),
}


def csharp_resources(table: dict, package: str) -> str:
    """The members about resources that a class has beside others (`resources` of the table): FerroUI has the resources and the owner, and tells
    who listens. `keeps` is where the class has the handlers and its dictionary. A list or a dictionary of .NET whose items are FerroUI's is `Type Name[]`, or
    `Type Name[ThemeVariant]` for one with something for each variant."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable",
           "using System;", "using System.Collections.Generic;", "using FerroUI.Controls;", "using FerroUI.Styling;", "using FerroUI.DotNet.Interop;", ""]
    if package == "FerroUI.Base":
        out += ["namespace FerroUI.Controls", "{", "    /// <summary>One that is told when its resources (1), its variant (2) or its owner (4) change.</summary>",
                "    internal interface IResourceListener", "    {", "        void Told(int what, int number);", "    }", "}", ""]
    notify = "=> FerroCalls.ResourcesNotify((void*)NativeAddress);"
    for name, entry in table["resources"][package].items():
        space, _, name = name.rpartition(".")
        members, events = entry["members"], [event for event in entry["members"] if event in RESOURCE_EVENTS]
        keeps = entry.get("keeps", "")
        place = (lambda event: f"{keeps}.{event}") if keeps else (lambda event: "_" + camel(snake(event)))
        there = (lambda event: place(event).replace("Extra", "_extra?")) if keeps else place
        out += [f"namespace {space}", "{", f"    public unsafe partial class {name}{' : IResourceListener' if events else ''}", "    {"]
        if events and not keeps:
            out += [f"        private {RESOURCE_EVENTS[event][0]}? {place(event)};" for event in events] + [""]
        if "Resources" in members:
            known = "Extra.Resources" if keeps else "_resources"
            out += ["        public IResourceDictionary Resources", "        {",
                    f"            get => {there('Resources') if keeps else known} ?? ({known} = NativeResources.Give<IResourceDictionary>(this, new ResourceDictionary()));",
                    f"            set {{ if (!ReferenceEquals({known}, value)) {known} = NativeResources.Give(this, value); }}", "        }",
                    "        bool IResourceNode.HasResources => FerroCalls.HasResources((void*)NativeAddress);", ""]
        for member in members:
            if member == "HasResources":
                out += [f"        public {entry['is']}bool HasResources => FerroCalls.HasResources((void*)NativeAddress);", ""]
            if member == "ActualThemeVariant":
                out += [f"        public ThemeVariant {member} => NativeResources.VariantOf(this);", ""]
            if member.startswith("TryGetResource"):
                key, theme, value = member[len("TryGetResource("):-1].split(",")
                out += [f"        public {entry.get('is', '')}bool TryGetResource(object {key}, ThemeVariant? {theme}, out object? {value})",
                        f"            => NativeResources.Find(this, NativeResources.{'Host' if 'ResourcesChanged' in members else 'Provider'}, {key}, {theme}, out {value});", ""]
            if listed := re.fullmatch(r"(\w+) (\w+)\[(\w*)\]", member):
                kind, member, by = listed.groups()
                out += [f"        public {f'IDictionary<{by}, {kind}>' if by else f'IList<{kind}>'} {member} => field ??= NativeResources.{'ByVariant' if by else 'ListOf'}<{kind}>(this);", ""]
        for event in events:
            kind, what, _ = RESOURCE_EVENTS[event]
            out += [f"        public event {kind}? {event}", "        {",
                    f"            add {{ if ({there(event)} == null) FerroCalls.ResourcesWatch((void*)NativeAddress, {what}); {place(event)} += value; }}",
                    f"            remove {{ {f'if (_extra != null) _extra.{event}' if keeps else place(event)} -= value; }}", "        }", ""]
        if events:
            out += ["        void IResourceListener.Told(int what, int number)", "        {",
                    *(f"            if (what == {RESOURCE_EVENTS[event][1]}) {there(event)}?.Invoke(this, {RESOURCE_EVENTS[event][2]});" for event in events), "        }", ""]
        if "ResourcesChanged" in members:
            out += [f"        void IResourceHost.NotifyHostedResourcesChanged(ResourcesChangedEventArgs e) {notify}"]
        if "ILogical" in members:
            out += [f"        void global::FerroUI.LogicalTree.ILogical.NotifyResourcesChanged(ResourcesChangedEventArgs e) {notify}"]
        if "OwnerChanged" in members:
            out += ["        public IResourceHost? Owner => NativeResources.OwnerOf(this);",
                    "        void IResourceProvider.AddOwner(IResourceHost owner) => NativeResources.SetOwner(this, owner, isAdded: true);",
                    "        void IResourceProvider.RemoveOwner(IResourceHost owner) => NativeResources.SetOwner(this, owner, isAdded: false);"]
        out += ["    }", "}", ""]
        if keeps:
            out += csharp_extra([("IResourceDictionary", "Resources"), *((RESOURCE_EVENTS[event][0], event) for event in events)])
    return "\n".join(out)


def csharp_plain(table: dict) -> str:
    """The plain values both sides have in the same form, by the number of their kind, from the list of Rust (`kinds!`)."""
    source = (ROOT / "bindings/dotnet/native/src/slots.rs").read_text(encoding="utf-8")
    body = re.search(r"^kinds! \{\n(.*?)^\}", source, re.M | re.S)[1]
    kinds = [(int(kind), KIND_TYPES.get(name, name).removeprefix("Media.")) for kind, name in re.findall(r"(\d+) => (\w+),", body) if name not in table["not_plain"] and int(kind) < flags_of(source)]
    return "\n".join([
        "// <auto-generated>scripts/generate_dotnet_bridge.py, from the Rust source</auto-generated>", "#nullable enable", "using FerroUI.Media;", "", "namespace FerroUI", "{",
        "    /// <summary>The plain values both sides have in the same form, by the number of their kind.</summary>", "    internal static unsafe class PlainValues", "    {",
        "        /// <summary>The value of a kind at an address, null for another kind.</summary>", "        internal static object? Read(int kind, void* at) => kind switch", "        {",
        *(f"            {kind} => *({name}*)at," for kind, name in kinds), "            _ => null,", "        };", "",
        "        /// <summary>Writes a value where it is one of them: its kind, else 0.</summary>", "        internal static int Write(object value, void* to)", "        {", "            switch (value)", "            {",
        # Of the kinds with one type of .NET it is the first.
        *(f"                case {name} known: *({name}*)to = known; return {kind};" for at, (kind, name) in enumerate(kinds) if name not in [other for _, other in kinds[:at]]), "                default: return 0;", "            }", "        }", "    }", "}", ""])


def csharp_described(table: dict) -> str:
    """The objects written as numbers (`described` of the table): by the kind, what is read in its order, and what the constructor takes of it. One with
    a name is a part of others; `Next` is a number, `#` a member of an enumeration, `[]` as many as the number before them says, and `?` one that is there
    where the number before it says so. In braces are properties, and after `=` is what makes it where that is no constructor. The other way is `written`: by the
    kind, the type, and the numbers of `it`; one with a name is a part of others here too."""
    def one(kind: str) -> str:
        return "numbers[at++]" if kind == "Next" else f"({kind[1:]})(int)numbers[at++]" if kind[0] == "#" else f"{kind}(numbers, ref at)"

    def read(part: str) -> list:
        name, kind = part.split(":")
        if kind.endswith("[]"):
            return [f"var {name} = new {table['described'][kind[:-2]][0]}[(int)numbers[at++]];", f"for (int i = 0; i < {name}.Length; i++) {name}[i] = {one(kind[:-2])};"]
        if kind.endswith("?"):
            return [f"var {name} = numbers[at++] == 0 ? default({table['described'][kind[:-1]][0]}?) : {one(kind[:-1])};"]
        return [f"var {name} = {one(kind)};"]

    def made(name: str, takes: str) -> str:
        return takes[1:] if takes[0] == "=" else f"new {name} {takes}" if takes[0] == "{" else f"new {name}({takes})"

    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "namespace FerroUI.Media", "{",
           "    /// <summary>Brushes, effects, transforms and settings as numbers (<c>described.rs</c>, <c>described</c> of <c>bridge.json</c>).</summary>",
           "    internal static class Described", "    {", "        /// <summary>What the numbers describe, null for nothing.</summary>",
           "        internal static object? Read(ReadOnlySpan<double> numbers)", "        {", "            int at = 0;", "            if (numbers.IsEmpty) return null;",
           "            switch ((int)numbers[at++])", "            {"]
    parts = ["                default: return null;", "            }", "        }"]
    for kind, (name, reads, takes) in table["described"].items():
        body = [*(line for part in reads.split() for line in read(part)), f"return {made(name, takes)};"]
        if kind.isdigit():
            out += [f"                case {kind}:", "                {", *(f"                    {line}" for line in body), "                }"]
        else:
            parts += ["", f"        private static {name} {kind}(ReadOnlySpan<double> numbers, ref int at)", "        {", *(f"            {line}" for line in body), "        }"]
    kinds = {kind: written for kind, written in table["written"].items() if kind.isdigit()}
    parts += ["", "        /// <summary>The numbers of a brush or a pen that does not change (<c>written</c> of <c>bridge.json</c>), none for one that has more than numbers say.</summary>",
              "        internal static double[] Write(object value) => value switch", "        {", *(f"            {name} it => [{kind}, {numbers}]," for kind, (name, numbers) in kinds.items()), "            _ => [],", "        };",
              *(f"        internal static double[] {kind}({name} it) => [{numbers}];" for kind, (name, numbers) in table["written"].items() if kind not in kinds)]
    return "\n".join(out + parts + ["    }", "}", ""])


# How a text of a path is read, by what it is.
TEXTS = {
    "Text": "texts[at++]", "Flag": 'texts[at++] != ""', "Number": "int.Parse(texts[at++], CultureInfo.InvariantCulture)",
    "Texts": "texts.AsSpan(at + 1, int.Parse(texts[at], CultureInfo.InvariantCulture)).ToArray()", "Type": "ExpressionNodeFactory.LookupType(types, texts[at++], texts[at++])",
    "Property": "Attached(ExpressionNodeFactory.LookupType(types, texts[at++], texts[at++]), texts[at++])",
}


def csharp_path_nodes(table: dict) -> str:
    """The nodes of the expression of a binding (`path_nodes` of the table): by what a node is (`managed_paths.rs`), its class, what is read for it in its
    order, and what the constructor takes of it."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "#pragma warning disable IL2026, IL3050",
           "using FerroUI.Controls;", "using FerroUI.Data.Core.ExpressionNodes;", "using FerroUI.Data.Core.ExpressionNodes.Reflection;", "using FerroUI.Data.Core.Parsers;", "", "namespace FerroUI.Data", "{",
           "    internal static partial class BindingPaths", "    {", "        /// <summary>The node at a place among the texts of a path, which is the place after it then.</summary>",
           "        private static ExpressionNode NodeOf(string[] texts, ref int at, Func<string?, string, Type?>? types, INameScope? names)", "        {", "            switch (texts[at++])", "            {"]
    for what, (name, reads, takes) in table["path_nodes"].items():
        out += [f'                case "{what}":', "                {"]
        for part, kind in (one.split(":") for one in reads.split()):
            out += [f"                    var {part} = {TEXTS[kind]};", *([f"                    at += 1 + {part}.Length;"] if kind == "Texts" else [])]
        out += [f"                    return new {name}({takes});", "                }"]
    return "\n".join(out + ["                default: throw new InvalidOperationException($\"No node of a path: {texts[at - 1]}\");", "            }", "        }", "    }", "}", ""])


def csharp_themes(themes: dict, kinds: set) -> str:
    """The themes that are one of FerroUI and nothing more (`themes` of the table): whether it has other members, what it is, and the classes
    only it has. The first use of one (`kinds` has their names) has FerroUI know it, and the classes of the controls, as a theme has flyouts."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable",
           "using System;", "using FerroUI.DotNet.Interop;"]
    for name, (is_part, text, *parts) in themes.items():
        space, _, name = name.rpartition(".")
        out += ["", f"namespace {space}", "{", f"    /// <summary>{text}</summary>",
                f"    public {'partial class ' + name if is_part else f'sealed class {name} : global::FerroUI.Styling.Styles'}", "    {",
                *([f"        static {name}()", "        {", f"            _ = FerroThemes.{kind};", "            global::FerroUI.Controls.InputArgumentsOfControls.Give();", "        }", ""] if (kind := name.removesuffix("Theme")) in kinds else []),
                f"        public {name}(IServiceProvider? sp = null) {{ }}", "    }",
                *(line for part in parts for line in ("", f"    public partial class {part}", "    {", f"        static {part}() => _ = FerroThemes.{kind};", "    }")), "}"]
    return "\n".join(out + [""])


API_TABLE = ROOT / "bindings/dotnet/native/src/api_table.rs"
CSHARP_TABLE = ROOT / "bindings/dotnet/src/FerroUI.DotNet.Interop/Generated/FerroApiTable.g.cs"
# What the table has by another name in C#; a callback is an address.
TABLE_TYPES = {"ManagedCallbacks": "FerroManagedCallbacks", "bool": "byte"}


def table_type(rust: str) -> str:
    rust = rust.strip()
    pointer = re.match(r"\*(?:const|mut) (.*)", rust)
    if pointer:
        # An array of weak handles is one of numbers in C#.
        return "nint*" if pointer[1] == "*mut c_void" else table_type(pointer[1]) + "*"
    return TABLE_TYPES.get(rust) or ("void*" if re.match(r"Ferro\w+Fn$", rust) else IMPORTED[rust])


@functools.cache
def own_leaves() -> frozenset:
    """The leaves of the library of this package, which say so themselves (`leaf` in `managed.rs`); its tests hold them to it."""
    said = r'^pub (?:unsafe )?extern "C" fn ferro_(?:dotnet_)?(\w+)\((?:(?!^\}).)*?\)(?: -> [^{\n]+)? \{\n    let _leaf = (?:crate::managed::)?leaf\(\);'
    return frozenset(name for source in rust_sources() for name in re.findall(said, source, re.M | re.S))


def leaves(table: dict) -> frozenset:
    """The functions .NET calls without telling its collector: those of the C ABI are in the table."""
    return own_leaves() | set(table["leaves"])


def csharp_table(table: dict) -> str:
    """The table of functions, from the struct of Rust. A leaf calls nothing of .NET and takes no time worth a transition."""
    source = API_TABLE.read_text(encoding="utf-8")
    version = re.search(r"FERRO_DOTNET_API_TABLE_VERSION: u32 = (\d+);", source)[1]
    source = source[source.index("pub struct FerroDotNetApiTable {"):]
    functions = dict(re.findall(r"^    (\w+): (?:\w+::)*(ferro_\w+),$", source[source.index("static API_TABLE"):], re.M))
    fields, calls, linked, short_ones, short = [], [], [], [], leaves(table)
    for name, arguments, returned in re.findall(r"^    pub (\w+): (?:unsafe )?extern \"C\" fn\((.*?)\)(?: -> ([^;]*?))?,$", source[:source.index("\n}\n")], re.M | re.S):
        types = [table_type(argument) for argument in arguments.split(",") if argument.strip()]
        result, field, function = table_type(returned or "c_void"), f"_{camel(name)}", functions[name]
        convention = "Cdecl, SuppressGCTransition" if name in short else "Cdecl"
        names = [f"a{at}" for at in range(len(types))]
        declared, given = ", ".join(f"{one} {called}" for one, called in zip(types, names)), ", ".join(names)
        access = "internal" if "FerroManagedCallbacks*" in types else "public"
        fields.append(f"    private readonly delegate* unmanaged[{convention}]<{', '.join([*types, result])}> {field};")
        calls.append(f"    [MethodImpl(MethodImplOptions.AggressiveInlining)] {access} {result} {pascal(name)}({declared}) {'{ if (FerroAbi.IsLinked) Linked.' + function + '(' + given + '); else ' + field + '(' + given + '); }' if result == 'void' else '=> FerroAbi.IsLinked ? Linked.' + function + '(' + given + ') : ' + field + '(' + given + ');'}")
        # Compiled as it runs, a method that names a function the collector is not told about has it looked for at once, called or not: such a one has a
        # method of its own, which only a program the library is linked into calls.
        if name in short:
            linked.append(f"        internal static {result} {function}({declared}) => Leaf.{function}({given});")
            short_ones.append(f"        [DllImport(FerroNative.LibraryName, ExactSpelling = true), SuppressGCTransition] internal static extern {result} {function}({declared});")
        else:
            linked.append(f"        [DllImport(FerroNative.LibraryName, ExactSpelling = true)] internal static extern {result} {function}({declared});")
    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_dotnet_bridge.py from the Rust source. Do not edit by hand.",
        "using System.Runtime.CompilerServices;",
        "using System.Runtime.InteropServices;",
        "using FerroAbi = FerroUI.Abi.FerroUI_DotNet_Interop.FerroAbi;",
        "",
        "namespace FerroUI.DotNet.Interop;",
        "",
        "/// <summary>The table of functions of the library (`FerroDotNetApiTable`). In a program the library is linked into, the members call the functions",
        "/// themselves (`FerroAbi.IsLinked`), and there is no table.</summary>",
        "[StructLayout(LayoutKind.Sequential)]",
        "public unsafe struct FerroDotNetApiTableNative",
        "{",
        "    /// <summary>The version of the table this assembly is written for (`FERRO_DOTNET_API_TABLE_VERSION`).</summary>",
        f"    internal const uint Expected = {version};",
        "    public readonly uint Version;",
        "    public readonly uint StructSize;",
        *fields,
        "",
        *calls,
        "",
        "    private static class Linked",
        "    {",
        *linked,
        "    }",
        "",
        "    private static class Leaf",
        "    {",
        *short_ones,
        "    }",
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
    """The constants of an enumeration (`enums`) with their documentation and values. With `from` they are those from one to another in the source, and
    `without` are the parts of their names that say only what they are of."""
    kind = "u64" if entry.get("flags") else entry.get("type", "i32")
    source = "\n".join((ROOT / path).read_text(encoding="utf-8") for path in entry["of"])
    found = re.findall(rf"((?:^///[^\n]*\n)*)^(?:pub(?:\(crate\))? )?const {entry.get('prefix', '')}([A-Z]\w*): {kind} = ((?:1 << )?-?\d+);", source, re.M)
    if "from" in entry:
        names = [name for _, name, _ in found]
        found = found[names.index(entry["from"][0]):names.index(entry["from"][1]) + 1]
        found = [(doc, re.sub(entry.get("without", "$^"), "", name), value) for doc, name, value in found]
    return [(doc, "".join(WORDS.get(part, part) for part in (word.capitalize() for word in name.split("_"))), value.replace("1 <<", "1UL <<")) for doc, name, value in found]


GENERATED = ["// <auto-generated/>", "// Generated by scripts/generate_dotnet_bridge.py from the Rust source. Do not edit by hand.", "#nullable enable", "#pragma warning disable CS1591"]


def csharp_shared(table: dict) -> str:
    """The enumerations of the constants of Rust, the records of a frame in shared memory, and the functions FerroUI has the address of."""
    out = [*GENERATED, "using System;", "using System.Runtime.CompilerServices;", "using System.Runtime.InteropServices;", "using FerroAbi = FerroUI.Abi.FerroUI_DotNet_Interop.FerroAbi;", "", "namespace FerroUI.DotNet.Interop;", ""]
    for entry in table["enums"]:
        members = constants(entry)
        out += [f"/// <summary>{code(entry['doc'])}</summary>", *(["[Flags]"] if entry.get("flags") else []), f"public enum {entry['name']}{' : ulong' if entry.get('flags') else ''}", "{"]
        if entry.get("flags"):
            out.append("    None = 0,")
        for doc, name, value in members:
            out += [*(documentation(doc, "    ") if doc else []), f"    {name} = {value},"]
        out += ["}", "", *csharp_failures(entry)]
    return "\n".join([*out, *csharp_library(table["library"]), *csharp_culture(), *csharp_frames(), "", *csharp_entries(table), *csharp_offers(table)]) + "\n"


def csharp_failures(entry: dict) -> list:
    """What a status is in .NET (`throws`: the exception by the name of the status, with what comes before its message, and `*` for all others), and the functions of the
    generated code whose failures are others (`others`)."""
    if "throws" not in entry:
        return []

    def made(thrown: str) -> str:
        kind, _, first = thrown.partition(": ")
        return f"new {kind}({first + ', ' if first else ''}message)"

    def choice(throws: dict) -> list:
        return [f"            {'_' if name == '*' else entry['name'] + '.' + name} => {made(thrown)}," for name, thrown in throws.items()]
    out = ["unsafe partial class FerroNative", "{", "    /// <summary>What a status is with the text that came with it.</summary>", "    public static Exception Failure(int status, string? message)",
           f"        => ({entry['name']})status switch", "        {", *choice(entry["throws"]), "        };", "}", "", "unsafe partial class FerroBound", "{"]
    for name, throws in entry["others"].items():
        found = "if (status != 0 && FerroNative.Failure(status) is { Message: var message }) throw"
        some = choice({name: thrown for name, thrown in throws.items() if name != "doc"})
        out += [f"    /// <summary>Throws what a status is where it says that {throws['doc']}.</summary>", f"    public static void {name}(int status)", "    {",
                *([f"        {found} (Exception)(({entry['name']})status switch", "        {", *some, "        });"] if len(some) > 1 else [f"        {found} {made(throws['*'])};"]), "    }", ""]
    return [*out[:-1], "}", ""]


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
    handle comes first; with `answer` it returns nothing, and that is the answer, as `fails` is where it threw. `once` lets go of the object
    before it is called, `without` are the parameters that does not take, `first` is done before that, and a kind of `as` that is a function makes the value. `open` is the name the address has for generated code.

    One with `raises` is a kind of event of its class: `calls` takes `takes` and raises each of the events, which are written as `type: arguments`, and `of` makes the
    object that subscribes to it (`FerroEvent.cs`). Where the function gives something it is what its one event gives."""
    out, events = [], {}
    for entry in table["entries"]:
        rust = callbacks().get(entry["type"], entry["type"])
        arguments, _, returned = rust[rust.index("(") + 1:].partition(")")
        returned = imported(returned.strip()[2:]) if "->" in returned else "void"
        arguments = [(name_of(camel(name)), imported(kind)) for name, kind in re.findall(r"(\w+): ([^,]+)", arguments)]
        taken = ", ".join(f"{'byte' if kind == 'bool' else kind} {name}" for name, kind in arguments)
        passed, at = [], 1 if entry.get("object") else 0
        while at < len(arguments):
            name, kind = arguments[at]
            if name in entry.get("without", ()):
                at += 1
                continue
            has_length = at + 1 < len(arguments) and re.fullmatch(r"\w*(?:count|length)", arguments[at + 1][0], re.I)
            as_type = entry.get("as", {}).get(name)
            span = f"new ReadOnlySpan<{kind[:-1]}>({name}, (int){arguments[at + 1][0]})" if has_length else name
            passed.append(span if has_length and not as_type else f"{as_type}({span})" if as_type and "." in as_type else f"({as_type}){name}" if as_type else f"{name} != 0" if kind == "bool" else name)
            at += 2 if has_length else 1
        held = f"GCHandle.FromIntPtr((nint){arguments[0][0]})" if entry.get("object") else ""
        target = "" if not entry.get("object") else "target." if entry.get("once") else f"({held}.Target as {entry['object']})?."
        call, answer = f"{target}{entry['calls']}({', '.join(passed)})", entry.get("answer", "0")
        before = f"var held = {held}; var target = ({entry['object']})held.Target!; held.Free(); " if entry.get("once") else ""
        before += f"{entry['first']}(); " if "first" in entry else ""
        gives = returned != "void" and "answer" not in entry
        call += f" ?? {answer}" if gives and entry.get("object") else ""
        out += [f"unsafe partial class {entry['in']}", "{", "    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]",
                f"    private static {'byte' if returned == 'bool' else returned} {entry['name']}({taken})", "    {",
                f"        try {{ {before}{'return ' if gives else ''}{call}{' ? (byte)1 : (byte)0' if gives and returned == 'bool' else ''}; }}",
                f"        catch (Exception e) {{ {entry.get('failed', 'FerroElementBridge.Failed')}(e); }}", *([] if returned == "void" else [f"        return {entry.get('fails', answer)};"]), "    }"]
        if "open" in entry:
            out += ["", f"    /// <summary>The address of <see cref=\"{entry['name']}\"/>.</summary>", f"    public static void* {entry['open']} => ({imported(entry['type'])})&{entry['name']};"]
        if "raises" in entry:
            raised = {name: row.split(": ", 1) for name, row in entry["raises"].items()}
            events.setdefault(entry["in"], []).extend(raised)
            says = [f"    public {returned} {entry['calls']}({entry.get('takes', '')}) => {name}?.Invoke({given}) ?? {answer};" for name, (_, given) in raised.items()] if gives else [
                f"    public void {entry['calls']}({entry.get('takes', '')})", "    {", *(f"        {name}?.Invoke({given});" for name, (_, given) in raised.items()), "    }"]
            out += ["", *(f"    public event {kind}? {name};" for name, (kind, _) in raised.items()), *says, "",
                    "    /// <summary>The one an object has, which subscribes when it is asked for the first time: the object, its handle and the function of the event.</summary>",
                    f"    public static {entry['in']} {entry['of']}(ref {entry['in']}? held, object owner, ulong handle, delegate*<ulong, void*, void*, void*, ulong*, int> subscribe)",
                    f"        => held ??= new(owner, handle, subscribe, ({imported(rust)})&{entry['name']});"]
        out += ["}", ""]
    for name, all_of in events.items():
        out += [f"unsafe partial class {name}", "{", "    /// <summary>Somebody hears one of the events.</summary>", f"    public bool IsHeard => {' || '.join(f'{event} != null' for event in all_of)};", "}", ""]
    return out[:-1]


def csharp_library(entry: dict) -> list:
    """Where the library of FerroUI may be (`library`), in this order: what is given by a variable of the environment, the program itself, which is known by a
    function of it, the folders of an application, the one the platform finds by its name, and those of the builds in a folder above the application. A path
    has `{application}` or `{folder}`, `{current}`, `{runtime}` and the name of the file in it."""
    words = {"{program}": "{Program}", "{name}": "{LibraryName}", "{runtime}": "{RuntimeInformation.RuntimeIdentifier}", "{current}": "{Environment.CurrentDirectory}"}

    def paths(of: str) -> list:
        return [f'        $"{re.sub("{[a-z]+}", lambda word: words.get(word[0], word[0]), path)}",' for path in entry[of]]
    given = " ?? ".join('Environment.GetEnvironmentVariable("' + name + '")' for name in entry["given"])
    return ["unsafe partial class FerroNative", "{", f"    /// <summary>{code(entry['doc'])}</summary>", '    public const string LibraryName = "' + entry["name"] + '";',
            '    private const string Package = "' + entry["package"] + '", Variable = "' + entry["given"][0] + '", Program = "__Internal", ProgramHas = "' + entry["program"] + '";',
            f"    private static string? Given => {given};", "    private static string[] Places(string application, string file) =>", "    [", *paths("places"), "    ];",
            "    private static string[] Builds(string folder, string file) =>", "    [", *paths("builds"), "    ];", "}", ""]


CULTURE = ROOT / "bindings/dotnet/native/src/managed_culture.rs"


def csharp_culture() -> list:
    """What FerroUI takes of the conventions of .NET, in the order it reads them."""
    source, words = CULTURE.read_text(encoding="utf-8"), {"Nan": "NaN", "Am": "AM", "Pm": "PM"}
    out = ["public static partial class FerroCulture", "{", "    // In the order `managed_culture.rs` reads them."]
    for function, kind in (("numbers_of", "NumberFormatInfo"), ("dates_of", "DateTimeFormatInfo")):
        body = source[source.index(f"fn {function}("):]
        members = ["".join(words.get(part.capitalize(), part.capitalize()) for part in name.split("_")) for name in re.findall(r"^    info\.set_(\w+)\(", body[:body.index("\n}\n")], re.M)]
        out += [f"    private static object[] ValuesOf(System.Globalization.{kind} of) =>", "    [", *(f"        of.{member}," for member in members), "    ];"]
    return [*out, "}", ""]


def constant_words(name: str) -> str:
    """The words of a constant as the functions of Rust have them, by its name in C# (`WORDS`)."""
    known = {word: written.lower() for written, word in WORDS.items()}
    return "_".join(known.get(word, word.lower()) for word in re.findall("|".join(sorted(known, key=len, reverse=True)) + r"|[A-Z][a-z0-9]*", name))


def csharp_offers(table: dict) -> list:
    """What an application names of an enumeration whose members are parts of FerroUI (`offers`): a program the library is linked into has those alone."""
    out = []
    offered = set(re.findall(r"\bferro_dotnet_offer_\w+", (ROOT / "bindings/dotnet/native/src/offered.rs").read_text(encoding="utf-8")))
    for entry in table["enums"]:
        if "offers" not in entry:
            continue
        kind, offers = entry["name"], entry["offers"]
        parts = {name: None if name in offers["without"] else offers.get("as", {}).get(name, constant_words(name)) for _, name, _ in constants(entry)}
        functions = {part: f"ferro_dotnet_offer_{offers['kind']}_{part}" for part in parts.values() if part}
        # A program the library is linked into would not link.
        if missing := [name for name in functions.values() if name not in offered]:
            sys.exit(f"bridge.json, {kind}: no function of the library offers {', '.join(missing)}")
        out += ["", f"/// <summary>{code(entry['doc'])} An application says here which it uses: a program the library is linked into has those alone, and any other has all.</summary>",
                f"public static class {offers['in']}", "{"]
        out += [f"    public static {kind} {name} {{ get {{ {f'if (FerroAbi.IsLinked) Linked.{functions[part]}(); ' if part else ''}return {kind}.{name}; }} }}" for name, part in parts.items()]
        out += ["", "    /// <summary>One that is not known before the program runs: it has all of them.</summary>",
                f"    public static {kind} Of({kind} one) => !FerroAbi.IsLinked ? one : one switch {{ {', '.join(f'{kind}.{name} => {name}' for name in parts)}, _ => one }};", "",
                "    private static class Linked", "    {",
                *(f"        [DllImport(FerroNative.LibraryName, ExactSpelling = true)] internal static extern void {function}();" for function in functions.values()), "    }", "}"]
    return out


def csharp_backends(table: dict) -> str:
    """A method of the builder of an application for each platform and each renderer FerroUI has, but for those an application does not choose (`no_backend`)."""
    out = [*GENERATED, "using FerroUI;", "using FerroUI.DotNet.Interop;", "", "namespace FerroUI.DotNet.Backends;", "", "public static partial class FerroBackendAppBuilderExtensions", "{"]
    for entry in table["enums"]:
        if "backend" in entry:
            out += [f"    public static AppBuilder UseFerro{name}(this AppBuilder builder) => builder.{entry['backend']}({entry['offers']['in']}.{name}, \"FerroUI.{name}\");" for _, name, _ in constants(entry) if name not in ("Auto", *entry.get("no_backend", []))]
    # What it runs on, which the host is asked for.
    known = {entry["name"] for entry in table["enums"]}
    asked = next(entry["calls"] for entry in table["parts"] if entry["in"] == "FerroBackendHost")
    out += ["", *(f"    public static {kind} {call[0]} => FerroBackendHost.{call[0]};" for call in asked if "property" in call for kind in [next((word[3:] for word in call if word.startswith("as ")), None)] if kind in known)]
    return "\n".join([*out, "}", ""])


# How an option crosses, by its kind: the parameters of the function, what it sets and what .NET passes. `{x}` and `{X}` are its names in Rust and in C#,
# `{p}` the place of the first, `{t}` its type there, `{v}` what makes one of a number, and `{own}` leaves the first value of the class of .NET as FerroUI's own.
OPTIONS = {
    "bool": ("{x}: bool", "own.{p} {and}= {x};", "{X}"),
    "bool?": ("{x}: i32", "own.{p} = options::chosen({x});", "{X} is {{ }} {c} ? {c} ? 1 : 0 : -1"),
    "int": ("{x}: i32", "own.{p} = {x};", "{X}"),
    "int?": ("{x}: i64", "own.{p} = ({x} != i64::MIN).then_some({x} as i32);", "{X} ?? long.MinValue"),
    "long?": ("{x}: i64", "{own}own.{p} = ({x} != i64::MIN).then_some({x});{end}", "{X} ?? long.MinValue"),
    "float?": ("{x}: f32", "own.{p} = (!{x}.is_nan()).then_some({x});", "{X} ?? float.NaN"),
    "double?": ("{x}: f64", "own.{p} = (!{x}.is_nan()).then_some({x});", "{X} ?? double.NaN"),
    "time": ("{x}: i64", "own.{p} = options::time({x});", "{X}.Ticks"),
    "text?": ("{x}: *const c_char, {x}_length: i64", "own.{p} = unsafe {{ options::text({x}, {x}_length) }}?;", "{X}"),
    "texts": ("{x}: *const c_char, {x}_length: i64", "if let Some(all) = unsafe {{ options::texts({x}, {x}_length) }}? {{ own.{p} = all; }}", "{X} is null ? null : string.Join('\\n', {X})"),
    "version": ("{x}: *const i32, {x}_count: i32", "if let Some(&[major, minor, patch]) = unsafe {{ options::all({x}, {x}_count) }} {{ own.{p} = {t}::new(major, minor, patch); }}",
                "(int[])[{X}.Major, {X}.Minor, Math.Max({X}.Build, 0)]"),
    "one": ("{x}: i32", "if let Some(one) = ({v})({x}) {{ own.{p} = one; }}", "(int){X}"),
    "all": ("{x}: *const i32, {x}_count: i32", "if let Some(all) = unsafe {{ options::all({x}, {x}_count) }}{own} {{ own.{p} = all.iter().copied().filter_map({v}).collect(); }}",
            "{X} is null ? null : (int[])[.. {X}.Select(static one => (int)one)]"),
    "some": ("{x}: *const i32, {x}_count: i32", "own.{p} = unsafe {{ options::all({x}, {x}_count) }}.map(|all| all.iter().copied().filter_map({v}).collect());",
             "{X} is null ? null : (int[])[.. {X}.Select(static one => (int)one)]"),
    "versions": ("{x}: *const i32, {x}_count: i32", "if let Some(all) = unsafe {{ options::all({x}, {x}_count) }} {{ own.{p} = options::versions(all); }}",
                 "{X} is null ? null : (int[])[.. {X}.SelectMany(static one => (int[])[(int)one.Type, one.Major, one.Minor, one.IsCompatibilityProfile ? 1 : 0])]"),
    "fallbacks": ("{x}: *const FerroHandle, {x}_count: i32", "own.{p} = unsafe {{ options::all({x}, {x}_count) }}.map(options::fallbacks).transpose()?;",
                  "{X} is null ? null : (ulong[])[.. {X}.SelectMany(static one => (ulong[])[one.FontFamily.FerroHandle, one.UnicodeRange.FerroHandle])]"),
    "mappings": ("{x}: *const FerroHandle, {x}_count: i32, {x}_names: *const c_char, {x}_names_length: i64",
                 "own.{p} = match unsafe {{ (options::all({x}, {x}_count), options::text({x}_names, {x}_names_length)?) }} {{ (Some(all), Some(names)) => Some(options::mappings(&names, all)?), _ => None }};",
                 "{X} is null ? null : (ulong[])[.. {X}.Values.Select(static one => one.FerroHandle)], {X} is null ? null : string.Join('\\n', {X}.Keys)"),
}


def options_of(entry: dict) -> list:
    """The options of a class (`options`): the parameters, what the function does with each and what .NET passes."""
    given = []
    for name, kind in entry["fields"].items():
        kind, _, field = kind.partition(" as ")
        kind, _, first = kind.partition(" unless ")
        kind, *known = kind.split()
        # An option of an object an option is.
        *path, last = [snake(part) for part in name.split(".")]
        words = {"x": field or last, "p": ".".join([*path, field or last]), "X": name, "c": camel(last), "t": "".join(known), "own": "", "end": "", "v": "", "and": ""}
        if known:
            numbers = ", ".join(f"{known[0]}::{one}" for one in known[1:])
            words["v"] = f"|number| [{numbers}].into_iter().find(|one| *one as i32 == number)"
        if kind == "bool" and first:
            words["and"] = {"true": "&", "false": "|"}[first]
        elif first:
            words["own"] = f".filter(|all| *all != [{', '.join(first.split())}])" if known else f"if {words['x']} != {first} {{ "
            words["end"] = " }"
        given.append([part.format(**words) for part in OPTIONS[kind]])
    return given


def rust_options(table: dict) -> str:
    """The functions .NET gives the options of an application with (`options`)."""
    out = ["//! The options an application of .NET gives with `AppBuilder.With`. Generated by `scripts/generate_dotnet_bridge.py` from", "//! `bindings/dotnet/bridge.json`: do not edit.", "",
           "#![allow(clippy::too_many_arguments)]", "", "use crate::options;", "use ferroui_capi::{FerroHandle, FerroStatus};", "use std::ffi::c_char;"]
    for name, entry in ((name, entry) for classes in table["options"].values() for name, entry in classes.items()):
        given, kind = options_of(entry), name.rsplit(".", 1)[-1]
        parameters, has_addresses = ", ".join(one[0] for one in given), any("*const" in one[0] for one in given)
        out += ["", f"/// Gives FerroUI the `{kind}` of an application, which are read when the part they are for starts; a library without it has no use for them. A",
                "/// negative number is a truth value that is null, the smallest number and no number are null, too. UI thread only."]
        out += ["///", "/// # Safety", "/// An address is null, or has as many items as the number after it says."] if has_addresses else []
        out += ["#[no_mangle]", f"pub {'unsafe ' if has_addresses else ''}extern \"C\" fn ferro_dotnet_{snake(kind.replace('MacOS', 'Macos').removeprefix('Ferro'))}({parameters}) -> FerroStatus {{"]
        gives = ["        // SAFETY: the caller's."] * has_addresses + [f"        options::give(|own: &mut {entry['is']}| {{", *(f"            {one[1]}" for one in given), "            Ok(())", "        })"]
        names = ", ".join(re.findall(r"(\w+): ", parameters))
        if "where" in entry:
            out += [f"    #[cfg({entry['where']})]", "    {", *gives, "    }", f"    #[cfg(not({entry['where']}))]", "    {", f"        let _ = {f'({names})' if ',' in names else names};", "        ferroui_capi::FERRO_OK", "    }", "}"]
        else:
            out += [*(line[4:] for line in gives), "}"]
    return "\n".join([*out, ""])


def csharp_options(table: dict, package: str) -> str:
    """The options an application gives with `AppBuilder.With`, which go to FerroUI. A property the table does not name is an error: the text says why one is of no use.
    An entry has a `form` where the original is a record."""
    source = "".join(path.read_text(encoding="utf-8") for path in sorted((CSHARP_SOURCES / package / "Generated").glob("**/*.g.cs")))

    def properties(kind: str) -> set:
        body = "".join(found[2] for found in re.finditer(rf"(?:class|record) {kind}\b[^\n]*\n( *)\{{\n(.*?)^\1\}}", source, re.M | re.S))
        return set(re.findall(r"^ *public [^\n(]*? (\w+) \{ get; set; \}", body, re.M))

    # Among the options are some the packages say may still change.
    out = [*GENERATED, "#pragma warning disable", "using System;", "using System.Linq;", "using FerroUI.DotNet.Interop;"]
    if package == "FerroUI.Base":
        out += ["", "namespace FerroUI", "{", "    /// <summary>Options of a part of FerroUI, which has them before it starts.</summary>", "    internal interface IFerroOptions", "    {", "        void Give();", "    }", "}"]
    for name, entry in table["options"][package].items():
        space, kind = name.rsplit(".", 1)
        there = properties(kind)
        # The class of an object an option is has the name of the option.
        for inner in {field.split(".")[0] for field in entry["fields"] if "." in field}:
            there = there - {inner} | {f"{inner}.{field}" for field in properties(inner)}
        left = there ^ (entry["fields"].keys() | entry.get("without", {}).keys())
        if left:
            raise ValueError(f"{name}: {', '.join(sorted(left))} is only in the class or only in the table `options`")
        unused = [f"        // {field} is of no use here: {why}" for field, why in entry.get("without", {}).items()]
        out += ["", f"namespace {space}", "{", f"    public partial {entry.get('form', 'class')} {kind} : global::FerroUI.IFerroOptions", "    {", *unused, "        void global::FerroUI.IFerroOptions.Give()", "        {", *([f"            {entry['first']}"] if "first" in entry else []),
                f"            FerroNative.Check(FerroImports.{pascal(snake(kind.replace('MacOS', 'Macos').removeprefix('Ferro')))}({', '.join(one[2] for one in options_of(entry))}));", "            GC.KeepAlive(this);", "        }", "    }", "}"]
    return "\n".join([*out, ""])


def static(place: str) -> str:
    return "s_" + camel(place)


def csharp_places(entry: dict) -> list:
    """What an object of FerroUI has of a member, read where it is: a struct of Rust says where (`places`). What .NET wrote comes first, unless the
    member is `still` whatever that was. After the place comes the type of what is there, or `bit X`, a bit of the byte; `any`, whether the word is
    not 0; `object`, the address of the object a weak reference has, 0 for none and for one that is gone; `list`, where the items of a list are, null
    without one, and `record`, the record with the number that is there (`records.rs`, which has 1024 in a block), that of nobody for one no block has."""
    source = (ROOT / next(path for path, names in entry["of"].items())).read_text(encoding="utf-8")
    struct = next(iter(entry["of"].values()))
    out = ["", *documentation(re.search(ITEM + rf"pub struct {struct} ", source, re.M)[1], ""), f"public static unsafe class {entry['in']}", "{", f"    private static readonly {struct} s_places = FerroImports.{struct}();"]
    # Each place is a constant to the compiler of .NET once it is known.
    kinds = {kind for _, _, kind, *_ in entry["members"]}
    places = dict.fromkeys([place for _, place, *_ in entry["members"]] + ["object"] * ("object" in kinds) + ["child"] * ("list" in kinds))
    out += [f"    private static readonly nint {static(place)} = (nint)s_places.{pascal(place)};" for place in places] + [""]
    if "object" in kinds:
        out += ["    /// <summary>The bytes from the counts of an object, which a reference has, to the object.</summary>", f"    internal static nint Object => {static('object')};", ""]
    for name, place, kind, *how in entry["members"]:
        at = f"(element + {static(place)})"
        returned, value = {
            "bit": ("bool", f"(*(byte*){at} & s_places.{pascal(kind[4:])}) != 0"),
            "any": ("bool", f"*(nint*){at} != 0"),
            "object": ("nint", f"*(nint*){at} is not 0 and var counts && *(nint*)counts != 0 ? counts + s_object : 0"),
            "list": ("ListView*", f"*(nint*){at} is not 0 and var list ? (ListView*)(list + s_object) : null"),
            "record": ("FerroRecord*", f"*(uint*){at} is var number && number >> 10 < Blocks.All->Count ? Blocks.All->First[number >> 10] + (number & 1023) : *Blocks.All->First"),
            "bool": ("bool", f"*(bool*){at}"),
            # A struct is not copied: who asks takes a part of it, or all.
        }.get(kind.split()[0], (f"ref readonly {kind}", f"ref *({kind}*){at}"))
        first = "" if "still" in how else "FerroChanges.TakeIfPending(); "
        out += ["    [MethodImpl(MethodImplOptions.AggressiveInlining)]", f"    public static {returned} {name}(nint element) {{ {first}return {value}; }}"]
    if "list" in kinds:
        out += ["", "    /// <summary>The address of the object at a place of a list.</summary>", "    [MethodImpl(MethodImplOptions.AggressiveInlining)]", "    public static nint Child(ListView* list, uint index) => *(nint*)(list->Items + index * s_child) + s_object;"]
    if "record" in kinds:
        out += ["", "    /// <summary>The records of the thread of the interface, which alone asks for one, once .NET has an object.</summary>", "    private static class Blocks", "    {", "        public static readonly RecordBlocks* All = FerroImports.RecordBlocks();", "    }"]
    return [*out, "}"]


def entered(kind: str, pins: str, value: str, body: str) -> list:
    """The steps of a wrapper whose call may run code of .NET: what that threw is thrown after the call. Nothing is thrown through a call of FerroUI,
    so there is no `finally`, and what the answer means comes after the call is left."""
    enter, leave = "FerroElementBridge.Enter();", "FerroElementBridge.Leave();"
    # What memory is pinned for is made before.
    take = lambda kind, name, value: [f"{kind} {name};", f"{pins}{name} = {value}"] if pins else [f"{kind} {name} = {value}"]
    checked, plain, asked = f"FerroNative.Check({value});", f"{value};", f"long number = {value};"
    if body.startswith(checked):
        return [enter, *take("int", "status", f"{value};"), leave, f"FerroNative.Check(status);{body.removeprefix(checked)}"]
    if body.startswith(asked):
        return [enter, *take("long", "number", f"{value};"), leave, body.removeprefix(asked).strip()]
    if body.startswith(plain):
        return [enter, f"{pins}{plain}", leave, *filter(None, [body.removeprefix(plain).strip()])]
    if body.startswith("return "):
        return [enter, *take(kind, "result", body.removeprefix("return ")), leave, "return result;"]
    # A text: the call is made again when there was no room for it.
    read, answer = body.split("return ", 1)
    return [enter, f"{pins}{read.strip()}", leave, f"return {answer}"]


@functools.cache
def cells() -> list:
    """The members of the classes of FerroUI that give what is in one cell of the object (`ferro_cells!`): the function of the C ABI, the path of the class, the
    member, whether the cell is in a box of the object, and whether it has an object. The function and the member do nothing but give what is there: one that
    does more ends this."""
    functions = "".join(path.read_text(encoding="utf-8") for path in sorted((ROOT / "src").glob("FerroUI.CApi*/generated.rs")))
    found = []
    for path in sorted(path for folder in ("FerroUI.Base", "FerroUI.Controls") for path in (ROOT / "src" / folder).rglob("*.rs")):
        source = path.read_text(encoding="utf-8")
        for of, plain, box, boxed in re.findall(r"^ferroui_base::ferro_cells!\((\w+) \{([^}]*)\}(?: (\w+): \w+ \{([^}]*)\})?\);", source, re.M):
            for names, field in ((plain, ""), (boxed, f"{box}.")):
                for member in re.findall(r"\w+", names):
                    call = re.search(rf"fn (ferro_\w+)\([^\n]*\n(?:    [^\n]*\n)*? +let result = ::(\w+(?:::\w+)*::{of})::{member}\(&receiver\);\n +out\.set\((.*)\);\n +Ok\(\(\)\)", functions)
                    if call is None or not re.fullmatch(r"result|::ferroui_capi_base::\w+::from_rust\(&result\)|shim::optional_handle\(result\.as_ref\(\)\)\?", call[3]):
                        raise SystemExit(f"{path.relative_to(ROOT)}: no function of the C ABI gives what {of}::{member} gives, as it is")
                    if not re.search(rf"fn {member}\(&self\) -> [^{{]+ \{{\s*self\.{re.escape(field)}{member}\.\w+\(\)\s*\}}", source):
                        raise SystemExit(f"{path.relative_to(ROOT)}: {of}::{member} does more than read its cell, so it is none of `ferro_cells!`")
                    found.append((call[1], call[2], member, field != "", "optional_handle" in call[3]))
    return sorted(found)


def rust_cells() -> str:
    """The places of the cells in one table: for one in a box that of the box, and then where it is in there."""
    lines = [f'    CellPlace::of({of}::CELLS, "{member}").{part},' for _, of, member, is_boxed, _ in cells() for part in (("place", "inner") if is_boxed else ("place",))]
    return "\n".join(["//! Written by scripts/generate_dotnet_bridge.py from the classes of FerroUI (`ferro_cells!`). Do not edit by hand.", "",
                      "use ferroui_base::language_binding::CellPlace;", "",
                      "/// Where the objects have what their members give, for the members that give one cell: `FerroCells` in .NET has the same order.",
                      "#[rustfmt::skip]", f"static PLACES: [u32; {len(lines)}] = [", *lines, "];", "",
                      "/// The places of the cells of objects .NET reads. They stay where they are.", "#[no_mangle]",
                      'pub extern "C" fn ferro_dotnet_cells() -> *const u32 {', "    PLACES.as_ptr()", "}", ""])


def csharp_cells() -> str:
    """Where the cells of an object are, by the function of the C ABI that gives the same: the generator of the packages reads the cell instead of a call."""
    out = [*GENERATED, "using System.Runtime.CompilerServices;", "", "namespace FerroUI.DotNet.Interop;", "",
           "/// <summary>Where an object of FerroUI has what a member gives, where that is one cell of the object: it is read there, without a call.</summary>",
           "public static unsafe class FerroCells", "{", "    private static readonly uint* s_places = FerroImports.Cells();",
           # Each place is a constant to the compiler of .NET once it is known.
           *(f"    private static readonly nint s_{at} = (nint)s_places[{at}];" for at in range(sum(1 + is_boxed for _, _, _, is_boxed, _ in cells()))), "",
           "    /// <summary>The address of the object in a cell, 0 for none.</summary>", "    [MethodImpl(MethodImplOptions.AggressiveInlining)]",
           "    public static nint Object(nint cell) => *(nint*)cell is not 0 and var counts ? counts + FerroTrees.Object : 0;"]
    at = 0
    for function, _, _, is_boxed, _ in cells():
        place = f"*(nint*)(element + s_{at}) + s_{at + 1}" if is_boxed else f"element + s_{at}"
        out += ["", f"    /// <summary>As <c>{function}</c>.</summary>", "    [MethodImpl(MethodImplOptions.AggressiveInlining)]", f"    public static nint {pascal(function[6:])}(nint element) => {place};"]
        at += 1 + is_boxed
    return "\n".join([*out, "}", ""])


def wrapped(table: list, static: str = "static ", owner: dict = {}, model: dict = {}) -> list:
    """Calls of FerroUI as members in C#, of the table or of `FerroImports`: a wrapper that may run code of .NET waits for what that throws. After the
    name of the call: `plain`, it runs none; `reads`, nor does it, but what .NET wrote comes first; `start`, FerroUI is started first; `ignore`, its
    status says nothing; `did`, the status is whether it did it; `checked`, there is no text without one that is good; `number`, a result below 0 is a failure; `pair`, it writes two numbers; `value`, it
    writes what it is asked for, nothing where there is none; `values`, it writes several numbers with names; `as X`, the result is one of the enumeration
    `X`; `of x`, the object of .NET has the handle `x`; the address of an object is a number, and a pointer
    to as many as the last argument is written is a span; `property`, the member is one; `or x`, that is the result where there is no library. `named x`, the
    number of a property is given by its name; `with x`, the handle is that of another object of the class; `needs x`; nothing is done without one of these. `makes X y`,
    the number that comes back is for an object of the class `X`, with `y` beside it; `fills x`, the handles it writes, one for each of `x`, come back as an array.
    `x: T`, the argument is a `T` in C#, and with `x: T by y` it crosses as `y`, where `{}` is the argument; `x is y`, it is always `y`; `x = y`, it is `y` where nothing
    else is said; `x called y`, it has the name `y` in C#, also after this; `later X`, it and what follows is a function of the entries, with what that calls. `access x`, the member is that and not public. The parts of an
    object have what FerroUI knows it by in `known`, and keep the object until the call is over. A function of `guarded` is called as the function that takes part in that."""
    own_place = owner.get("known", "Handle")
    functions = dict(re.findall(r"^    (\w+): (ferro_\w+),$", API_TABLE.read_text(encoding="utf-8"), re.M))
    out = []
    for name, call, *how in table:
        text, rust, returned = rust_functions()[functions.get(call) or f"ferro_dotnet_{call}"]
        said = dict(step.split(" called ") for step in how if " called " in step)
        arguments = [(said.get(camel(one), camel(one)), " ".join(kind.split())) for one, kind in re.findall(r"(\w+): ([^,]+)", rust)]
        taken, given, pins, value_type, is_text, written = [], [], [], None, False, []
        own, other, named, beside, makes, fills, later, needs, access = (next((step[len(word):] for step in how if step.startswith(word)), None) for word in ("of ", "or ", "named ", "with ", "makes ", "fills ", "later ", "needs ", "access "))
        is_guarded, alive = call not in functions and model.get("guarded", {}).get(call) == "", []
        typed, always, otherwise = ({camel(found[1]): found[2] for step in how if (found := re.fullmatch(rf"(\w+){word}(.+)", step))} for word in (": ", " is ", " = "))
        missing, kept = ["!FerroNative.IsAvailable"] if other is not None and "property" not in how else [], None
        while arguments:
            one, kind = arguments.pop(0)
            if one == own:
                given.append(f"(void*){own_place}" if kind.startswith("*") else own_place)
                missing += ["Handle == 0"] if "known" not in owner else []
                continue
            if one in always:
                given.append(always[one])
                continue
            if one == needs:
                missing.append(f"{one} == 0")
            if later and kind in callbacks():
                entry = next(entry for entry in model["entries"] if entry["name"] == later)
                arguments = arguments[1 if entry.get("once") else 2:]
                taken.append(f"{entry['object']} {one}")
                kept = one if entry.get("once") else None
                given += [f"&{later}", "GCHandle.ToIntPtr(kept)"] if kept else [f"{entry['in']}.{entry['open']}", f"(void*)GCHandle.ToIntPtr(GCHandle.Alloc({one}))", "FerroEvent.Released"]
                continue
            if one in typed:
                typed[one], _, crosses = typed[one].partition(" by ")
                taken.append(f"{typed[one]} {name_of(one)}")
                if crosses:
                    alive += [name_of(one)] if kind.startswith("*") else []
                    given.append(f"{'(void*)(' if kind.startswith('*') else ''}{crosses.replace('{}', name_of(one))}{')' if kind.startswith('*') else ''}")
                    continue
                if typed[one].startswith("ref "):
                    pins.append(f"fixed ({typed[one][4:]}* __{one} = &{name_of(one)}) ")
                given.append(f"__{one}" if typed[one].startswith("ref ") else f"({imported(kind)})GCHandle.ToIntPtr({name_of(one)})" if typed[one] == "GCHandle" else f"({imported(kind)}){name_of(one)}")
                continue
            if one == named:
                taken.append(f"string {name_of(one)}")
                given.append("number")
                missing.append(f"FerroNative.ResolvePropertyId({name_of(one)}) is not (> 0 and var number)")
                continue
            if one == beside:
                taken.append(f"{owner['in']} {name_of(one)}")
                given.append(f"{name_of(one)}.Handle")
                missing.append(f"{name_of(one)}.Handle == 0")
                continue
            if "value" in how and not arguments:
                value_type = imported(kind)[:-1]
                given.append("&value")
                continue
            has_length = arguments and arguments[0][1] in ("i64", "i32") and re.fullmatch(r"\w*(?:[lL]ength|[cC]ount|units|capacity)", arguments[0][0])
            if kind == "*mut f64" and "values" in how:
                written.append(one)
                given.append(f"&{one}")
            elif kind == "*mut f64" and "pair" in how:
                value_type = "(double X, double Y)"
                given.append("pair")
            elif kind == "*mut FerroHandle" and fills:
                pins.append("fixed (ulong* __made = made) ")
                given.append("__made")
            elif kind in ("*mut f64", "*mut FerroHandle"):
                item = imported(kind)[:-1]
                taken.append(f"Span<{item}> {name_of(one)}")
                pins.append(f"fixed ({item}* __{one} = {name_of(one)}) ")
                given.append(f"__{one}")
            elif kind == "*mut c_char" and has_length:
                # The text it writes, and where its length goes.
                arguments = arguments[2:]
                is_text = True
                given += ["text.Room", "text.Size", "text.Count"]
            elif kind in ("*const c_char", "*const u8") and has_length:
                length = arguments.pop(0)
                taken.append(f"string? {one}")
                pins.append(f"fixed (byte* __{one.lstrip('@')} = {one} is null ? default : FerroBound.Utf8({one}, stackalloc byte[256], out __{length[0]})) ")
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
            elif kind == "*mut i32" and one == "count" and not arguments and returned.startswith("*const "):
                given.append("&count")
            elif kind == "*const FerroObject":
                taken.append(f"nint {name_of(one)}")
                given.append(f"(void*){name_of(one)}")
            else:
                taken.append(f"{'int' if kind == 'u32' else imported(kind)} {name_of(one)}" + (f" = {otherwise[one]}" if one in otherwise else ""))
                given.append(f"{name_of(one)} ? (byte)1 : (byte)0" if kind == "bool" and call in functions else f"(uint){name_of(one)}" if kind == "u32" else name_of(one))
        value = f"{'FerroNative.Api->' if call in functions else 'FerroCalls.' if is_guarded else 'FerroImports.'}{pascal(call)}({', '.join(given)})"
        returned, how = ("" if is_guarded and returned == "FerroStatus" else returned), [*how, *(["plain"] if is_guarded else [])]
        kind, body = {
            "bool": ("bool", f"return {value}{' != 0' if call in functions else ''};"), "*mut c_void": ("object?", f"return FerroElementBridge.ObjectOf({value});"), "": ("void", f"{value};"),
            "i64": ("long", f"return {value};"), "f64": ("double", f"return {value};"), "FerroHandle": ("ulong", f"return {value};"),
        }.get(returned, ("bool", f"return {value} >= 0;") if "did" in how else ("void", f"{value};" if "ignore" in how else f"FerroNative.Check({value});"))
        if kind_of := next((step[3:] for step in how if step.startswith("as ")), None):
            kind, body = kind_of, f"return ({kind_of}){value};"
        if makes:
            made, _, said = makes.partition(" ")
            body = f"return new {made}({value}, {said});" if said else f"long number = {value}; return number > 0 ? new {made}(number) : throw FerroNative.Failure((int)number)!;"
            kind = made
        if kept:
            kind, body = "void", f"if ({value} != 0) kept.Free();"
        if fills:
            kind, body = "ulong[]", f"{value}; return made;"
        if given[-1:] == ["&count"]:
            kind, body = f"ReadOnlySpan<{returned.split()[-1]}>", f"int count; var first = {value}; return new(first, count);"
        if "number" in how:
            body = f"long number = {value}; if (number < 0) FerroNative.Check((int)number); return number;"
        nothing = {"void": "", "string": " string.Empty", "ulong[]": " []"}.get("string" if is_text else kind, " default")
        before = [f"if ({' || '.join(missing)}) return{nothing if not other else f' {other}'};"] if missing else []
        before += (["global::FerroUI.ElementReceivers.Start();"] if "start" in how and "package" in owner else []) + (["FerroNative.EnsureUiInitialized();"] if "start" in how else []) + (["FerroChanges.TakeIfPending();"] if "reads" in how else [])
        before += [f"var made = new ulong[{fills}.Length];"] if fills else [f"var kept = GCHandle.Alloc({kept});"] if kept else []
        before += [step for step in how if step.endswith(";")]
        if "value" in how:
            kind, before, body = value_type, [*before, f"{value_type} value = default;"], body + " return value;"
        elif value_type:
            kind, before, body = value_type, [*before, "double* pair = stackalloc double[2];"], body + " return (pair[0], pair[1]);"
        elif written:
            kind = f"({', '.join(f'double {pascal(snake(one))}' for one in written)})"
            before, body = [*before, f"double {', '.join(f'{one} = 0' for one in written)};"], f"{body} return ({', '.join(written)});"
        if is_text:
            before += ["byte* room = stackalloc byte[256];", "var text = new FerroBound.List<byte>(room, 256);", "int status;"]
            kind, body = "string", f"do status = {value}; while (text.Grow(status)); {'FerroNative.Check(status); return text.TakeText()' if 'checked' in how else 'return status == 0 ? text.TakeText() : string.Empty'};"
        if alive := [*(["this"] if "known" in owner else []), *alive]:
            stays = "".join(f" GC.KeepAlive({one});" for one in alive)
            body = body.replace("return ", "var answer = ", 1) + stays + " return answer;" if body.startswith("return ") else body + stays
        guarded_steps = [] if "plain" in how or "reads" in how else entered(kind, "".join(pins), value, body)
        if pins:
            body = "".join(pins) + (f"{{ {body} }}" if value_type or fills else body)
        out += documentation(text, "    ")
        shown = f"{access or 'public'} {static}"
        if "property" in how:
            if "known" in owner:
                out += [f"    {shown}{kind} {name} {{ get {{ {body} }} }}", ""]
                continue
            read = body.removeprefix("return ").removesuffix(";")
            out += [f"    {shown}{kind} {name} => {f'FerroNative.IsAvailable ? {read} : {other}' if other else read};", ""]
            continue
        if "plain" in how and not before:
            out += [f"    {shown}{kind} {name}({', '.join(taken)}) {{ {body} }}", ""]
            continue
        inside = [f"        {body}"] if "plain" in how or "reads" in how else [f"        {step}" for step in guarded_steps]
        out += uncleared([*pins, *before])
        out += [f"    {shown}{kind} {name}({', '.join(taken)})", "    {", *(f"        {step}" for step in before), *inside, "    }", ""]
    return out


def csharp_objects(table: dict, package: str) -> str:
    """The parts of the table that are in a package of their own, each in its namespace (`space`, that of the package where it has none)."""
    out = [*GENERATED, "using System;", "using System.Runtime.InteropServices;", "using FerroUI.DotNet.Interop;"]
    for entry in table["parts"]:
        if entry.get("package") == package:
            inside = [f"unsafe partial {entry.get('kind', 'class')} {entry['in']}", "{", *wrapped(entry["calls"], "" if entry.get("objects") else "static ", entry, table)[:-1], "}"]
            out += ["", f"namespace {entry.get('space', package)}", "{", *(f"    {line}" if line else "" for line in inside), "}"]
    return "\n".join([*out, ""])


def csharp_drawing() -> str:
    """The numbers of the calls of a drawing context and of the parts of a figure, from the modules `call` of `drawing.rs` and `figure` of `managed_media.rs`."""
    def numbered(source: Path, type_name: str) -> str:
        found = re.findall(rf"^    pub const (\w+): {type_name} = (\d+);$", source.read_text(encoding="utf-8"), re.M)
        return ", ".join(f"{pascal(name.lower())} = {number}" for name, number in found)

    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_dotnet_bridge.py from the Rust source. Do not edit by hand.",
        "namespace FerroUI.Media;",
        "",
        "/// <summary>The calls of a drawing context, as the numbers of their records (`drawing.rs`).</summary>",
        f"internal enum FerroDraw : ushort {{ {numbered(DRAWING, 'u16')} }}",
        "",
        "/// <summary>The parts of a figure, as the numbers of FerroUI (`managed_media.rs`).</summary>",
        f"internal enum FerroFigure : byte {{ {numbered(FIGURES, 'u8')} }}",
        "",
    ])


HAPPENED = {"page": "PageOf(e.Page)!", "page?": "PageOf(e.Page)", "before": "PageOf(e.Before)!", "kind": "(NavigationType)e.Kind", "parameter": "ParameterOf(in e)"}


def csharp_happens(classes: dict) -> list:
    """What a page tells of what FerroUI says happened to it (`happens`), by the number of the event (`FerroPageEvent`): an event with its arguments,
    or a method that starts with `On` and takes them, and what the arguments are made of. `=X Type` gives a property what comes after it, and `waits:X:Y` is a
    method with a task: FerroUI gets the member `Y` of the arguments when that is over."""
    out = []
    for full, events in classes.items():
        space, name = full.rsplit(".", 1)
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {", "        internal override unsafe int ElementPageEvent(nint what)", "        {",
                "            ref readonly var e = ref *(FerroPageEvent*)what;", "            switch (e.What)", "            {"]
        for number, entry in events.items():
            member, args, *parts = entry.split()
            if member.startswith("="):
                out.append(f"                case {number}: {member[1:]} = {HAPPENED[parts[0]]} as {args}; return 0;")
                continue
            given = f"new {args}({', '.join(HAPPENED[part] for part in parts)})"
            if member.startswith("waits:"):
                _, member, answer = member.split(":")
                out.append(f"                case {number}: {{ var args = {given}; return Later({member}(args), e.Question, () => args.{answer}); }}")
                continue
            out.append(f"                case {number}: {f'{member}({given})' if member.startswith('On') else f'{member}?.Invoke(this, {given})'}; return 0;")
        out += ["                default: return base.ElementPageEvent(what);", "            }", "        }", "    }", "}", ""]
    return out


def csharp_list(member: str, entry: dict, link: str) -> list:
    """A list of `lists` as a property. One with a `field` is a direct property, whose value is there; `host` is the member of a list that has its element."""
    kind, given, which = entry["list"], entry["list"].rstrip("?"), f"FerroBelow.{entry['which']}"
    of, field, host = f"ChildrenLink<{entry['of']}>", entry.get("field"), entry.get("host")
    read, put = f"{of}.Of<{given}>(ref {link}, this, {which})", f"{of}.Put(ref {link}, this, {which}, "
    head = [*(["        [global::FerroUI.Metadata.Content]"] if entry.get("content") else []), f"        public {kind} {member}"]
    if not field:
        return [*head[:-1], f"{head[-1]} {{ get => {read}; set => {put}value); }}" if entry.get("set") else f"{head[-1]} => {read};", ""]
    # What the list has of its element, or how it says that it is cleared (`removes`).
    told, left = (f".{host} = this;", [f"                if ({field} != null) {field}.{host} = null;"]) if host else (".ResetBehavior = ResetBehavior.Remove;", [])
    first = [f"        private {given}? {field};", *([] if host else ["", "        [global::System.Diagnostics.CodeAnalysis.AllowNull]"])]
    return [*first, *head, "        {", "            get", "            {", f"                {field} = {read};", f"                {field}{told}", f"                return {field};",
            "            }", "            set", "            {", *left, f"                if (value != null) value{told}",
            f"                {put}value);", f"                SetAndRaise({member}Property, ref {field}, value);", "            }", "        }", ""]


def csharp_lists(table: dict, crate: str) -> str:
    """The lists of what is below an element (`lists`), which are those of FerroUI (`ChildrenLink`): `list` is their type, `of` that of what is in them,
    and `which` the list of FerroUI. One of `all` that is below an element, whoever puts it there, has its link of that name with what few elements have, and is `heard` by a member. One FerroUI fills is only `read`, or shown by a collection that it `fills`, one that is `styled` follows its
    property, and FerroUI says what it changes in one that is `told`; one that `calls` a member does so for each change where a class overrides it. Any list a property has `gives` FerroUI all that is in it when it changes, or each of its `changes`, with which FerroUI raises the event of that name;
    where FerroUI `refuses` another list, .NET has the one from before, and the one an object begins with is that of another member from its end (`reversed`). The items a theme gives an object that FerroUI made are its `own`, and are asked for with the first
    look at the items of .NET, where an application has put none: they are a field with that name, or made there.
    The `items` of a control that is no items control are of any type, and FerroUI knows them by their places: `own` is one that says itself what is at one. Then the member of a control that says whether a presenter in its template shows its content (`presenters`)."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "#pragma warning disable CS1591",
           "using System.Collections.Generic;", "using System.Collections.Specialized;", "using System.Linq;", "using FerroUI.Collections;",
           *(["using FerroUI.LogicalTree;"] if crate == "ferroui_base" else ["using FerroUI.Controls.Documents;", "using FerroUI.Controls.Presenters;"]), "using FerroUI.DotNet.Interop;", ""]
    for full, lists in table["lists"].items():
        space, name = full.rsplit(".", 1)
        if table["classes"].get(name, ["ferroui_controls"])[0].split("::")[0] != crate:
            continue
        out += csharp_extra([(f"ChildrenLink<{entry['of']}>", entry["all"]) for entry in lists.values() if "all" in entry]) if crate == "ferroui_base" else []
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {"]
        told, own, made = [], [], []
        for member, entry in lists.items():
            which = f"FerroBelow.{entry.get('which')}"
            if "all" in entry:
                link, of = entry["all"], entry["of"]
                told.append((entry["which"], f"_extra?.{link}?.Told(at, removed, added)"))
                out += [f"        protected internal IFerroList<{of}> {member}",
                        f"            => _extra?.{link}?.List ?? ChildrenLink<{of}>.OfAll(out Extra.{link}, this, {which}{', ' + entry['heard'] if 'heard' in entry else ''});", ""]
                continue
            if "fills" in entry:
                of, filled = entry["of"], f"_{camel(snake(member))}"
                told.append((entry["which"], f"Fill({filled}, {which}, at, removed, added)"))
                out += [f"        private readonly System.Collections.ObjectModel.ObservableCollection<{of}> {filled} = new();", f"        public System.Collections.ObjectModel.ReadOnlyObservableCollection<{of}> {member} => field ??= new({filled});", ""]
                continue
            if "refuses" in entry:
                out += ["        private protected override void OnOwnPropertyChanged(FerroPropertyChangedEventArgs change)", "        {",
                        "            // The one it had is there again, which FerroUI knows.", f"            if (change.Property == {member}Property && ReferenceEquals(change.NewValue, GivenItems)) return;",
                        "            try { base.OnOwnPropertyChanged(change); }", f"            catch when (change.Property == {member}Property)", "            {",
                        f"                if (change.NewValue is INotifyCollectionChanged refused) refused.CollectionChanged -= Give{member};",
                        f"                SetCurrentValue({member}Property, GivenItems);", "                throw;", "            }", "        }", "",
                        f"        internal override System.Collections.IEnumerable? GivenItems => field ??= Newest();", "", f"        private IEnumerable<{entry['of']}> Newest()", "        {",
                        f"            foreach (var one in Enumerable.Reverse({entry['reversed']})) yield return one;", "        }", ""]
                continue
            if "own" in entry:
                link, given = f"_{camel(snake(member))}Link", entry["own"]
                told.append((entry["which"], f"{link}?.Told(at, removed, added)"))
                out += [f"        private ChildrenLink<object>? {link};"]
                if given is True:
                    given = f"_{camel(snake(member))}"
                    out += [f"        private ItemCollection? {given};", "", *(["        [global::FerroUI.Metadata.Content]"] if entry.get("content") else []), f"        public ItemCollection {member} {{ get {{ if ({given} is null) {{ {given} = new(); "
                            f"if (_isOfFerro) {given}.Share(out {link}, this); }} return {given}; }} }}", ""]
                else:
                    out += ["        /// <summary>The items a theme gave are those of FerroUI, which hears of a change from their list.</summary>", f"        private protected ItemCollection _{camel(snake(member))} => _isOfFerro ? Shared() : {given};", "", "        private ItemCollection Shared()", "        {",
                            f"            if ({link} is null && !{given}.IsReadOnly && {given}.Count == 0 && CountBelow({which}) > 0) {given}.Share(out {link}, this);", f"            return {given};", "        }", ""]
                continue
            if "items" in entry:
                shown = f"Give{member}"
                out += ["        private ItemsSourceView? _itemsView;", *([] if entry["items"] == "own" else ["        private NotifyCollectionChangedEventArgs? _itemsChange;"]), "",
                        f"        private void {shown}(System.Collections.IEnumerable? items)", "        {",
                        "            if (_itemsView != null) _itemsView.CollectionChanged -= OnItemsChanged;",
                        "            _itemsView = items is null ? null : ItemsSourceView.GetOrCreate(items);",
                        "            if (_itemsView != null) _itemsView.CollectionChanged += OnItemsChanged;",
                        f"            FerroElementBridge.ItemsChanged(FerroHandle, null, _itemsView?.Count ?? {entry.get('none', 0)});", "        }", ""]
                out += ["        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e) => FerroElementBridge.ItemsChanged(FerroHandle, e, _itemsView!.Count);", ""] if entry["items"] == "own" else [
                        "        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e) => ItemsControl.Tell(this, ref _itemsChange, e, _itemsView!.Count);", "",
                        "        internal override object? ItemAt(int place) => ItemsControl.ItemOf(_itemsView, _itemsChange, place);",
                        f"        internal override System.Collections.IEnumerable? GivenItems => {' ?? '.join([member, *(other for other, one in lists.items() if 'changes' in one)])};", ""]
                own.append(f"            if (change.Property == {member}Property) {shown}(change.NewValue as System.Collections.IEnumerable);")
                continue
            if "changes" in entry:
                gives, given = f"Give{member}", f"_{camel(snake(member))}Change"
                out += [f"        /// <summary>What {entry['changes']} has: FerroUI raises it while it is given the change.</summary>", f"        private NotifyCollectionChangedEventArgs? {given};", "",
                        f"        private protected void {gives}(object? sender, NotifyCollectionChangedEventArgs? e)", "        {", f"            var (all, before) = (GetValue({member}Property), {given});", f"            {given} = e;",
                        "            try", "            {",
                        "                // Where the change is, or -1 for all, -2 for another list and -3 for none (managed_lists.rs).",
                        f"                if (e is null) ChangeBelow({which}, all is null ? -3 : -2, null, all?.ToArray());",
                        f"                else if (e.Action == NotifyCollectionChangedAction.Reset || System.Math.Max(e.NewStartingIndex, e.OldStartingIndex) < 0) ChangeBelow({which}, -1, null, all?.ToArray());",
                        f"                else if (e.Action == NotifyCollectionChangedAction.Move) MoveBelow({which}, e.OldStartingIndex, e.OldItems!.Count, e.NewStartingIndex);",
                        f"                else ChangeBelow({which}, e.NewItems is null ? e.OldStartingIndex : e.NewStartingIndex, e.OldItems, e.NewItems);",
                        "            }", f"            finally {{ {given} = before; }}", "        }", ""]
            if "gives" in entry:
                gives, of = f"Give{member}", entry["of"]
                made.append(member)
                out += [*(["        [global::FerroUI.Metadata.Content]"] if entry.get("content") else []), f"        public IList<{of}> {member}", "        {", "            get", "            {",
                        f"                if (GetValue({member}Property) is null) SetCurrentValue({member}Property, new System.Collections.ObjectModel.ObservableCollection<{of}>());",
                        f"                return GetValue({member}Property)!;", "            }", f"            set => SetValue({member}Property, value);", "        }", ""]
                out += [f"        private void {gives}(object? sender, NotifyCollectionChangedEventArgs? e) => ChangeBelow({which}, 0, null, GetValue({member}Property)?.ToArray());", ""]
            if "gives" in entry or "changes" in entry:
                own += [f"            if (change.Property == {member}Property)", "            {",
                        f"                if (change.OldValue is INotifyCollectionChanged before) before.CollectionChanged -= {gives};",
                        f"                if (change.NewValue is INotifyCollectionChanged now) now.CollectionChanged += {gives};",
                        f"                {gives}(null, null);", "            }"]
                continue
            if "read" in entry:
                out += [f"        public {entry['read']}IReadOnlyList<{entry['of']}> {member} => Below<{entry['of']}>(FerroBelow.{entry['which']});", ""]
                continue
            link = f"_{camel(snake(member))}Link"
            out += [f"        private ChildrenLink<{entry['of']}>? {link};", "", *([] if entry.get("styled") else csharp_list(member, entry, link))]
            if entry.get("styled"):
                own.append(f"            if (change.Property == {member}Property) ChildrenLink<{entry['of']}>.Put(ref {link}, this, {which}, change.NewValue as {entry['list']});")
            told += [(entry["which"], f"{link}?.Told(at, removed, added)")] if entry.get("told") else []
            if "calls" in entry:
                # A class that overrides the member hears the changes from the first on, whoever makes them.
                out += ["        private protected override void HearChildren()", "        {", "            base.HearChildren();", f"            {member}.CollectionChanged += {entry['calls']};",
                        f"            {link}!.Follow();", "        }", ""]
        if made:
            # An object has the lists from the first on.
            out += [f"        public {name}() => _ = ({', '.join(made)});", ""]
        # A class of `changed` answers its properties there.
        if own and not any(full in classes for classes in table["changed"].values()):
            out += ["        private protected override void OnOwnPropertyChanged(FerroPropertyChangedEventArgs change)", "        {", "            base.OnOwnPropertyChanged(change);",
                    *own, "        }", ""]
        if told:
            out += ["        internal override void ElementChildrenChanged(int which, int at, int removed, int added)", "        {",
                    *(f"            if (which == (int)FerroBelow.{which}) {does};" for which, does in told),
                    "            base.ElementChildrenChanged(which, at, removed, added);", "        }"]
        out += ["    }", "}", ""]
        for kind, host in ((entry["list"].rstrip("?"), entry["host"]) for entry in lists.values() if "host" in entry):
            out += [f"namespace {space}.Documents", "{", f"    public partial class {kind}", "    {", "        /// <summary>The element that has the list.</summary>",
                    f"        internal {name}? {host} {{ get; set; }}", "    }", "}", ""]
    if crate != "ferroui_base":
        out += ["namespace FerroUI.Controls", "{", "    public partial class ItemCollection", "    {", "        /// <summary>The items are those FerroUI has for an object it made, whoever changes them.</summary>",
                "        internal void Share(out ChildrenLink<object> link, FerroObject owner)", "        {", "            var all = CreateDefaultCollection();",
                "            link = new(owner, FerroBelow.OwnItems, all!);", "            link.Follow();", "            SetSource(all);", "        }", "    }", "}", ""]
    for full in table["presenters"] if crate != "ferroui_base" else ():
        space, name = full.rsplit(".", 1)
        out += [f"namespace {space}", "{", f"    public partial class {name}", "    {",
                "        internal override bool ElementRegisterPresenter(nint presenter) => RegisterContentPresenter((ContentPresenter)At(presenter)!);",
                "        protected virtual unsafe bool RegisterContentPresenter(ContentPresenter presenter) => FerroCalls.PresenterRegister((void*)NativeAddress, (void*)presenter.NativeAddress);",
                "    }", "}", ""]
    return "\n".join(out)


# What crosses as a number or a form that has one meaning in .NET.
READ = {"object key": "NativeResources.ReadKey({0})!", "ThemeVariant?": "ThemeVariant.Of({0})", "FontCollectionKey": "*(FontCollectionKey*){0}", "Rect": "*(Rect*){0}",
        "TextInputMethodClient?": "NativeTextInput.Of(in *{0}, null)"}


def member(name: str, rust: str, at: int, casts: dict) -> str:
    """What gives a member of an object the parameter of its name: bytes with the length behind them, a number, or the type `casts` has for it: `bool?` is a
    number below 0 for none, and `string[]?` a text with a line for each."""
    cast = casts.get(pascal(name))
    given = (f"p{at} < 0 ? null : p{at} != 0" if cast == "bool?" else f"p{at} == null ? null : Encoding.UTF8.GetString(p{at}, (int)p{at + 1}).Split('\\n')" if cast == "string[]?" else f"({cast})p{at}" if cast
             else f"new ReadOnlySpan<byte>(p{at}, (int)p{at + 1}).ToArray()" if rust == "*const u8" else f"p{at} != 0" if rust == "bool" else f"p{at}")
    return f"{pascal(name)} = {given}"


def received(rust: str, at: int, wanted: str, rest: list = ()) -> tuple:
    """What a receiver gives a method for a parameter it gets: a pattern that has to match first, or nothing, and the argument. A `message` of the remote
    protocol is its class and its BSON, and `new Type { Member: Type }` an object with the members that all parameters from here on, `rest`, are named for."""
    given = f"p{at}"
    if wanted.rstrip("?") == "string":
        text = f"Encoding.UTF8.GetString({given}, (int)p{at + 1})"
        return None, f"{given} == null ? null : {text}" if wanted.endswith("?") else text
    if wanted == "CultureInfo?":
        return None, f"{given} == null ? null : new System.Globalization.CultureInfo(Encoding.UTF8.GetString({given}, (int)p{at + 1}))"
    if wanted == "message":
        return None, f"Metsys.Bson.Deserializer.Deserialize(new ReadOnlySpan<byte>(p{at + 1}, (int)p{at + 2}).ToArray(), global::FerroUI.DesignerSupport.Remote.HtmlTransport.HtmlWebSocketTransport.s_classes.GetByGuid(*(Guid*){given}))"
    if wanted == "nint[]":
        return None, f"new ReadOnlySpan<nint>({given}, (int)p{at + 1}).ToArray()"
    if wanted == "bool":
        return None, f"{given} != 0"
    if wanted == "Point":
        return None, f"new Point({given}, p{at + 1})"
    if wanted in READ:
        return None, READ[wanted].format(given)
    if made := re.fullmatch(r"new ([\w.]+) \{(.*)\}", wanted):
        casts = dict(re.findall(r"(\w+): ([\w.?\[\]]+)", made[2]))
        return None, f"new {made[1]} {{ {', '.join(member(name, kind, at + i, casts) for i, (name, kind) in enumerate(rest) if name != 'length')} }}"
    if wanted.startswith("new "):
        return None, f"{wanted}({given})"
    if wanted == "int?":
        return None, f"{given} < 0 ? null : {given}"
    if rust == "i32" and wanted != "int":
        return None, f"({wanted}){given}"
    if re.fullmatch(r"int|long|double|nint|ulong|.*\*", wanted):
        return None, given if imported(rust) == wanted else f"({wanted}){given}"
    if rust == "*const FerroObject":
        found, is_any = f"FerroObject.At((nint){given})", wanted.rstrip("?") == "FerroObject"
        if wanted.endswith("?"):
            return None, found if is_any else f"{found} as {wanted[:-1]}"
        return None, f"{found}!" if is_any else f"({wanted}){found}!"
    form = imported(rust)
    held = f"default(FerroHeld).Read(in *{given}, 0)" if form == "FerroObjectForm*" else f"NativeResources.Read({given})" if form == "ValueForm*" else f"FerroReceivers.At((nint){given})"
    return (None, f"{held} as {wanted[:-1]}") if wanted.endswith("?") else (f"{held} is {wanted} o{at}", f"o{at}")


def given_table(source: str, name: str, methods: dict) -> list:
    """The constructor of a class that gives FerroUI its functions, where the class has all of a table."""
    called = {known: pascal(known) if "?." in text else ("Set" if text.startswith("set ") else "") + re.match(r"(?:get |set |throw )?([\w.]+)(?:\(|\|| \+= )", text)[1].rpartition(".")[2] for known, text in methods.items()}
    for struct, body in re.findall(r"^pub struct (\w+) \{$(.*?)^\}$", source, re.S | re.M):
        giver = re.search(rf'extern "C" fn ferro_dotnet_(\w+)\(\w+: \*const {struct}\)', source)
        if giver and set(re.findall(r"^    pub (\w+): ", body, re.M)) == set(called):
            pointers = ", ".join(f"{pascal(known)} = &{method}Called" for known, method in called.items())
            return [f"        static {name}()", "        {", f"            var calls = new {struct} {{ {pointers} }};", f"            FerroImports.{pascal(giver[1])}(&calls);", "            Started();", "        }",
                    "        static partial void Started();"]
    return []


RECEIVERS = [
    "namespace FerroUI.DotNet.Interop",
    "{",
    "    internal static class FerroReceivers",
    "    {",
    "        /// <summary>The object of a handle, or null for none.</summary>",
    "        internal static object? At(nint handle) => handle == 0 ? null : GCHandle.FromIntPtr(handle).Target;",
    "",
    "        /// <summary>Says what a member of an object threw on a thread that draws, where nobody calls FerroUI who could get it.</summary>",
    "        internal static void Log(nint handle, string member, Exception e)",
    "        {",
    "            var of = At(handle);",
    "            global::FerroUI.Logging.Logger.TryGet(global::FerroUI.Logging.LogEventLevel.Error, global::FerroUI.Logging.LogArea.Visual)?.Log(of, $\"Exception in {of?.GetType().Name}.{member} {{0}}\", e);",
    "        }",
    "    }",
    "}",
]


PACKAGE_USINGS = [f"using {space};" for space in ("System", "System.Runtime.CompilerServices", "System.Runtime.InteropServices", "System.Text", "FerroUI.Media", "FerroUI.DotNet.Interop")]


def starter(name: str, declared: tuple, method: str, owner: str) -> list:
    """The call of a function of FerroUI that takes a function of .NET, and with it the object it is called for: that lives from then on, as FerroUI
    may call it until the process ends. What the function makes is the result. Of several functions it takes, all call that method."""
    doc, arguments, _ = declared
    known = [tuple(map(str.strip, argument.split(":", 1))) for argument in arguments.split(",") if argument.strip()]
    taken, given, makes = [], [], False
    for at, (argument, kind) in enumerate(known):
        before = known[at - 1][1] if at else ""
        if kind == "*const c_char":
            taken.append(f"string? {camel(argument)}")
            given.append(camel(argument))
        elif before == "*const c_char":
            continue
        elif argument == "owner":
            taken.append(f"{owner}? owner")
            given.append("owner is null ? null : (void*)GCHandle.ToIntPtr(GCHandle.Alloc(owner))")
        elif argument == "out":
            makes = True
            given.append("&made")
        elif kind in callbacks():
            given.append(f"&{method}Called")
        else:
            taken.append(f"{imported(kind)} {camel(argument)}")
            given.append(camel(argument))
    called = f"FerroNative.Check(FerroImports.{pascal(name)}({', '.join(given)}));"
    return [*documentation(doc, "        "), f"        private static {'FerroOwned' if makes else 'void'} {pascal(name)}({', '.join(taken)})", "        {",
            *(["            ulong made;"] if makes else []), "            " + called, *(["            return new(made);"] if makes else []), "        }"]


def heard_event(owner: str, events: list, call: str, given: str) -> list:
    """What FerroUI hears of the events of an object, which is given as in `received`: the number it gave goes to the call for as long as FerroUI wants it, on
    the thread that said so, and of several events the place of the one that came. Neither keeps the object: it has the handler, and FerroUI the number."""
    pattern = received(given, 0, owner)[0]
    several = len(events) > 1
    tell = f"FerroCalls.{call}(p1{', what' if several else ''})"
    handler = f"(_, _) => {{ if (thread.CheckAccess()) {tell}; else thread.Post(() => {tell}); }};"
    names = [f"heard[{at}]" if several else "heard" for at in range(len(events))]
    return ["        [ThreadStatic] private static Dictionary<long, Action>? t_heard;", "        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]",
            f"        private static void {events[0]}Called({imported(given)} p0, long p1, byte p2)", "        {", "            try", "            {", "                if (p2 == 0)", "                {",
            "                    if (t_heard?.Remove(p1, out var end) == true) end();", "                    return;", "                }",
            f"                if ({pattern.replace(' is ', ' is not ')}) return;",
            f"                var (of, thread) = (new WeakReference<{owner}>(o0), global::FerroUI.Threading.Dispatcher.UIThread);",
            *(["                EventHandler Told(int what) => " + handler, f"                EventHandler[] heard = [{', '.join(f'Told({at})' for at in range(len(events)))}];"] if several else ["                EventHandler heard = " + handler]),
            *(f"                o0.{event} += {name};" for name, event in zip(names, events)),
            "                (t_heard ??= [])[p1] = () => { if (of.TryGetTarget(out var known)) " + ("{ " if several else "") + " ".join(f"known.{event} -= {name};" for name, event in zip(names, events)) + (" }" if several else "") + " };", "            }",
            "            catch (Exception e) { FerroElementBridge.Failed(e); }", "        }"]


# How what an object answers goes to the place FerroUI has for it: a list or a text to one that takes bytes.
ANSWERED = {"string": "FerroImports.AssetGive(p{0}, Encoding.UTF8.GetBytes(found))", "int[]": "FerroImports.AssetGive(p{0}, MemoryMarshal.AsBytes<int>(found))",
            "double[]": "FerroImports.AssetGive(p{0}, MemoryMarshal.AsBytes<double>(global::FerroUI.Media.Described.Write(found)))"}


def answered_by(known: str, said: re.Match, rust: list) -> list:
    """What the object answers that a member of a class of .NET has at the time, if any: 0 where that has none, or the object has no answer. A `double[]` is
    what `Described` writes for the answer (`written`)."""
    of, method, wanted, written = said.groups()
    at = len(rust) - 1
    given = "" if wanted is None else f"({', '.join(received(rust[i], i, kind)[1] for i, kind in enumerate(filter(None, wanted.split(', '))))})"
    gives = ANSWERED.get(written, f"*({written}*)p{{0}} = found").format(at)
    parameters = ", ".join(f"{'byte' if kind == 'bool' else imported(kind)} p{i}" for i, kind in enumerate(rust))
    return ["        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]", f"        private static byte {pascal(known)}Called({parameters})", "        {", "            try", "            {",
            f"                if ({of}?.{method}{given} is not {{ }} found) return 0;", f"                {gives};", "                return 1;", "            }",
            "            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }", "        }"]


def csharp_receivers(receivers: dict, before: list) -> str:
    """What FerroUI calls in .NET through a function it was given: one that takes what crosses, turns it into what the method of .NET
    takes, and keeps what that throws from crossing back. An object is given by its weak handle or by its form; the method is not called for
    one that is gone. `Type.Method` is a method of the object that comes first, which has the type, with `get` before it a property, and an object
    of FerroUI is the one .NET has for it. `to Type` writes the answer at the last parameter, and after `else` is the number of the argument such a
    call gives back. One that `finds` has a last parameter of its own for what it finds, whose form the object writes when it found something. What the method
    throws is told, or answered with nothing after `quiet`; `last` frees the handle of the object after the call; or it is given by the method after `throws` to the place of the result, which is the last argument, with -1.
    `Type.Event += Call` has FerroUI hear an event by the number it gives (`heard_event`), and `Type.One|Other += Call` several. `set Type.Property(T*)` sets a
    property to a value that lies there, and `GCHandle.Free()` frees the handle. What one that is `logged` throws goes to the log, as nobody waits for it. With `handle` the answer is the handle of the object, and one that `gives Call` gives it to a call.
    `Class.Member?.Property to Type`, or with `(what it takes)` a method, asks the object a member has at the time (`answered_by`).
    An answer that need not be there has a number for none after `or`, and one that is `kept` crosses as a handle that keeps it. `throw Type(…)` has the call that
    is under way throw an exception made of what crosses.
    One that finds an object in a last parameter of its own answers with `out handle` the handle of it, 0 where it found none, and with `out Struct` whether it found one, which it writes at the last parameter as the struct.
    A class with all functions of a table gives it to FerroUI before it is used, for which it has a `Start`, and does what its `Started` has to do then."""
    out = []
    for owner, (file, methods) in receivers.items():
        source = (ROOT / "bindings/dotnet/native/src" / file).read_text(encoding="utf-8")
        space, _, name = owner.rpartition(".")
        table = given_table(source, name, methods)
        # A class whose methods are those of its objects starts with the first of them.
        if table and not any(text.startswith(f"{name}.") for text in methods.values()):
            table += ["        /// <summary>FerroUI has the functions of the class from now on.</summary>", "        internal static void Start() { }"]
        out += ["", f"namespace {space}", "{", f"    unsafe partial class {name}", "    {", *table]
        for known, text in methods.items():
            found = re.search(rf'\b{known}(?::| =)\s*(?:Option<)?(?:unsafe )?extern "C" fn\((.*?)\)(?: -> (\w+))?', source, re.S)
            named = [re.match(r"\s*(?:(\w+): )?(.*\S)", argument, re.S).groups() for argument in found[1].split(",") if argument.strip()]
            rust = [kind for _, kind in named]
            if event := re.fullmatch(r"([\w.]+)\.([\w|]+) \+= (\w+)", text):
                out += heard_event(event[1], event[2].split("|"), event[3], rust[0])
                continue
            answers = found[2] in ("bool", "u8")
            if said := re.fullmatch(r"([\w.]+)\?\.(\w+)(?:\((.*?)\))? to ([\w.]+(?:\[\])?)", text):
                out += answered_by(known, said, rust)
                continue
            returned = "byte" if answers else imported(found[2] or "c_void")
            is_logged, text = text.endswith(" logged"), text.removesuffix(" logged")
            is_kept, text = text.endswith(" kept"), text.removesuffix(" kept")
            is_thrown, text = text.startswith("throw "), text.removeprefix("throw ")
            text, _, none = text.partition(" or ")
            is_read, own, method, wanted, written, other, quiet, is_last, throws, gives, found_as = re.fullmatch(r"(get |set )?(?:([\w.]+)\.)?(\w+)\((.*?)\)(?: to ([\w.]+)| else (\d+)| (quiet)| (last)| throws (\w+)| finds| handle| gives (\w+)| out (\w+))?", text).groups()
            finds = text.endswith(" finds")
            thrown_type, own = f"{own}.{method}", None if is_thrown else own
            at, patterns, arguments = (1, [], []) if own == "GCHandle" else (1, [received(rust[0], 0, own)[0]], []) if own else (0, [], [])
            for kind in filter(None, re.split(r", (?![^<]*>)(?![^{]*\})", wanted)):
                pattern, argument = received(rust[at], at, kind, named[at:])
                patterns += [pattern] if pattern else []
                arguments.append(argument)
                at += len(rust) - at if kind.endswith("}") else 3 if kind == "message" else 2 if kind.rstrip("?") in ("string", "Point", "CultureInfo", "nint[]") else 1
            assert at == len(rust) - bool(written or finds or found_as not in (None, "handle")), f"{owner}.{method} takes {at} of {len(rust)} parameters"
            call = f"{'GCHandle.FromIntPtr((nint)p0).' if own == 'GCHandle' else 'o0.' if own else ''}{method}" + (f" = *{arguments[0]}" if is_read == "set " else "" if is_read else f"({', '.join(arguments)})") + (" ? (byte)1 : (byte)0" if answers else "")
            call = f"FerroElementBridge.Failed(new {thrown_type}({', '.join(arguments)}))" if is_thrown else f"(nint)FerroKnown.Keep({call})" if is_kept else f"{call} ?? {none}" if none else call
            call = f"{call}?.FerroHandle ?? 0" if text.endswith(" handle") else f"FerroImports.{gives}({call})" if gives else call
            call = f"*({written}*)p{at} = {call}" if written else call
            call = f"o0.{method}({', '.join(arguments)}, out var found) && NativeResources.Write(o0, found, p{at}) ? (byte)1 : (byte)0" if finds else call
            method = ("Set" if is_read == "set " else "") + method
            missing = f"p{other}" if other else "default"
            if found_as:
                asked = " && ".join([*patterns, f"{'o0.' if own else ''}{method}({', '.join([*arguments, 'out var found'])})"])
                call = f"return {asked} ? found.FerroHandle : 0;" if found_as == "handle" else f"if (!({asked})) return 0; *({found_as}*)p{at} = found.Sent; return 1;"
            elif returned == "void":
                call = "".join(f"if ({' && '.join(patterns)}) " if patterns else "") + call + ";"
            else:
                call = f"return {' && '.join(patterns)} ? {f'({call})' if answers else call} : {missing};" if patterns else f"return {call};"
            parameters = ", ".join(f"{'byte' if kind == 'bool' else imported(kind)} p{i}" for i, kind in enumerate(rust))
            thrown = f'catch (Exception e) {{ FerroReceivers.Log((nint)p0, "{method}", e);{"" if returned == "void" else f" return {missing};"} }}' if is_logged else f"catch (Exception e) {{ {throws}(e, p{len(rust) - 1}); return -1; }}" if throws else f"catch (Exception) {{ {'' if returned == 'void' else f'return {missing}; '}}}" if quiet else (
                f"catch (Exception e) {{ FerroElementBridge.Failed(e);{'' if returned == 'void' else f' return {missing};'} }}")
            out += ["        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]", f"        private static {returned} {method}Called({parameters})", "        {",
                    f"            try {{ {call} }}", f"            {thrown}", *(["            finally { GCHandle.FromIntPtr((nint)p0).Free(); }"] if is_last else []), "        }"]
            started = re.compile(rf'pub (?:unsafe )?extern "C" fn ferro_dotnet_(\w+)\([^)]*: {known}, owner: \*mut c_void')
            for start in started.findall(source):
                out += starter(start, rust_functions()["ferro_dotnet_" + start], method, own or re.split(r", (?![^<]*>)", wanted)[0])
        out += ["    }", "}"]
    return "\n".join([
        "// <auto-generated/>",
        "// Generated by scripts/generate_dotnet_bridge.py from `bridge.json` and the Rust source. Do not edit by hand.",
        "#nullable enable",
        *before,
        *out,
        "",
    ])


# How what a member of an automation peer takes and returns crosses in C#: what reads it from a value, and what writes what a call returned to it.
PEER_TYPES = {
    "bool": ("bool", "{0}.Whole != 0", "{0}.Whole = {1} ? 1 : 0"), "i32": ("int", "(int){0}.Whole", "{0}.Whole = {1}"), "f64": ("double", "{0}.X", "{0}.X = {1}"),
    "Decimal": ("decimal", "Unsafe.As<double, decimal>(ref Unsafe.AsRef(in {0}.X))", "Unsafe.As<double, decimal>(ref {0}.X) = {1}"),
    "Rect": ("Rect", "AreaOf({0})", "{0} = Of({1})"), "String": ("string", "TextOf({0})!", "{0} = Of({1})"), "Option<String>": ("string?", "TextOf({0})", "{0} = Of({1})"),
    "Option<&str>": ("string?", "TextOf({0})", ""), "Option<Ref<AutomationPeer>>": ("AutomationPeer?", "Take((ulong){0}.Whole)", "{0}.Whole = (long)({1}?.FerroHandle ?? 0)"),
    "Option<Vec<Ref<AutomationPeer>>>": ("IReadOnlyList<AutomationPeer>?", "PeersOf({0})", "{0} = Of({1})"),
    "Vec<Ref<AutomationPeer>>": ("IReadOnlyList<AutomationPeer>", "PeersOf({0})!", "{0} = Of({1})"),
    "Rc<Vec<Ref<AutomationPeer>>>": ("IReadOnlyList<AutomationPeer>", "PeersOf({0})!", "{0} = Of({1})"),
}


def peer_type(rust: str) -> tuple:
    """The three of `PEER_TYPES` for a type: a pattern crosses as the peer that has it, and an enum as its number."""
    if rust in PEER_TYPES:
        return PEER_TYPES[rust]
    if rust == "()" or rust.startswith("Result<()"):
        return ("void", "{0}", "{1}")
    if pattern := re.fullmatch(r"Option<Rc<dyn (\w+)>>", rust):
        return (pattern[1] + "?", "Take((ulong){0}.Whole) as " + pattern[1], "{0}.Whole = (long)(({1} as AutomationPeer)?.FerroHandle ?? 0)")
    if known := re.fullmatch(r"Option<(\w+)>", rust):
        return (known[1] + "?", "{0} is {{ Whole: >= 0 and var known }} ? (" + known[1] + ")known : null", "{0}.Whole = (long?){1} ?? -1")
    return (rust, "(" + rust + "){0}.Whole", "{0}.Whole = (long){1}")


def csharp_peers() -> str:
    """The members of the automation peers, the patterns, the classes and the properties under the numbers both sides know them by, from the tables in
    `managed_automation.rs`: what calls the member FerroUI asks for."""
    source = PEERS.read_text(encoding="utf-8")

    def table(name: str) -> str:
        start = source.index(f"\n{name}! {{\n")
        return source[start:source.index("\n}\n", start)]

    def members(text: str) -> list:
        found = re.findall(r"^ {8,12}(\d+) (\w+)\((.*?)\) -> (.*),$", text, re.M)
        return sorted([(int(number), pascal(name), [part.split(": ") for part in taken.split(", ") if part], returned) for number, name, taken, returned in found], key=lambda item: item[0])

    def given(taken: list, value: str) -> list:
        """What is read from a value for the arguments: two of them are in two numbers."""
        numbers = [f"{value}.X", f"{value}.Y"]
        return [numbers[at] if kind == "f64" else f"({kind}){numbers[at]}" if kind == "ScrollAmount" else peer_type(kind)[1].format(value) for at, (_, kind) in enumerate(taken)]

    def answer(name: str, call: str, taken: list, returned: str, is_property: bool) -> list:
        arguments = given(taken, "(*value)")
        # What is read comes first: a call may have others cross.
        before = f"var given = {arguments[0]}; " if len(arguments) == 1 else ""
        called = call if is_property else f"{call}({'given' if before else ', '.join(arguments)})"
        called = f"_children = {called}" if name.endswith("ChildrenCore") else called
        said = f"{before}{peer_type(returned)[2].format('(*value)', called)}; break;"
        return [f"                case PeerMember.{name}: {{ {said} }}" if before else f"                case PeerMember.{name}: {said}"]

    classes = [(name, members(text)) for name, text in re.findall(r"^    (\w+) \{\n(.*?)^    \}", table("members"), re.M | re.S)]
    patterns = [(int(number), name, members(text)) for number, name, text in re.findall(r"^    (\d+) (\w+) \{\n(.*?)^    \}", table("providers"), re.M | re.S)]
    kinds = re.findall(r"^    (\d+) (\w+)\((\w+)\),$", table("peers"), re.M)
    values = [("1", "string", *peer_type("String")[1:]), *((number, *peer_type(rust)) for number, rust in re.findall(r"^    (\d+) (\w+),$", table("kinds"), re.M))]
    properties = [f"{owner}.{pascal(name)}" for owner, name in re.findall(r"^    \d+ (\w+)::(\w+),$", table("properties"), re.M)]
    refusals = re.findall(r"^    (\d+) (\w+),$", table("refusals"), re.M) + [(re.search(r"^const FORMAT: i32 = (\d+);", source, re.M)[1], "Format")]
    has_pattern = re.search(r"^const HAS_PATTERN: i32 = (\d+);", source, re.M)[1]
    named = [(name, number) for _, all_of in classes for number, name, *_ in all_of] + [("HasPattern", has_pattern)]
    named += [(pattern[1:] + name, number) for _, pattern, all_of in patterns for number, name, *_ in all_of]

    def returns(name: str, returned: str) -> bool:
        return not name.startswith("Get") and peer_type(returned)[0] != "void"

    out = ["// <auto-generated/>", "// Generated by scripts/generate_dotnet_bridge.py from the tables in managed_automation.rs. Do not edit by hand.", "#nullable enable",
           "using System.Runtime.CompilerServices;", "using FerroUI.Automation.Provider;", "using FerroUI.Controls;", "", "namespace FerroUI.Automation.Peers", "{",
           "    /// <summary>What FerroUI and .NET ask each other for of a peer.</summary>", "    internal enum PeerMember", "    {",
           *(f"        {name} = {number}," for name, number in named), "    }", "",
           "    /// <summary>The classes of peers that are only bases, by their numbers. The others have a function of their own.</summary>", "    internal enum PeerKind", "    {",
           "        AutomationPeer = 0,", "        UnrealizedElementAutomationPeer = 1,", *(f"        {name} = {number}," for number, name, _ in kinds), "    }", "",
           "    unsafe partial class AutomationPeer", "    {", "        /// <summary>A value of a type that both sides have, or null.</summary>",
           f"        private static object? AnyOf(in PeerValue value) => value.Kind switch {{ {', '.join(f'{number} => {reads.format('value')}' for number, _, reads, _ in values)}, _ => null }};", "",
           "        private static PeerValue OfAny(object? any)", "        {", "            PeerValue value = default;", "            switch (any)", "            {",
           *(f"                case {kind} known: {writes.format('value', 'known')}; value.Kind = {number}; break;" for number, kind, _, writes in values),
           "            }", "            return value;", "        }", "",
           "        /// <summary>What a member that refused throws.</summary>",
           "        private static Exception Refused(in PeerValue value) => value.Kind switch { "
           + ", ".join(f"{number if at else '_'} => new {name}Exception(TextOf(value)!)" for at, (number, name) in reversed(list(enumerate(refusals)))) + " };", "    }"]
    for at, (owner, all_of) in enumerate(classes):
        out += ["", f"    unsafe partial class {owner}", "    {"]
        if at == 0:
            out += ["        /// <summary>The patterns by their numbers.</summary>", f"        private static readonly Type[] s_patterns = [{', '.join(f'typeof({name})' for _, name, _ in patterns)}];", "",
                    "        /// <summary>The properties whose changes cross, by their numbers.</summary>", "        private static readonly AutomationProperty[] s_properties =", "        [",
                    *(f"            {name}," for name in properties), "        ];", "", "        /// <summary>Makes the peer of FerroUI an object of the class has.</summary>",
                    "        private protected virtual int New(ulong owner, ulong* made) => FerroImports.PeerNew((int)PeerKind.AutomationPeer, owner, made);", "",
                    "        /// <summary>Whether a class has members of its own FerroUI has to ask for: one of an application, or one of the package FerroUI has no peer of.</summary>",
                    "        private protected virtual bool IsOfApplication => true;", "", "        /// <summary>Calls the member FerroUI asks for. False: the class has none with the number.</summary>"]
        out += [f"        private protected {'virtual' if at == 0 else 'override'} bool Answer(int member, PeerValue* value)", "        {", "            switch ((PeerMember)member)", "            {"]
        for number, name, taken, returned in all_of:
            out += answer(name, name, taken, returned, name == "Scroller")
        if at == 0:
            out.append(f"                case PeerMember.HasPattern: {peer_type('bool')[2].format('(*value)', 'GetProviderCore(s_patterns[(int)value->Whole]) != null')}; break;")
            for _, pattern, others in patterns:
                for number, name, taken, returned in others:
                    out += answer(pattern[1:] + name, f"GetProvider<{pattern}>()!.{name}", taken, returned, returns(name, returned))
        out += [f"                default: return {'false' if at == 0 else 'base.Answer(member, value)'};", "            }", "            return true;", "        }", "    }"]
    out += ["", "    /// <summary>A peer FerroUI made that is not the one of a control.</summary>", "    internal sealed class FerroAutomationPeer : UnrealizedElementAutomationPeer", "    {",
            "        private protected override bool IsOfApplication => false;"]
    for number, name, taken, returned in classes[0][1]:
        kind, reads, _ = peer_type(returned)
        parameters = ", ".join(f"{peer_type(rust)[0]} {argument}" for argument, rust in taken)
        call = f"Core(PeerMember.{name}{', new() { Whole = (long)(' + taken[0][0] + '?.FerroHandle ?? 0) }' if taken else ''})"
        out.append(f"        protected {'internal ' if name == 'TrySetParent' else ''}override {kind} {name}({parameters}) => {reads.format(call)};")
    return "\n".join([*out, "    }", "}", ""])


CALLED = re.compile(r"\binternal (?:sealed )?override ((?:unsafe )?[\w.<>?]+ )(Element[A-Z]\w*)\(")


def csharp_virtuals(classes: dict) -> str:
    """The members of a class that the classes below it answer with (`virtuals`), as most of them are generated here: by the member as `Name(Type name): Type = answer`,
    without brackets for a property and without an answer for one that does nothing, what it is about."""
    out = ["// <auto-generated>scripts/generate_dotnet_bridge.py, from bindings/dotnet/bridge.json</auto-generated>", "#nullable enable", "using System;", "using FerroUI.Data;", "using FerroUI.Interactivity;", ""]
    for full, members in classes.items():
        space, _, name = full.rpartition(".")
        out += [f"namespace {space}", "{", f"    partial class {name}", "    {"]
        for member, about in members.items():
            access, called, takes, returned, answer = re.fullmatch(r"(internal|private protected) (\w+)(\(.*\))?(?:: ([\w.?]+) = (\w+))?", member).groups()
            out += [*wrap(f"<summary>{code(about)}</summary>", "        /// "),
                    f"        {access} {'unsafe ' if '*' in (takes or '') else ''}virtual {returned or 'void'} {called}{takes or ''} {f'=> {answer};' if returned else '{ }'}"]
        out += ["    }", "}", ""]
    return "\n".join(out)


def sealed(files: list[tuple[Path, str]]) -> list[tuple[Path, str]]:
    """The files with every member FerroUI calls sealed that one class alone overrides: the class a mock makes at run time would override it too, and answer for the control."""
    given = {path for path, _ in files}
    written = [path.read_text(encoding="utf-8") for path in CSHARP_SOURCES.glob("*/Runtime/*.cs") if path not in given]
    found = collections.Counter(name for text in [*(text for _, text in files), *written] for _, name in CALLED.findall(text))
    return [(path, CALLED.sub(lambda known: f"internal sealed override {known[1]}{known[2]}(" if found[known[2]] == 1 else known[0], text) if path.suffix == ".cs" else text) for path, text in files]


def layout(files: list[tuple[Path, str]]) -> int:
    """The number of what the two sides have to agree on beside the functions of the C ABI: the Rust that is written here, and what the C# of the binding itself knows of the Rust that is
    not. Comments and spaces do not count."""
    return number_of("".join(re.sub(r"//[^\n]*", "", text).split()) for path, text in files if path.suffix == ".rs" or path.parent == CSHARP_SHARED.parent)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="write nothing; exit 1 if a file is stale")
    check = parser.parse_args().check
    table = json.loads(TABLE.read_text(), object_pairs_hook=once)
    calls = [Call(entry) for entry in table["calls"]]
    kinds = {name for entry in table["enums"] if entry["name"] == "FerroThemeKind" for _, name, _ in constants(entry)}
    stale = 0

    def settled(path: Path, text: str) -> int:
        """Whether a file is another than it should be, which is written."""
        if path.exists() and path.read_text() == text:
            return 0
        if check:
            print(f"{path.relative_to(ROOT)} is stale: run python3 scripts/generate_dotnet_bridge.py", file=sys.stderr)
        else:
            path.parent.mkdir(exist_ok=True)
            path.write_text(text)
            print(f"{path.relative_to(ROOT)} written")
        return 1

    structs = "\n".join((ROOT / path).read_text(encoding="utf-8") for path, names in table["imports"].items() if names)
    # The functions of this one are read below.
    options = rust_options(table)
    stale += settled(RUST_OPTIONS, options)
    files = sealed([(RUST, rust(table, calls)), (CSHARP, csharp(table, calls)),
                       (CSHARP_SHARED, csharp_shared(table)), (CSHARP_SHARED_CODE, dotnet_shared_code.csharp(sys.modules[__name__], SHARED_CODE.read_text(encoding="utf-8"), {entry["in"] for entry in table["places"]}, structs)),
                       (CSHARP_BACKENDS, csharp_backends(table)),
                       *((CSHARP_SOURCES / package / ("Generated" if package.startswith("FerroUI.DotNet.") else "Runtime") / "Objects.g.cs", csharp_objects(table, package)) for package in dict.fromkeys(entry["package"] for entry in table["parts"] if "package" in entry)),
                       (RUST_EVENTS, rust_events(table)), (CSHARP_EVENTS, csharp_events(table)),
                       (CSHARP_MEMBERS, csharp_members(table)),
                       *((CSHARP_SOURCES / package / "Runtime/ElementMembers.g.cs", csharp_members(table, package)) for package in filter(None, dict.fromkeys(package_of(table, name) for name in table["classes"]))),
                       (CSHARP_CALLS, csharp_calls(calls)), (RUST_CELLS, rust_cells()), (CSHARP_CELLS, csharp_cells()), (CSHARP_IMPORTS, csharp_imports(table)),
                       *((ROOT / CSHARP_CHANGED.format(package), csharp_changed(classes, table["raised"])) for package, classes in table["changed"].items()),
                       (CSHARP_ARGUMENTS, csharp_arguments(table, "FerroUI.Base")),
                       (CSHARP_CONTROL_ARGUMENTS, csharp_arguments(table, "FerroUI.Controls")), (CSHARP_TABLE, csharp_table(table)), (CSHARP_KINDS, csharp_kinds()),
                       (CSHARP_DRAWING, csharp_drawing()), (CSHARP_RECEIVERS, csharp_receivers(table["receivers"], RECEIVERS)),
                       (CSHARP_CONTROL_RECEIVERS, csharp_receivers(table["control_receivers"], ["using System.Runtime.InteropServices;"])),
                       (CSHARP_CONTROL_ANSWERS, csharp_answers(table["control_answers"], table["lent"])), (CSHARP_LISTS, csharp_lists(table, "ferroui_controls")),
                       (CSHARP_SOURCES / "FerroUI.Base/Runtime/Lists.g.cs", csharp_lists(table, "ferroui_base")),
                       (CSHARP_SOURCES / "FerroUI.Base/Runtime/PlainValues.g.cs", csharp_plain(table)), (CSHARP_SOURCES / "FerroUI.Base/Runtime/Described.g.cs", csharp_described(table)),
                       (CSHARP_SOURCES / "FerroUI.Base/Runtime/PathNodes.g.cs", csharp_path_nodes(table)),
                       (CSHARP_SOURCES / "FerroUI.Controls/Runtime/Peers.g.cs", csharp_peers()),
                       *((CSHARP_SOURCES / package / "Runtime/Options.g.cs", csharp_options(table, package)) for package in table["options"]),
                       *((CSHARP_SOURCES / package / "Runtime/ResourceMembers.g.cs", csharp_resources(table, package)) for package in table["resources"]),
                       *((CSHARP_SOURCES / package / "Runtime/Receivers.g.cs", csharp_receivers(receivers, PACKAGE_USINGS)) for package, receivers in table["package_receivers"].items()),
                       *((CSHARP_SOURCES / package / "Runtime/Virtuals.g.cs", csharp_virtuals(classes)) for package, classes in table["virtuals"].items()),
                       *((CSHARP_SOURCES / path, csharp_themes(themes, kinds)) for path, themes in table["themes"].items())])
    number = layout([(RUST_OPTIONS, options), *files])
    # The library reads `shared.rs` itself when it is compiled, so one that has another state of it than these files is found too.
    both = number ^ number_of([SHARED_CODE.read_text(encoding="utf-8")])
    version = re.search(r"<FerroPackageVersion>([^<]+)<", PACKAGES.read_text(encoding="utf-8"))[1]
    about, of = "A number for what both sides know of each other's memory and calls", "The version of the packages this is of, for the message where the other side is of another one"
    numbers = {RUST: f"\n/// {about}, without `shared.rs`.\npub const LAYOUT: u64 = {number};\n/// {of}.\npub const VERSION: &std::ffi::CStr = c\"{version}\";\n",
               CSHARP_SHARED: f"\nunsafe partial class FerroBound\n{{\n    /// <summary>{about}.</summary>\n    public const ulong Layout = {both}UL;\n"
                              f"    /// <summary>{of}.</summary>\n    public const string Version = \"{version}\";\n}}\n"}
    for path, text in files:
        stale += settled(path, text + numbers.get(path, ""))
    return 1 if check and stale else 0


if __name__ == "__main__":
    sys.exit(main())
