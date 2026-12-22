using System.Globalization;

using FerroAbi = FerroUI.Abi.FerroUI_Avalonia_Interop.FerroAbi;

namespace FerroUI.Avalonia.Interop;

/// <summary>What the generated calls of the C ABI share: the table of the functions, the failures, and texts.</summary>
public static unsafe partial class FerroBound
{
    private const int TooSmall = -14;

    [LibraryImport(FerroNative.LibraryName, EntryPoint = "ferro_avalonia_bound")]
    private static partial nint* Bound(ulong fingerprint);

    /// <summary>The functions the generated code calls, in its order. The library has those of its own version only.</summary>
    public static nint* Table(ulong fingerprint)
    {
        FerroNative.EnsureLoaded();
        var table = Bound(fingerprint);
        return table != null ? table : throw new InvalidOperationException("The library of FerroUI is not the one FerroUI.Avalonia was generated for.");
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void Throw(int status) => FerroNative.Check(status);

    /// <summary>A text that cannot be read is an error of its format.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void ThrowFormat(int status)
    {
        try { FerroNative.Check(status); }
        catch (Exception e) when (e is FerroInteropException or InvalidOperationException) { throw new FormatException(e.Message); }
    }

    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void ThrowArgument(int status)
    {
        try { FerroNative.Check(status); }
        catch (Exception e) when (e is FerroInteropException or InvalidOperationException) { throw new ArgumentException(e.Message); }
    }

    /// <summary>What an object refuses to do in the state it is in.</summary>
    [MethodImpl(MethodImplOptions.NoInlining)]
    public static void ThrowOperation(int status)
    {
        try { FerroNative.Check(status); }
        catch (Exception e) when (e is FerroInteropException or InvalidOperationException) { throw new InvalidOperationException(e.Message); }
    }

    [ThreadStatic] private static CultureInfo? s_culture;
    [ThreadStatic] private static ulong s_cultureHandle;

    /// <summary>The culture a text is written in, or 0 for the one of FerroUI. The last one is kept: it is nearly always the same.</summary>
    public static ulong Culture(IFormatProvider? provider)
    {
        if (provider == null) return 0;
        var culture = provider as CultureInfo ?? CultureInfo.CurrentCulture;
        if (ReferenceEquals(culture, s_culture)) return s_cultureHandle;
        ulong handle;
        if (ReferenceEquals(culture, CultureInfo.CurrentCulture))
        {
            FerroCulture.Send();
            FerroAbi.Check(FerroAbi.ferro_culture_info_current_formatting(&handle));
        }
        else fixed (byte* name = Utf8(culture.Name, stackalloc byte[64], out long length)) FerroAbi.Check(FerroAbi.ferro_culture_info_get_culture_info(name, length, &handle));
        if (s_cultureHandle != 0) FerroAbi.Check(FerroAbi.ferro_opaque_release(s_cultureHandle));
        (s_culture, s_cultureHandle) = (culture, handle);
        return handle;
    }

    /// <summary>A text as FerroUI reads it: in the room given, or in one of its own when it is longer.</summary>
    public static ReadOnlySpan<byte> Utf8(ReadOnlySpan<char> text, Span<byte> room, out long length)
    {
        if (text.Length * 3 >= room.Length) room = new byte[Encoding.UTF8.GetMaxByteCount(text.Length) + 1];
        length = Encoding.UTF8.GetBytes(text, room);
        room[(int)length] = 0;
        return room;
    }

    /// <summary>The room for a text FerroUI writes. It grows when the text says it is longer.</summary>
    public ref struct Text(byte* room, long size)
    {
        private void* _own;
        private long _length;
        public byte* Room = room;
        public long Size = size;
        public long* Length => (long*)Unsafe.AsPointer(ref _length);

        /// <summary>Whether to call again: the text did not fit.</summary>
        public bool Grow(int status)
        {
            if (status != TooSmall) return false;
            NativeMemory.Free(_own);
            Size = _length + 1;
            _own = NativeMemory.Alloc((nuint)Size);
            Room = (byte*)_own;
            return true;
        }

        public string Take()
        {
            var text = Encoding.UTF8.GetString(Room, (int)_length);
            NativeMemory.Free(_own);
            return text;
        }
    }

    /// <summary>The room for a list FerroUI writes. It grows when the number of the items says so.</summary>
    public ref struct List<T>(T* room, long size) where T : unmanaged
    {
        private void* _own;
        private long _count;
        public T* Room = room;
        public long Size = size;
        public long* Count => (long*)Unsafe.AsPointer(ref _count);

        /// <summary>Whether to call again: the items did not fit.</summary>
        public bool Grow(int status)
        {
            if (status != TooSmall) return false;
            NativeMemory.Free(_own);
            Size = _count;
            _own = NativeMemory.Alloc((nuint)Size, (nuint)sizeof(T));
            Room = (T*)_own;
            return true;
        }

        public T[] Take()
        {
            var items = new ReadOnlySpan<T>(Room, (int)_count).ToArray();
            NativeMemory.Free(_own);
            return items;
        }

        public TItem[] Take<TItem>(Func<T, TItem> make)
        {
            var items = new TItem[_count];
            for (int i = 0; i < items.Length; i++) items[i] = make(Room[i]);
            NativeMemory.Free(_own);
            return items;
        }
    }

    /// <summary>An address of .NET as FerroUI has one, for a call.</summary>
    public readonly ref struct Address(ulong handle)
    {
        public ulong Handle { get; } = handle;

        public static Address Of(Uri? uri)
        {
            if (uri is null) return default;
            ulong handle;
            fixed (byte* text = Utf8(uri.OriginalString, stackalloc byte[256], out long length)) FerroAbi.Check(FerroAbi.ferro_uri_ref_parse(text, length, &handle));
            return new(handle);
        }

        /// <summary>The address behind a handle, which is released.</summary>
        public static Uri? Take(ulong handle)
        {
            if (handle == 0) return null;
            using var address = new Address(handle);
            byte* room = stackalloc byte[256];
            var text = new Text(room, 256);
            int status;
            do status = FerroAbi.ferro_uri_ref_to_string(handle, text.Room, text.Size, text.Length); while (text.Grow(status));
            FerroAbi.Check(status);
            return new Uri(text.Take(), UriKind.RelativeOrAbsolute);
        }

        public void Dispose() { if (Handle != 0) _ = FerroAbi.ferro_opaque_release(Handle); }
    }

    public static T NotNull<T>(T value, [CallerArgumentExpression(nameof(value))] string? name = null) where T : class => value ?? throw new ArgumentNullException(name);

    /// <summary>The items of a list in a row: where they lie, or copied when the list does not say.</summary>
    public static ReadOnlySpan<T> Items<T>(IEnumerable<T> items) => items switch
    {
        null => throw new ArgumentNullException(nameof(items)),
        T[] array => array,
        System.Collections.Generic.List<T> list => CollectionsMarshal.AsSpan(list),
        _ => System.Linq.Enumerable.ToArray(items),
    };

    /// <summary>An object of FerroUI for as long as a call takes, with what it was made from.</summary>
    public readonly struct Temporary(ulong handle, object? made) : IDisposable
    {
        public ulong Handle { get; } = handle;

        public void Dispose()
        {
            if (Handle != 0) _ = FerroAbi.ferro_opaque_release(Handle);
            GC.KeepAlive(made);
        }
    }

    /// <summary>The one of the given values that a result is, when it is one.</summary>
    public static T? Same<T>(T? made, params ReadOnlySpan<T?> given) where T : class
    {
        if (made is null) return null;
        foreach (var one in given) if (made.Equals(one)) return one;
        return made;
    }
}

/// <summary>A sequence FerroUI keeps until it is given back.</summary>
public unsafe struct FerroSlice : IDisposable
{
    private void* _data;
    public long Count;
    private long _itemSize, _token;
    public readonly T* As<T>() where T : unmanaged => (T*)_data;

    /// <summary>Copies the items, and gives the sequence back.</summary>
    public readonly T[] Take<T>() where T : unmanaged
    {
        var items = new ReadOnlySpan<T>(_data, (int)Count).ToArray();
        Dispose();
        return items;
    }

    public readonly string TakeText() => Encoding.UTF8.GetString(Take<byte>());
    public readonly void Dispose() => FerroAbi.Check(FerroAbi.ferro_slice_release(_token));
}

/// <summary>Owns a handle of FerroUI for an object or a value of .NET. It is an object of its own because a finalizer keeps
/// everything its object refers to for one more collection, and because a struct has none.</summary>
public sealed class FerroOwned(ulong handle)
{
    private const int Opaque = 63;
    private object?[]? _kept;
    public ulong Handle { get; } = handle;

    /// <summary>What was made of a value FerroUI keeps and does not change.</summary>
    public object? Kept(int place) => _kept is { } kept && place < kept.Length ? kept[place] : null;

    public T Keep<T>(int place, T value)
    {
        if (_kept is null || place >= _kept.Length) Array.Resize(ref _kept, place + 1);
        _kept[place] = value;
        return value;
    }

    /// <summary>Releases the handle now. It is not used after this.</summary>
    public void Release()
    {
        GC.SuppressFinalize(this);
        Free();
    }

    ~FerroOwned() => Free();

    // Both take a handle from any thread, and release it on the one it belongs to: an object after the records that still name it.
    private void Free()
    {
        if (Handle >> Opaque != 0) FerroAbi.ferro_opaque_release(Handle);
        else FerroHandleRegistry.ScheduleRelease(Handle);
    }
}
