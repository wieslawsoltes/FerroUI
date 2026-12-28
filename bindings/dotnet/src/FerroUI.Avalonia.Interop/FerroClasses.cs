namespace FerroUI.Avalonia.Interop;

/// <summary>The assemblies of this package: what they declare is a member of FerroUI.</summary>
public static class OwnAssemblies
{
    private static readonly ConcurrentDictionary<Type, Type?> s_known = new();
    private static readonly HashSet<string> s_linked = new(StringComparer.Ordinal);

    /// <summary>Takes the names of the classes of an assembly that are the source of Avalonia: they do in .NET what they do, as those of an application.</summary>
    public static void Linked(string[] types)
    {
        s_linked.UnionWith(types);
        s_known.Clear();
    }

    public static bool Contains(Type type) => s_known.GetOrAdd(type, static type => !s_linked.Contains(type.FullName ?? "") && type.Assembly.GetName().Name
        is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" or "Avalonia.Dialogs" or "Avalonia.Markup" or "Avalonia.Markup.Xaml"
        or "Avalonia.Themes.Fluent" or "Avalonia.Themes.Simple" or "Avalonia.Desktop" or "Avalonia.Headless" or "Avalonia.OpenGL" ? type : null) is not null;
}

/// <summary>The types FerroUI knows the classes of .NET by: those of its own classes, and one for each class of .NET that derives from
/// them. Selectors, themes and properties go by them.</summary>
public static unsafe class FerroClasses
{
    // Of these the runtime has the code; for others every start would compile it.
    private static readonly ConcurrentDictionary<Type, object> s_types = new(), s_handles = new();
    private static readonly ConcurrentDictionary<long, Type> s_classes = new();

    /// <summary>The type of a class. A class of this package is the one of its name.</summary>
    public static nint Of(Type type)
    {
        if (s_types.TryGetValue(type, out var found)) return (nint)found;
        nint known = (nint)s_types.GetOrAdd(type, static type => Find(type));
        // A class without a counterpart is the one above it, which has the name.
        if (known != 0 && s_classes.GetOrAdd(known, type) is var other && other != type && other.IsSubclassOf(type)) s_classes[known] = type;
        return known;
    }

    /// <summary>The type of a class FerroUI has just this one for; 0 for an interface, and for a class of this package it has no counterpart of.</summary>
    public static nint Exactly(Type type) => type.IsInterface || OwnAssemblies.Contains(type) && !FerroIds.TryGetType(type.Name, out _) ? 0 : Of(type);

    /// <summary>The class a type stands for, when .NET has used it.</summary>
    public static Type? ClassOf(nint type) => s_classes.TryGetValue(type, out var known) ? known : null;

    /// <summary>A handle of the type of a class, for the calls that take one.</summary>
    public static ulong HandleOf(Type? type) => type is null ? 0 : (ulong)s_handles.GetOrAdd(type, static type => FerroImports.TypeHandle((void*)Of(type)));

    /// <summary>The class such a handle is of.</summary>
    public static Type? TypeOf(ulong handle) => ClassOf((nint)FerroImports.TypeOf(handle));

    private static nint Find(Type type)
    {
        bool isOwn = OwnAssemblies.Contains(type);
        if (isOwn && FerroIds.TryGetType(type.Name, out long id) && id != 0)
        {
            nint found = (nint)FerroImports.Type(id);
            // A library without every type has no object of the class to make: it is one there are none of.
            return found == 0 && type.BaseType is { } above ? Derive(type, Of(above)) : found;
        }
        // 0 is the class of all objects.
        if (type.BaseType is not { } parent || parent == typeof(object)) return (nint)FerroImports.Type(0);
        if (!isOwn) return Derive(type, Of(parent));
        // A theme is one of FerroUI where the library has it, and another class of this package without a counterpart its base class.
        fixed (byte* name = FerroBound.Utf8(type.Name, stackalloc byte[128], out long length)) return (nint)FerroImports.ThemeType(name, (int)length) is not 0 and var theme ? theme : Of(parent);
    }

    private static nint Derive(Type type, nint parent)
    {
        fixed (byte* name = FerroBound.Utf8(type.FullName ?? type.Name, stackalloc byte[256], out long length)) return (nint)FerroImports.Class(name, (int)length, (void*)parent);
    }

    /// <summary>What the objects of the class of one override; null until <see cref="SetHooks"/> tells it for the first one.</summary>
    public static FerroHooks? HooksOf(object one) => KindOf(one).Hooks;

    private static uint s_heard;
    /// <summary>Those that are made from now on include these hooks without a per-element attach call.</summary>
    public static void HearAll(FerroHooks hooks) => Interlocked.Or(ref s_heard, (uint)hooks);
    /// <summary>Those that are made from now on need no call of their own.</summary>
    public static void SetHooks(object one, FerroHooks hooks) { var kind = KindOf(one); var heard = (FerroHooks)Volatile.Read(ref s_heard); FerroImports.ClassHooks((void*)kind.Type, (uint)(kind.Hooks = hooks | (kind.Heard = heard))!); }

    /// <summary>Has the objects of a class be styled as another one. A class of an application is styled as itself until then, as one of this
    /// package is styled as the class of FerroUI of its name.</summary>
    public static void SetStyleKey(Type type, Type key) { if (Of(type) is not 0 and var one && Of(key) is not 0 and var other) FerroImports.ClassStyleKey((void*)one, (void*)other); }

    /// <summary>A class with objects of FerroUI. One of which many are made has some ready: one call makes them, in the order they are asked for,
    /// and all that needs a lock is done for them at once.</summary>
    private sealed class Kind(Type of, nint type, int number)
    {
        private FerroMade[] _ready = new FerroMade[0];
        /// <summary>FerroUI makes one at a time of a class whose objects do something when they are made.</summary>
        private int _next, _asked, _most = 64;

        public Type Of => of; public nint Type => type; public int Ready => _ready.Length - _next;
        public FerroHooks? Hooks; public FerroHooks Heard;

        [MethodImpl(MethodImplOptions.AggressiveInlining)]
        public ref readonly FerroMade Take(object target)
        {
            if (_next == _ready.Length) Fill();
            ref readonly var made = ref _ready[_next++];
            var record = made.Record;
            var weak = GCHandle.FromIntPtr((nint)record->Data);
            weak.Target = target;
            // The look over the elements leaves one alone until then.
            Volatile.Write(ref record->Class, checked((ushort)number));
            return ref made;
        }

        [MethodImpl(MethodImplOptions.NoInlining)]
        private void Fill()
        {
            if (((FerroHooks)Volatile.Read(ref s_heard) & ~Heard) != 0 && Hooks is { } own) FerroImports.ClassHooks((void*)type, (uint)(Hooks = own | (Heard = (FerroHooks)Volatile.Read(ref s_heard))));
            int count = _asked >= 8 ? Math.Min(_asked, _most) : 1; _asked += count;
            if (_ready.Length != count) _ready = new FerroMade[count]; _next = 0; int made;
            fixed (FerroMade* first = _ready)
            {
                made = FerroImports.Make((void*)type, count, first);
                // FerroUI knows of those that had a weak handle.
                int without = FerroElements.Fill(first, made);
                if (without > 0) FerroImports.ElementsMade(first + made - without, without, false);
            }
            if (made != count) Array.Resize(ref _ready, Math.Max(made, 0));
            if (made < 0) FerroNative.Check(made);
            if (made < count) _most = made;
        }
    }

    // Of the same type as the first two, which the runtime makes once. The queue is made for the first class that is used on another thread. `NextDeclared` looks for it without the lock: whoever has an object of a class that another thread declared has heard of that through something that synchronises, and sees the queue too.
    private static readonly ConcurrentDictionary<Type, object> s_made = new();
    private static Queue<Action>? s_declared;

    /// <summary>Tells FerroUI what a class declares when it is first used, which may be on any thread: before the next class has an object.</summary>
    public static void Declare(Action declaration)
    {
        if (FerroNative.IsUiThread) declaration();
        else lock (s_types) (s_declared ??= new()).Enqueue(declaration);
    }

    private static Action? NextDeclared() { if (s_declared is not { } declared) return null; lock (s_types) return declared.TryDequeue(out var next) ? next : null; }
    private static int s_number;

    /// <summary>The objects that are made and not asked for yet.</summary>
    public static int Ready => s_made.Values.Sum(static kind => ((Kind)kind).Ready);

    /// <summary>The kind for the first object of a class. The compiler ahead of time kept the class for the entry that is read here.</summary>
    private static Kind MadeOf(Type type, object first)
    {
        if (FerroNative.IsLinked && first is IFerroHolder { ClassEntry: { } entry } && !FerroClassMap.Has(entry))
            throw new InvalidOperationException($"The program does not have the class '{type.FullName}' of FerroUI: it was not in use when the program was compiled.");
        return MadeAs(type);
    }

    /// <summary>The type the objects of a class are made as: one of .NET for each class, also of this package, so that FerroUI tells .NET what
    /// happens to them.</summary>
    private static Kind MadeAs(Type type)
    {
        while (NextDeclared() is { } declaration) declaration();
        nint known = Of(type);
        if (OwnAssemblies.Contains(type)) known = Derive(type, known);
        else FerroImports.ClassStyleKey((void*)known, (void*)known);
        // Two threads that meet here leave a number unused.
        return new Kind(type, known, Interlocked.Increment(ref s_number));
    }

    /// <summary>The classes objects were made of last, each at a place its number finds: most elements are of a few.</summary>
    private static readonly Kind?[] s_recent = new Kind?[64];

    private static Kind KindOf(object one)
    {
        var type = one.GetType();
        ref var recent = ref s_recent[(int)(type.TypeHandle.Value >> 6) & 63];
        var kind = recent;
        return kind?.Of == type ? kind : recent = (Kind)s_made.GetOrAdd(type, MadeOf, one);
    }

    /// <summary>The object of FerroUI for one of .NET, of the type there is for each class of .NET: its record has the weak handle FerroUI knows that by. The first one
    /// gives FerroUI its thread, on which all are made.</summary>
    public static ref readonly FerroMade Make(object target)
    {
        FerroNative.EnsureUiInitialized();
        return ref KindOf(target).Take(target);
    }
}
