#nullable enable
using System;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>A rectangle as the layout gives it: x, y, width, height.</summary>
[StructLayout(LayoutKind.Sequential)]
public readonly struct FerroRect
{
    public readonly double X, Y, Width, Height;
}

/// <summary>What the layout of FerroUI knows of an element, where it is (<c>LayoutPlaces</c>): reading it takes no call.</summary>
public static unsafe partial class FerroLayout
{
    private static readonly LayoutPlaces s_places = Load();

    private static LayoutPlaces Load()
    {
        FerroNative.EnsureLoaded();
        return FerroImports.LayoutPlaces();
    }

    /// <summary>The place in an element, after what .NET wrote has had its effects.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void* At(nint element, uint place)
    {
        FerroSharedRing.FlushIfPending();
        return (byte*)element + place;
    }

    /// <summary>The width is not a number where the element was never arranged.</summary>
    public static FerroRect PreviousArrange(nint element) => *(FerroRect*)At(element, s_places.PreviousArrange);
    public static FerroRect Bounds(nint element) => *(FerroRect*)At(element, s_places.Bounds);
    public static (double Width, double Height) DesiredSize(nint element) => Size(element, s_places.DesiredSize);
    /// <summary>The width is not a number where the element was never measured.</summary>
    public static (double Width, double Height) PreviousMeasure(nint element) => Size(element, s_places.PreviousMeasure);

    private static (double Width, double Height) Size(nint element, uint place)
    {
        var size = (double*)At(element, place);
        return (size[0], size[1]);
    }
    public static bool IsMeasureValid(nint element) => (*(byte*)At(element, s_places.Flags) & s_places.MeasureValid) != 0;
    public static bool IsArrangeValid(nint element) => (*(byte*)At(element, s_places.Flags) & s_places.ArrangeValid) != 0;
}

/// <summary>What a box that completes the text asks or tells .NET (<c>managed_search.rs</c>).</summary>
public enum FerroSearch
{
    TextFilter, ItemFilter, TextSelector, ItemSelector, Populate, Cancel, Populating, Populated, Opening, Opened, Closing, Closed, View, Selected, Select, Key,
}

/// <summary>The members whose receivers are written by hand; the others are generated (<c>bridge.json</c>).</summary>
public partial interface IFerroElement
{
    ulong ElementBuildTemplate(object template, long scope) => default;

    /// <summary>What a template of .NET built last is no longer in the element.</summary>
    void ElementTemplateRemoved() { }

    /// <summary>The text of an item, where FerroUI shows one itself.</summary>
    string? ElementItemText(int index) => default;

    /// <summary>A member of <c>ILogicalScrollable</c>, with the values it takes and returns.</summary>
    long ElementScroll(FerroScrollMember member, Span<double> values, IFerroElement? target) => default;

    /// <summary>An event of the input, for the handlers of the object or for the member it overrides.</summary>
    void ElementInput(ref FerroInputEvent input) { }

    /// <summary>Items joined the selection of an items control, and others left it: their indexes, and how many each are. One that leaves
    /// the items too has the index -1 - n, as the n-th that leaves.</summary>
    void ElementSelectionChanged(ReadOnlySpan<int> indexes, int added, int removed) { }

    /// <summary>The same for a tree: the objects of the controls that have the items, and for each item the number of its control and its index.</summary>
    void ElementTreeSelectionChanged(ReadOnlySpan<nint> owners, ReadOnlySpan<int> places, int added, int removed) { }

    /// <summary>What a box that completes the text asks or tells, with a text as UTF-8 and numbers. A text is written into
    /// <paramref name="reply"/> where it has room: how many bytes it has.</summary>
    int ElementSearch(FerroSearch what, ReadOnlySpan<byte> text, ReadOnlySpan<int> numbers, Span<byte> reply) => default;

    /// <summary>A pseudo class of an element whose classes are watched.</summary>
    void ElementClassChanged(string name, bool has) { }

    /// <summary>Attaches the object at the end of <paramref name="path"/>, the handles of elements below this one.</summary>
    void ElementFind(ReadOnlySpan<ulong> path) { }
}

/// <summary>The kind of a value (<c>FERRO_VALUE_*</c>).</summary>
public enum FerroValueKind
{
    Null, Bool, I64, F64, Text, Handle, Color, Thickness, Point, Size, Rect, Enum, Buffer, Unset,
}

/// <summary>A value with its kind, as the C interface of FerroUI has it.</summary>
[StructLayout(LayoutKind.Explicit, Size = 40)]
public readonly unsafe struct FerroValue
{
    [FieldOffset(0)] public readonly FerroValueKind Kind;
    [FieldOffset(8)] public readonly long Integer;
    [FieldOffset(8)] public readonly double X;
    [FieldOffset(16)] public readonly double Y;
    [FieldOffset(8)] private readonly byte* _text;
    [FieldOffset(16)] private readonly long _length;

    public string Text() => Kind == FerroValueKind.Text ? System.Text.Encoding.UTF8.GetString(_text, (int)_length) : "";
}

public delegate void FerroInputEnd(ref FerroInputEvent input);

/// <summary>The members of <c>ILogicalScrollable</c> FerroUI asks a control of .NET for (<c>managed_scroll.rs</c>).</summary>
public enum FerroScrollMember
{
    Extent, Viewport, Offset, SetOffset, CanScroll, SetCanHorizontally, SetCanVertically, IsEnabled, ScrollSize, PageScrollSize,
    BringIntoView, ControlInDirection, RaiseInvalidated, Listen,
}

/// <summary>
/// The one way between an element of FerroUI and the .NET object that owns it. The layout, the templates and
/// the items are those of FerroUI; a class of .NET overrides members of it, and FerroUI calls them here.
/// </summary>
public static unsafe partial class FerroElementBridge
{
    private static bool s_registered;

    /// <summary>The exception an override threw below a call into FerroUI: no frame of it can be unwound, so the
    /// call returns and throws it again.</summary>
    [ThreadStatic] private static ExceptionDispatchInfo? s_pending;
    [ThreadStatic] private static int s_calls;

    /// <summary>Builds the panel of an items control from its template.</summary>
    public static Func<object, ulong>? PanelBuilder { get; set; }

    private static IFerroElement? Of(void* data)
        => data != null ? GCHandle.FromIntPtr((IntPtr)data).Target as IFerroElement : null;

    private static IFerroElement? OfHandle(ulong handle) => Of(FerroNative.Api->ManagedData(handle));

    public static void Failed(Exception e)
    {
        // A write of .NET that is under way throws it to who wrote the value.
        if (FerroImports.Thrown() || s_calls > 0)
        {
            s_pending ??= ExceptionDispatchInfo.Capture(e);
            return;
        }
        // FerroUI laid out on its own (a frame): the dispatcher reports it as it does for a job.
        var info = ExceptionDispatchInfo.Capture(e);
        FerroNative.PostToUiThread(() => info.Throw());
    }

    /// <summary>Starts a call that may run overrides; <see cref="Leave"/> ends it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Enter()
    {
        FerroSharedRing.FlushIfPending();
        s_calls++;
    }

    /// <summary>Adds a child or takes it away. It comes into the tree, so styles, templates and handlers run; what they throw is thrown here.</summary>
    internal static void ChangeChildren(ulong parent, ulong child, bool isAdded)
    {
        Enter();
        try
        {
            if (isAdded) FerroNative.Check(FerroNative.Api->AddChild(parent, child));
            // One that FerroUI let go already is no error.
            else _ = FerroNative.Api->RemoveChild(parent, child);
        }
        finally { Leave(); }
    }

    /// <summary>Removes the children from <paramref name="first"/> to <paramref name="last"/>; false where the panel does not have them there.</summary>
    public static bool RemoveChildren(ulong panel, int index, int count, ulong first, ulong last)
    {
        Enter();
        try { return FerroNative.Api->PanelRemoveRange(panel, index, count, first, last) == 0; }
        finally { Leave(); }
    }

    /// <summary>Makes a call that may run code of .NET, and throws what that threw.</summary>
    public static void Call(Func<int> call)
    {
        Enter();
        try { FerroNative.Check(call()); }
        finally { Leave(); }
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    private static void Leave()
    {
        if (--s_calls == 0 && s_pending is not null) ThrowPending();
    }

    /// <summary>Throws what code of .NET threw below the call that ends now.</summary>
    public static void ThrowPending()
    {
        var pending = s_pending;
        s_pending = null;
        pending?.Throw();
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static ulong OnBuildTemplate(void* template, void* data, long scope)
    {
        try
        {
            if (Of(data) is not { } element) return 0;
            if (template == null) element.ElementTemplateRemoved();
            else if (GCHandle.FromIntPtr((IntPtr)template).Target is { } built) return element.ElementBuildTemplate(built, scope);
            return 0;
        }
        catch (Exception e) { Failed(e); return 0; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static ulong OnBuildPanel(void* template)
    {
        try { return GCHandle.FromIntPtr((IntPtr)template).Target is { } built ? PanelBuilder?.Invoke(built) ?? 0 : 0; }
        catch (Exception e) { Failed(e); return 0; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnItemText(void* data, int index, byte* text, int capacity)
    {
        try { return Write(Of(data)?.ElementItemText(index), new Span<byte>(text, capacity)); }
        catch (Exception e) { Failed(e); return 0; }
    }

    /// <summary>Writes a text FerroUI asks for as UTF-8, where there is room for it, and returns how many bytes it has.</summary>
    public static int Write(string? text, Span<byte> reply)
    {
        if (string.IsNullOrEmpty(text)) return 0;
        int length = System.Text.Encoding.UTF8.GetByteCount(text);
        if (length <= reply.Length) System.Text.Encoding.UTF8.GetBytes(text, reply);
        return length;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static int OnSearch(void* data, int what, byte* text, int length, int* numbers, int count, byte* reply, int capacity)
    {
        try { return Of(data)?.ElementSearch((FerroSearch)what, new ReadOnlySpan<byte>(text, Math.Max(length, 0)), new ReadOnlySpan<int>(numbers, count), new Span<byte>(reply, capacity)) ?? 0; }
        catch (Exception e) { Failed(e); return 0; }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static long OnScroll(void* data, int member, double* values, ulong element)
    {
        try { return Of(data)?.ElementScroll((FerroScrollMember)member, new Span<double>(values, 4), element != 0 ? Of(FerroNative.Api->ManagedData(element)) : null) ?? 0; }
        catch (Exception e) { Failed(e); return 0; }
    }

    /// <summary>What runs when the route of an event is finished.</summary>
    public static FerroInputEnd? InputEnded { get; set; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnInput(void* data, FerroInputEvent* input)
    {
        try
        {
            if (input->Phase == 2) InputEnded?.Invoke(ref *input);
            else Of(data)?.ElementInput(ref *input);
        }
        catch (Exception e) { Failed(e); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnSelectionChanged(void* data, int* indexes, int added, int removed)
    {
        try { Of(data)?.ElementSelectionChanged(new ReadOnlySpan<int>(indexes, added + removed), added, removed); }
        catch (Exception e) { Failed(e); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnTreeSelectionChanged(void* data, void* owners, int* places, int added, int removed)
    {
        try
        {
            var all = new ReadOnlySpan<int>(places, (added + removed) * 2);
            int controls = 0;
            for (int i = 0; i < all.Length; i += 2) controls = Math.Max(controls, all[i] + 1);
            Of(data)?.ElementTreeSelectionChanged(new ReadOnlySpan<nint>(owners, controls), all, added, removed);
        }
        catch (Exception e) { Failed(e); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnClassChanged(void* data, byte* name, int length, byte has)
    {
        try { Of(data)?.ElementClassChanged(string.Intern(System.Text.Encoding.UTF8.GetString(name, length)), has != 0); }
        catch (Exception e) { Failed(e); }
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
    private static void OnFindElement(void* data, ulong* path, int length)
    {
        try { Of(data)?.ElementFind(new ReadOnlySpan<ulong>(path, length)); }
        catch (Exception e) { Failed(e); }
    }

    /// <summary>Gives FerroUI what it calls of .NET, once: before the first object, so that each one tells its changes.</summary>
    internal static void Register()
    {
        if (s_registered) return;
        s_registered = true;
        var calls = Callbacks;
        FerroNative.Check(FerroNative.Api->ManagedCallbacks(&calls));
    }

    /// <summary>Makes <paramref name="element"/> the object of <paramref name="handle"/>, called for
    /// <paramref name="hooks"/>. Returns the weak handle to free when the object is gone.</summary>
    public static GCHandle Attach(ulong handle, IFerroElement element, FerroHooks hooks)
    {
        var weak = FerroWeak.For(element);
        Attach(handle, weak, hooks);
        return weak;
    }

    /// <summary>Adds <paramref name="hooks"/> to those of an object that is attached.</summary>
    public static void Attach(ulong handle, GCHandle weak, FerroHooks hooks)
    {
        FerroSharedRing.FlushIfPending();
        FerroNative.Check(FerroNative.Api->ManagedAttach(handle, (void*)GCHandle.ToIntPtr(weak), (uint)hooks));
    }

    /// <summary>The .NET object of an element, where it has one.</summary>
    public static IFerroElement? ElementOf(ulong handle) => handle != 0 ? OfHandle(handle) : null;

    /// <summary><c>base.MeasureOverride</c>: the measure of the FerroUI class.</summary>
    public static (double Width, double Height) BaseMeasure(ulong handle, double width, double height)
    {
        double* size = stackalloc double[2];
        Enter();
        try { FerroNative.Check(FerroNative.Api->BaseMeasure(handle, width, height, size)); }
        finally { Leave(); }
        return (size[0], size[1]);
    }

    /// <summary><c>base.ArrangeOverride</c>: the arrangement of the FerroUI class.</summary>
    public static (double Width, double Height) BaseArrange(ulong handle, double width, double height)
    {
        double* size = stackalloc double[2];
        Enter();
        try { FerroNative.Check(FerroNative.Api->BaseArrange(handle, width, height, size)); }
        finally { Leave(); }
        return (size[0], size[1]);
    }

    public static void SetEffectiveViewportEvents(ulong handle, bool on) => LayoutEvents(handle, 1, on);
    public static void SetLayoutUpdatedEvents(ulong handle, bool on) => LayoutEvents(handle, 2, on);

    /// <summary>The number FerroUI knows a template by: one for each template object, as long as it lives.</summary>
    public sealed class Template
    {
        private readonly GCHandle _weak;
        public long Id { get; }

        public Template(object template)
        {
            if (!s_registered) Register();
            _weak = FerroWeak.For(template);
            Id = FerroNative.Api->TemplateCreate((void*)GCHandle.ToIntPtr(_weak));
        }

        ~Template()
        {
            var (id, weak) = (Id, _weak);
            FerroNative.PostToUiThread(() =>
            {
                FerroNative.Api->TemplateRelease(id);
                // A control may still have the template: it builds nothing any more.
                FerroWeak.Forget(GCHandle.ToIntPtr(weak));
            });
        }
    }

    private static readonly ConditionalWeakTable<object, Template> s_templates = new();

    private static long TemplateId(object? template) => template is null ? 0 : s_templates.GetValue(template, static t => new Template(t)).Id;

    /// <summary>Sets the template of a control; <paramref name="useTheme"/> gives it back the one of its theme.</summary>
    public static void SetControlTemplate(ulong handle, object? template, bool useTheme)
    {
        Enter();
        try { FerroNative.Check(FerroNative.Api->SetTemplate(handle, 0, useTheme ? -1 : TemplateId(template))); }
        finally { Leave(); }
    }

    /// <summary>Sets a template without a control: <paramref name="kind"/> 1 makes the panel of an items control, 2 the title of a day of
    /// a calendar, 3 what shows that an element has the focus, 4 the same for all elements of a layer.</summary>
    public static void SetPartTemplate(ulong handle, int kind, object? template)
    {
        Enter();
        try { FerroNative.Check(FerroNative.Api->SetTemplate(handle, kind, template is null ? -1 : TemplateId(template))); }
        finally { Leave(); }
    }

    public static void RegisterName(long scope, string name, ulong element)
    {
        if (string.IsNullOrEmpty(name) || element == 0) return;
        Span<byte> buffer = stackalloc byte[256];
        var utf8 = System.Text.Encoding.UTF8.TryGetBytes(name, buffer, out int written) ? buffer[..written] : System.Text.Encoding.UTF8.GetBytes(name);
        fixed (byte* text = utf8) FerroNative.Api->ScopeRegister(scope, text, utf8.Length, element);
    }

    /// <summary>The items are those of another list, or with a count of -1 there are none to select from yet.</summary>
    public static void ItemsReset(ulong handle, int count) => ItemsChanged(handle, 5, 0, count, 0);

    public static void ItemsChanged(ulong handle, FerroItemsChange change) => ItemsChanged(handle, change.What, change.Index, change.Count, change.Target);

    /// <summary>The panel of an items control.</summary>
    public static IFerroElement? PanelOf(ulong handle) => handle != 0 ? Of(FerroNative.Api->ItemsPanel(handle)) : null;

    /// <summary>The transform a shape is drawn with: six values.</summary>
    public static bool ShapeTransform(ulong handle, Span<double> values)
    {
        fixed (double* out6 = values) return values.Length >= 6 && FerroNative.Api->ShapeTransform(handle, out6) >= 0;
    }

    /// <summary>Offset, extent and viewport of a scroll viewer or of its presenter, two values each.</summary>
    public static bool ScrollInfo(ulong handle, Span<double> values)
    {
        FerroSharedRing.FlushIfPending();
        fixed (double* six = values) return handle != 0 && values.Length >= 6 && FerroNative.Api->ScrollInfo(handle, six) == 0;
    }

    // ---- the input ----

    /// <summary>A key of a headless window; without <paramref name="key"/>, the one at this place of a keyboard.</summary>
    public static void HeadlessKey(ulong window, bool down, int key, int physicalKey, int modifiers, string? symbol)
        => Headless(() =>
        {
            var utf8 = symbol is null ? null : System.Text.Encoding.UTF8.GetBytes(symbol);
            fixed (byte* text = utf8) return FerroNative.Api->HeadlessKey(window, down ? (byte)1 : (byte)0, key, physicalKey, (uint)modifiers, text, utf8?.Length ?? 0);
        });

    public static void HeadlessText(ulong window, string text)
        => Headless(() =>
        {
            var utf8 = System.Text.Encoding.UTF8.GetBytes(text);
            fixed (byte* bytes = utf8) return FerroNative.Api->HeadlessTextInput(window, bytes, utf8.Length);
        });

    private static void Headless(Func<int> input)
    {
        Enter();
        try { FerroNative.Check(input()); }
        finally { Leave(); }
    }

    public static IFerroElement? ElementOfData(nint data) => Of((void*)data);

    /// <summary>Says which events of the input an element has handlers for, as bits by their numbers.</summary>
    public static void SetInputInterest(ulong handle, uint handlers) => FerroNative.Check(FerroNative.Api->InputInterest(handle, handlers, 0));

    /// <summary>The events with handlers of a class, and those whose end .NET waits for.</summary>
    public static void SetClassInputInterest(uint handlers, uint finish)
    {
        if (!s_registered) Register();
        FerroNative.Check(FerroNative.Api->InputInterest(0, handlers, finish));
    }

    /// <summary>Routes an event .NET raises. False: FerroUI has no such event.</summary>
    public static bool RaiseInput(ulong handle, ref FerroInputEvent input, string? text, ulong root)
    {
        if (!s_registered) Register();
        var utf8 = text is null ? null : System.Text.Encoding.UTF8.GetBytes(text.Length == 0 ? "\0" : text);
        Enter();
        try
        {
            fixed (byte* bytes = utf8)
            fixed (FerroInputEvent* copy = &input)
            {
                (input.Text, input.TextLength) = ((nint)bytes, text?.Length == 0 ? 0 : utf8?.Length ?? 0);
                return FerroNative.Api->InputRaise(handle, copy, root) >= 0;
            }
        }
        finally { Leave(); }
    }

    /// <summary>Has FerroUI call .NET for an event without arguments of its own. False: it has no such event.</summary>
    public static bool Listen(string owner, string name, int number, bool inClass)
    {
        FerroNative.EnsureUiInitialized();
        if (!s_registered) Register();
        var ownerText = System.Text.Encoding.UTF8.GetBytes(owner);
        var nameText = System.Text.Encoding.UTF8.GetBytes(name);
        fixed (byte* o = ownerText)
        fixed (byte* n = nameText)
            return FerroNative.Api->Listen(o, ownerText.Length, n, nameText.Length, number, inClass ? (byte)1 : (byte)0) >= 0;
    }

    public static bool Focus(ulong handle, int method, int modifiers)
    {
        if (!FerroNative.IsAvailable) return false;
        if (!s_registered) Register();
        Enter();
        try { return FerroNative.Api->InputFocus(handle, method, modifiers) != 0; }
        finally { Leave(); }
    }

    /// <summary>0: the element with the focus; 1, 2: the first and the last in <paramref name="handle"/>; 3 and more:
    /// where a direction leads to from it.</summary>
    public static IFerroElement? FindFocus(ulong handle, int what)
    {
        FerroSharedRing.FlushIfPending();
        return FerroNative.IsAvailable ? Of(FerroNative.Api->FocusFind(handle, what)) : null;
    }

    public static (double X, double Y) PointFromRoot(ulong handle, double x, double y)
    {
        FerroSharedRing.FlushIfPending();
        double* point = stackalloc double[2];
        return FerroNative.Api->PointFromRoot(handle, x, y, point) >= 0 ? (point[0], point[1]) : (x, y);
    }

    public static bool GetBool(ulong handle, long property, bool otherwise)
    {
        FerroSharedRing.FlushIfPending();
        return FerroNative.Api->GetBoolOr(handle, property, otherwise ? (byte)1 : (byte)0) != 0;
    }

    /// <summary>Gives back one reference of a handle FerroUI counted for the caller.</summary>
    public static void Release(ulong handle) { if (handle != 0) FerroNative.Api->Release(handle); }

    /// <summary>Counts one more reference of a handle, for an object that releases it.</summary>
    public static ulong Retain(ulong handle)
    {
        if (handle != 0) FerroNative.Api->Retain(handle);
        return handle;
    }

    /// <summary>Has FerroUI tell .NET the changes of a property of the class of an element.</summary>
    public static FerroValue OwnValue(ulong handle, long property)
    {
        FerroValue value;
        return FerroImports.OwnValue(handle, property, &value) >= 0 ? value : default;
    }

    public static void Report(ulong handle, long property, int number, bool anyClass)
    {
        if (!s_registered) Register();
        FerroNative.Api->Report(handle, property, number, anyClass ? (byte)1 : (byte)0);
    }
}
