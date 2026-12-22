using System.Runtime.ExceptionServices;

namespace FerroUI.Avalonia.Interop;

/// <summary>
/// The one way between an element of FerroUI and the .NET object that owns it. The layout, the templates and
/// the items are those of FerroUI; a class of .NET overrides members of it, and FerroUI calls them here.
/// </summary>
public static unsafe partial class FerroElementBridge
{
    /// <summary>What code of .NET threw below calls into FerroUI, with how many of those were around it: no frame of FerroUI can be unwound, so the innermost returns and throws it again.</summary>
    [ThreadStatic] private static Stack<(int Calls, ExceptionDispatchInfo What)>? s_pending;
    /// <summary>The calls that are under way, and <see cref="Thrown"/> while there is something to throw at the end of one.</summary>
    [ThreadStatic] private static int s_calls;
    private const int Thrown = 1 << 30;

    /// <summary>The .NET object of an element, where it has one.</summary>
    public static object? ElementOf(ulong handle) => handle != 0 ? ObjectOf(FerroNative.Api->ManagedData(handle)) : null;
    /// <summary>The object of what <c>managed_trees.rs</c> gives for one; 1 stands for an element without.</summary>
    public static object? ElementOfData(nint data) => data != 1 ? ObjectOf((void*)data) : null;

    /// <summary>Starts a call that may run code of .NET; <see cref="Leave"/> ends it.</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Enter() { FerroChanges.TakeIfPending(); Begin(); }

    /// <summary>The same for a function that takes what .NET wrote itself, before it looks (<c>take_first</c> in <c>changes.rs</c>).</summary>
    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Begin() => s_calls++;

    [MethodImpl(MethodImplOptions.AggressiveInlining)]
    public static void Leave()
    {
        if (--s_calls >= Thrown) ThrowPending((s_calls & ~Thrown) + 1);
    }

    public static void Failed(Exception e)
    {
        // A write of .NET that is under way throws it to who wrote the value.
        int calls = s_calls & ~Thrown;
        if (!FerroImports.Thrown() && calls == 0) { FerroNative.Report(e); return; } // FerroUI laid out on its own (a frame).
        if (s_pending is not null && s_pending.Peek().Calls >= calls) return;
        (s_pending ??= new()).Push((calls, ExceptionDispatchInfo.Capture(e)));
        s_calls |= Thrown;
    }

    /// <summary>Throws what code of .NET threw below the call that ends now.</summary>
    public static void ThrowPending() => ThrowPending(s_calls & ~Thrown);
    private static void ThrowPending(int calls)
    {
        if (s_pending is not { } pending || pending.Peek().Calls < calls) return;
        if (pending.Count == 1) (s_pending, s_calls) = (null, s_calls & ~Thrown);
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

    /// <summary>The items changed, or without arguments they are those of another list; with a count of -1 there are none to select
    /// from yet.</summary>
    public static void ItemsChanged(ulong handle, System.Collections.Specialized.NotifyCollectionChangedEventArgs? e, int count, FerroItemList list = FerroItemList.Another)
        => ItemsChanged(handle, (int?)e?.Action ?? (int)list, e?.NewStartingIndex ?? 0, e?.NewItems?.Count ?? -1, e?.OldStartingIndex ?? 0, e?.OldItems?.Count ?? -1, count);

    /// <summary>Writes a text FerroUI asks for as UTF-8, where there is room for it, and returns how many bytes it has.</summary>
    public static int Write(string? text, Span<byte> reply) => Encoding.UTF8.TryGetBytes(text, reply, out int length) ? length : Encoding.UTF8.GetByteCount(text!);

    /// <summary>Apart, so that no call has to look whether this class has started.</summary>
    private static class Templates { internal static readonly ConditionalWeakTable<object, FerroOwned> Known = new(); }

    /// <summary>What FerroUI knows a template or a key of containers by, one for each object as long as it lives; 0 for none.</summary>
    public static long TemplateId(object? template) => template is null ? 0 : (long)Templates.Known.GetValue(template, static template => new(FerroImports.Template((void*)GCHandle.ToIntPtr(FerroWeak.For(template))))).Handle;

    /// <summary>A template FerroUI made has the handle it came with.</summary>
    public static void KnowTemplate(object template, FerroOwned handle) => Templates.Known.Add(template, handle);

    /// <summary>Routes an event .NET raises.</summary>
    public static void RaiseInput(ulong handle, ref FerroInputEvent input, ulong root)
    {
        fixed (FerroInputEvent* raised = &input)
        {
            Enter();
            int status = FerroNative.Api->InputRaise(handle, raised, root);
            Leave();
            FerroNative.Check(status);
        }
    }
}
