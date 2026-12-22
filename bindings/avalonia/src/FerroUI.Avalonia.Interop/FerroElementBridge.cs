using System.Runtime.ExceptionServices;

namespace FerroUI.Avalonia.Interop;

public unsafe partial struct FerroValue
{
    public readonly string Text() => Kind == FerroValueKind.Text ? Encoding.UTF8.GetString(Data.Text.Data, (int)Data.Text.Length) : "";
}

/// <summary>
/// The one way between an element of FerroUI and the .NET object that owns it. The layout, the templates and
/// the items are those of FerroUI; a class of .NET overrides members of it, and FerroUI calls them here.
/// </summary>
public static unsafe partial class FerroElementBridge
{
    /// <summary>What code of .NET threw below calls into FerroUI, with how many of those were around it: no frame of FerroUI can be unwound, so the innermost returns and throws it again.</summary>
    [ThreadStatic] private static Stack<(int Calls, ExceptionDispatchInfo What)>? s_pending;
    [ThreadStatic] private static int s_calls;

    private static IFerroElement? Of(void* data) => ObjectOf(data) as IFerroElement;

    /// <summary>The .NET object of an element, where it has one.</summary>
    public static IFerroElement? ElementOf(ulong handle) => handle != 0 ? Of(FerroNative.Api->ManagedData(handle)) : null;

    /// <summary>The object of what <c>managed_trees.rs</c> gives for one; 1 stands for an element without.</summary>
    public static IFerroElement? ElementOfData(nint data) => data != 1 ? Of((void*)data) : null;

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
        if (s_pending is null) s_calls--; else ThrowPending(s_calls--);
    }

    /// <summary>The same for a call that is a function.</summary>
    public static void Call(Func<int> call)
    {
        Enter();
        try { FerroNative.Check(call()); }
        finally { Leave(); }
    }

    public static void Failed(Exception e)
    {
        // A write of .NET that is under way throws it to who wrote the value.
        if (!FerroImports.Thrown() && s_calls == 0) FerroNative.Report(e); // FerroUI laid out on its own (a frame).
        else if (s_pending is null || s_pending.Peek().Calls < s_calls) (s_pending ??= new()).Push((s_calls, ExceptionDispatchInfo.Capture(e)));
    }

    /// <summary>Throws what code of .NET threw below the call that ends now.</summary>
    public static void ThrowPending() => ThrowPending(s_calls);
    private static void ThrowPending(int calls)
    {
        if (s_pending is not { } pending || pending.Peek().Calls < calls) return;
        if (pending.Count == 1) s_pending = null;
        pending.Pop().What.Throw();
    }

    /// <summary>Makes what a weak handle stands for the object of <paramref name="handle"/>, and adds <paramref name="hooks"/> to those it is called for.</summary>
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

    /// <summary>The items are those of another list, or with a count of -1 there are none to select from yet.</summary>
    public static void ItemsReset(ulong handle, int count) => ItemsChanged(handle, 5, 0, count, 0);
    public static void ItemsChanged(ulong handle, FerroItemsChange change) => ItemsChanged(handle, change.What, change.Index, change.Count, change.Target);

    /// <summary>Writes a text FerroUI asks for as UTF-8, where there is room for it, and returns how many bytes it has.</summary>
    public static int Write(string? text, Span<byte> reply) => Encoding.UTF8.TryGetBytes(text, reply, out int length) ? length : Encoding.UTF8.GetByteCount(text!);

    /// <summary>Builds the panel of an items control from its template.</summary>
    public static Func<object, ulong>? PanelBuilder { get; set; }

    private static ulong BuildPanel(object? template) => template is null ? 0 : PanelBuilder?.Invoke(template) ?? 0;

    private static readonly ConditionalWeakTable<object, FerroOwned> s_templates = new();

    /// <summary>What FerroUI knows a template by, one for each template object as long as it lives; 0 for none.</summary>
    public static long TemplateId(object? template) => template is null ? 0 : (long)s_templates.GetValue(template, static template => new(FerroImports.Template((void*)GCHandle.ToIntPtr(FerroWeak.For(template))))).Handle;

    /// <summary>Sets a template without a control: <paramref name="kind"/> 1 makes the panel of an items control, 2 the title of a day of
    /// a calendar, 3 what shows that an element has the focus, 4 the same for all elements of a layer.</summary>
    public static void SetPartTemplate(ulong handle, int kind, object? template) => SetTemplate(handle, kind, template is null ? -1 : TemplateId(template));

    /// <summary>Routes an event .NET raises. False: FerroUI has no such event.</summary>
    public static bool RaiseInput(ulong handle, ref FerroInputEvent input, string? text, ulong root)
    {
        long length = 0;
        fixed (byte* bytes = text is null ? default : FerroBound.Utf8(text, stackalloc byte[256], out length))
        fixed (FerroInputEvent* raised = &input)
        {
            (input.Text, input.TextLength) = ((nint)bytes, length);
            Enter();
            try { return FerroNative.Api->InputRaise(handle, raised, root) >= 0; }
            finally { Leave(); }
        }
    }
}
