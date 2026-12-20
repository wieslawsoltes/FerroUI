using System;
using System.Collections.Concurrent;
using System.Runtime.InteropServices;
using System.Linq;
using System.Text;

namespace FerroUI.Avalonia.Interop;

/// <summary>The types FerroUI knows the classes of .NET by: those of its own classes, and one for each class of .NET that derives from
/// them. Selectors, themes and properties go by them.</summary>
public static unsafe partial class FerroClasses
{
    private static readonly ConcurrentDictionary<Type, nint> s_types = new();

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_type")] private static partial nint TypeOf(long id);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_class")] private static partial nint Class(byte* name, int length, nint parent);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_class_style_key")] private static partial void StyleKey(nint type, nint key);
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_make")] private static partial int Make(nint type, int count, FerroMade* made);

    /// <summary>The type of a class. A class of this package is the one of its name.</summary>
    public static nint Of(Type type) => s_types.TryGetValue(type, out var known) ? known : Named(type, s_types.GetOrAdd(type, Find));

    private static readonly ConcurrentDictionary<nint, Type> s_classes = new();
    private static nint Named(Type type, nint known)
    {
        // A class without a counterpart is the one above it, which has the name.
        if (known != 0 && s_classes.GetOrAdd(known, type) is var other && other != type && other.IsSubclassOf(type)) s_classes[known] = type;
        return known;
    }

    /// <summary>The class a type stands for, when .NET has used it.</summary>
    public static Type? ClassOf(nint type) => s_classes.TryGetValue(type, out var known) ? known : null;

    private static readonly ConcurrentDictionary<Type, ulong> s_handles = new();
    /// <summary>A handle of the type of a class, for the calls that take one.</summary>
    public static ulong HandleOf(Type type) => s_handles.GetOrAdd(type, static type => FerroImports.TypeHandle((void*)Of(type)));

    private static nint Find(Type type)
    {
        bool isOwn = IsOwn?.Invoke(type) == true;
        if (isOwn && FerroIds.TypeIdByName.TryGetValue(type.Name, out var id) && id > 0) return TypeOf(id);
        // 0 is the class of all objects.
        if (type.BaseType is not { } parent || parent == typeof(object)) return TypeOf(0);
        nint above = Of(parent);
        // A class of this package that FerroUI has no counterpart of is its base class there.
        if (isOwn) return above;
        var name = Encoding.UTF8.GetBytes(type.FullName ?? type.Name);
        fixed (byte* text = name) return Class(text, name.Length, above);
    }

    /// <summary>An element has all its first values.</summary>
    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_initialized")] public static partial int Initialized(nint target);

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_class_hooks")] private static partial void Hooks(nint type, uint hooks);

    /// <summary>What the objects of a class override, for those that are made from now on: they need no call of their own.</summary>
    public static void SetHooks(Type type, FerroHooks hooks) => Hooks(s_made.GetOrAdd(type, MadeAs).Type, (uint)hooks);

    /// <summary>Whether a class is one of this package.</summary>
    public static Func<Type, bool>? IsOwn { get; set; }

    /// <summary>Has the objects of a class be styled as another one. A class of an application is styled as itself until then, as one of this
    /// package is styled as the class of FerroUI of its name.</summary>
    public static void SetStyleKey(Type type, Type key)
    {
        if (Of(type) is not 0 and var one && Of(key) is not 0 and var other) StyleKey(one, other);
    }

    /// <summary>A class with objects of FerroUI. One of which many are made has some ready: one call makes them, in the order they are asked for.</summary>
    private sealed class Kind(nint type, int number, bool canWait)
    {
        private const int Most = 64;
        private FerroMade[] _ready = [];
        private int _next, _asked;

        public nint Type => type;
        public int Ready => _ready.Length - _next;

        public FerroMade Take(nint data)
        {
            if (_next == _ready.Length) Fill();
            ref readonly var made = ref _ready[_next++];
            var record = (FerroRecord*)made.Record;
            record->Data = data;
            record->Class = number;
            return made;
        }

        private void Fill()
        {
            // As many as there were, after the first few.
            int count = canWait && _asked >= 8 ? Math.Min(_asked, Most) : 1;
            _asked += count;
            if (_ready.Length != count) _ready = new FerroMade[count];
            int made;
            fixed (FerroMade* first = _ready) made = Make(type, count, first);
            if (made == 0) { _ready = []; _next = 0; throw new InvalidOperationException("FerroUI can not make the object of a class."); }
            if (made != count) Array.Resize(ref _ready, made);
            _next = 0;
        }
    }

    private static readonly ConcurrentDictionary<Type, Kind> s_made = new();
    private static int s_number;
    /// <summary>The objects that are made and not asked for yet.</summary>
    public static int Ready => s_made.Values.Sum(static kind => kind.Ready);
    [ThreadStatic] private static int s_count;

    /// <summary>The type the objects of a class are made as: one of .NET for each class, also of this package, so that FerroUI tells .NET what
    /// happens to them.</summary>
    private static Kind MadeAs(Type type)
    {
        // Two threads that meet here leave a number unused.
        int number = System.Threading.Interlocked.Increment(ref s_number);
        nint known = Of(type);
        bool canWait = CanWait?.Invoke(type) == true;
        if (IsOwn?.Invoke(type) != true)
        {
            StyleKey(known, known);
            return new Kind(known, number, canWait);
        }
        var name = Encoding.UTF8.GetBytes(type.FullName ?? type.Name);
        fixed (byte* text = name) return new Kind(Class(text, name.Length, known), number, canWait);
    }

    /// <summary>Whether objects of a class may be made before somebody asks for them: not what is a window, or does something when it is made.</summary>
    public static Func<Type, bool>? CanWait { get; set; }

    /// <summary>The object of FerroUI for one of .NET, whose weak handle is <paramref name="data"/>. UI thread only.</summary>
    public static FerroMade Make(Type type, nint data)
    {
        // Who makes many elements in one job lets none of the dispatcher run that releases those nobody has any more.
        if ((++s_count & 63) == 0 && FerroHandleRegistry.IsPending) FerroHandleRegistry.DrainPendingReleases();
        return s_made.GetOrAdd(type, MadeAs).Take(data);
    }
}
