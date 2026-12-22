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
    /// <summary>What an override threw below a call into FerroUI: no frame of it can be unwound, so the call returns and throws it again.</summary>
    [ThreadStatic] private static ExceptionDispatchInfo? s_pending;
    /// <summary>The calls that are under way, and <see cref="Thrown"/> when there is something to throw at the end of the outermost one.</summary>
    [ThreadStatic] private static int s_calls;
    private const int Thrown = 1 << 30;

    /// <summary>The .NET object of an element, where it has one.</summary>
    public static object? ElementOf(ulong handle) => handle != 0 ? ObjectOf(FerroNative.Api->ManagedData(handle)) : null;
    /// <summary>The object of what <c>managed_trees.rs</c> gives for one; 1 stands for an element without.</summary>
    public static object? ElementOfData(nint data) => data != 1 ? ObjectOf((void*)data) : null;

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
        if (--s_calls == Thrown) ThrowPending();
    }

    public static void Failed(Exception e)
    {
        // A write of .NET that is under way throws it to who wrote the value.
        if (FerroImports.Thrown() || (s_calls & ~Thrown) > 0) (s_pending, s_calls) = (s_pending ?? ExceptionDispatchInfo.Capture(e), s_calls | Thrown);
        // FerroUI laid out on its own (a frame).
        else FerroNative.Report(e);
    }

    /// <summary>Throws what code of .NET threw below the call that ends now.</summary>
    public static void ThrowPending()
    {
        var pending = s_pending;
        (s_pending, s_calls) = (null, s_calls & ~Thrown);
        pending?.Throw();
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

    /// <summary>The items changed, or without arguments they are those of another list, of which one may be an element; with a count of -1 there are none to select
    /// from yet.</summary>
    public static void ItemsChanged(ulong handle, System.Collections.Specialized.NotifyCollectionChangedEventArgs? e, int count, bool mayHaveElements = true)
        => ItemsChanged(handle, (int?)e?.Action ?? (mayHaveElements ? 5 : 6), e?.NewStartingIndex ?? 0, e?.NewItems?.Count ?? -1, e?.OldStartingIndex ?? 0, e?.OldItems?.Count ?? -1, count);

    /// <summary>Writes a text FerroUI asks for as UTF-8, where there is room for it, and returns how many bytes it has.</summary>
    public static int Write(string? text, Span<byte> reply) => Encoding.UTF8.TryGetBytes(text, reply, out int length) ? length : Encoding.UTF8.GetByteCount(text!);

    private static readonly ConditionalWeakTable<object, FerroOwned> s_templates = new();

    /// <summary>What FerroUI knows a template by, one for each template object as long as it lives; 0 for none.</summary>
    public static long TemplateId(object? template) => template is null ? 0 : (long)s_templates.GetValue(template, static template => new(FerroImports.Template((void*)GCHandle.ToIntPtr(FerroWeak.For(template))))).Handle;

    /// <summary>Routes an event .NET raises. False: FerroUI has no such event.</summary>
    public static bool RaiseInput(ulong handle, ref FerroInputEvent input, string? text, ulong root)
    {
        long length = 0;
        fixed (byte* bytes = text is null ? default : FerroBound.Utf8(text, stackalloc byte[256], out length))
        fixed (FerroInputEvent* raised = &input)
        {
            (input.Text, input.TextLength) = ((nint)bytes, length);
            Enter();
            int status = FerroNative.Api->InputRaise(handle, raised, root);
            Leave();
            return status >= 0;
        }
    }
}
