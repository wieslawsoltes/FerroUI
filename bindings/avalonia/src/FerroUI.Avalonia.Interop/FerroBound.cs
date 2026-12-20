using System;
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;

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
        catch (FerroInteropException e) { throw new FormatException(e.Message); }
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
        if (s_cultureHandle != 0) FerroHandleRegistry.ScheduleRelease(s_cultureHandle);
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
}
