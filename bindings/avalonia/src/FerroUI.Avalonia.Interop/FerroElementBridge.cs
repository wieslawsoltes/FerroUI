using System.Runtime.ExceptionServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>A rectangle as the layout gives it: x, y, width, height.</summary>
public struct FerroRect
{
    public double X, Y, Width, Height;
}

/// <summary>A size as the layout gives it.</summary>
public readonly record struct FerroSize(double Width, double Height);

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

    public string Text() => Kind == FerroValueKind.Text ? Encoding.UTF8.GetString(_text, (int)_length) : "";
}

public delegate void FerroInputEnd(ref FerroInputEvent input);

/// <summary>
/// The one way between an element of FerroUI and the .NET object that owns it. The layout, the templates and
/// the items are those of FerroUI; a class of .NET overrides members of it, and FerroUI calls them here.
/// </summary>
public static unsafe partial class FerroElementBridge
{
    private static bool s_registered;

    /// <summary>What an override threw below a call into FerroUI: no frame of it can be unwound, so the call returns and throws it again.</summary>
    [ThreadStatic] private static ExceptionDispatchInfo? s_pending;
    [ThreadStatic] private static int s_calls;

    /// <summary>Gives FerroUI what it calls of .NET, once: before the first object, so that each one tells its changes.</summary>
    internal static void Register()
    {
        if (s_registered) return;
        s_registered = true;
        var calls = Callbacks;
        FerroNative.Check(FerroNative.Api->ManagedCallbacks(&calls));
    }

    private static IFerroElement? Of(void* data) => ObjectOf(data) as IFerroElement;
    private static IFerroElement? OfHandle(ulong handle) => Of(FerroNative.Api->ManagedData(handle));

    /// <summary>The .NET object of an element, where it has one.</summary>
    public static IFerroElement? ElementOf(ulong handle) => handle != 0 ? OfHandle(handle) : null;

    /// <summary>The object of what <c>managed_trees.rs</c> gives for one; 1 stands for an element without.</summary>
    public static IFerroElement? ElementOfData(nint data) => data != 1 ? Of((void*)data) : null;

    // ---- the calls, and what .NET throws below them ----

    /// <summary>Starts a call that may run code of .NET; <see cref="Leave"/> ends it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Enter()
    {
        FerroChanges.TakeIfPending();
        s_calls++;
    }

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Leave()
    {
        if (--s_calls == 0 && s_pending is not null) ThrowPending();
    }

    /// <summary>The same as one block: <c>using (FerroElementBridge.Calling()) FerroNative.Check(…)</c>.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static Running Calling()
    {
        Enter();
        return default;
    }

    public readonly ref struct Running
    {
        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public void Dispose() => Leave();
    }

    /// <summary>The same for a call that is a function.</summary>
    public static void Call(Func<int> call)
    {
        using (Calling()) FerroNative.Check(call());
    }

    public static void Failed(Exception e)
    {
        var failure = ExceptionDispatchInfo.Capture(e);
        // A write of .NET that is under way throws it to who wrote the value.
        if (FerroImports.Thrown() || s_calls > 0) s_pending ??= failure;
        // FerroUI laid out on its own (a frame): the dispatcher reports it as it does for a job.
        else FerroNative.PostToUiThread(failure.Throw);
    }

    /// <summary>Throws what code of .NET threw below the call that ends now.</summary>
    public static void ThrowPending()
    {
        var pending = s_pending;
        s_pending = null;
        pending?.Throw();
    }

    // ---- the objects ----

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
        FerroChanges.TakeIfPending();
        FerroNative.Check(FerroNative.Api->ManagedAttach(handle, (void*)GCHandle.ToIntPtr(weak), (uint)hooks));
    }

    /// <summary>Counts one more reference of a handle, for an object that releases it.</summary>
    public static ulong Retain(ulong handle)
    {
        if (handle != 0) FerroNative.Api->Retain(handle);
        return handle;
    }

    public static void SetEffectiveViewportEvents(ulong handle, bool on) => LayoutEvents(handle, 1, on);
    public static void SetLayoutUpdatedEvents(ulong handle, bool on) => LayoutEvents(handle, 2, on);

    /// <summary>The items are those of another list, or with a count of -1 there are none to select from yet.</summary>
    public static void ItemsReset(ulong handle, int count) => ItemsChanged(handle, 5, 0, count, 0);
    public static void ItemsChanged(ulong handle, FerroItemsChange change) => ItemsChanged(handle, change.What, change.Index, change.Count, change.Target);

    /// <summary>Writes a text FerroUI asks for as UTF-8, where there is room for it, and returns how many bytes it has.</summary>
    public static int Write(string? text, Span<byte> reply) => Encoding.UTF8.TryGetBytes(text, reply, out int length) ? length : Encoding.UTF8.GetByteCount(text!);

    // ---- the templates ----

    /// <summary>Builds the panel of an items control from its template.</summary>
    public static Func<object, ulong>? PanelBuilder { get; set; }

    private static ulong BuildPanel(object? template) => template is null ? 0 : PanelBuilder?.Invoke(template) ?? 0;

    /// <summary>The number FerroUI knows a template by: one for each template object, as long as it lives.</summary>
    public sealed class Template
    {
        private readonly GCHandle _weak;
        public long Id { get; }

        public Template(object template)
        {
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
    public static void SetControlTemplate(ulong handle, object? template, bool useTheme) => SetTemplate(handle, 0, useTheme ? -1 : TemplateId(template));

    /// <summary>Sets a template without a control: <paramref name="kind"/> 1 makes the panel of an items control, 2 the title of a day of
    /// a calendar, 3 what shows that an element has the focus, 4 the same for all elements of a layer.</summary>
    public static void SetPartTemplate(ulong handle, int kind, object? template) => SetTemplate(handle, kind, template is null ? -1 : TemplateId(template));

    // ---- the input ----

    /// <summary>What runs when the route of an event is finished.</summary>
    public static FerroInputEnd? InputEnded { get; set; }

    private static void Input(object? target, ref FerroInputEvent input)
    {
        if (input.Phase == 2) InputEnded?.Invoke(ref input);
        else (target as IFerroElement)?.ElementInput(ref input);
    }

    /// <summary>The events with handlers of a class, and those whose end .NET waits for.</summary>
    public static void SetClassInputInterest(uint handlers, uint finish)
    {
        Register();
        SetInputInterest(0, (int)handlers, (int)finish);
    }

    /// <summary>Routes an event .NET raises. False: FerroUI has no such event.</summary>
    public static bool RaiseInput(ulong handle, ref FerroInputEvent input, string? text, ulong root)
    {
        long length = 0;
        fixed (byte* bytes = text is null ? default : FerroBound.Utf8(text, stackalloc byte[256], out length))
        fixed (FerroInputEvent* raised = &input)
        {
            (input.Text, input.TextLength) = ((nint)bytes, length);
            using (Calling()) return FerroNative.Api->InputRaise(handle, raised, root) >= 0;
        }
    }
}
