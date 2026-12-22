#nullable enable
using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using FerroUI.SkiaSharp.Interop;
using SkiaSharp.Internals;

namespace SkiaSharp
{
    /// <summary>What runs when the library no longer uses memory that it was lent: a handle to it is the context of the call.</summary>
    internal static unsafe class SKReleases
    {
        internal static readonly delegate* unmanaged[Cdecl]<void*, void*, void> Done = &Run;

        internal static nint Keep(Action release) => GCHandle.ToIntPtr(GCHandle.Alloc(release));

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Run(void* address, void* context)
        {
            var handle = GCHandle.FromIntPtr((nint)context);
            var release = (Action)handle.Target!;
            handle.Free();
            release();
        }
    }

    public abstract partial class SKAbstractManagedStream
    {
        protected SKAbstractManagedStream() : this(true) { }
        protected SKAbstractManagedStream(bool owns) => _stream = new Overrides(this);

        /// <summary>The overrides of a stream as one of .NET, which is what everything here reads.</summary>
        private sealed unsafe class Overrides(SKAbstractManagedStream owner) : Stream
        {
            public override bool CanRead => true;
            public override bool CanSeek => owner.OnHasPosition() && owner.OnHasLength();
            public override bool CanWrite => false;
            public override long Length => owner.OnGetLength();
            public override long Position
            {
                get => owner.OnGetPosition();
                set { if (!owner.OnSeek((nint)value)) throw new IOException("The stream did not move."); }
            }
            public override int Read(Span<byte> buffer)
            {
                fixed (byte* at = buffer) return (int)owner.OnRead((nint)at, buffer.Length);
            }
            public override int Read(byte[] buffer, int offset, int count) => Read(buffer.AsSpan(offset, count));
            public override long Seek(long offset, SeekOrigin origin)
                => Position = origin switch { SeekOrigin.Begin => offset, SeekOrigin.Current => Position + offset, _ => Length + offset };
            public override void Flush() { }
            public override void SetLength(long value) => throw new NotSupportedException();
            public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();
        }
    }

    public abstract partial class SKAbstractManagedWStream
    {
        protected SKAbstractManagedWStream() : this(true) { }
        protected SKAbstractManagedWStream(bool owns) => _wstream = new Overrides(this);

        private sealed unsafe class Overrides(SKAbstractManagedWStream owner) : Stream
        {
            public override bool CanRead => false;
            public override bool CanSeek => false;
            public override bool CanWrite => true;
            public override long Length => Position;
            public override long Position { get => owner.OnBytesWritten(); set => throw new NotSupportedException(); }
            public override void Write(ReadOnlySpan<byte> buffer)
            {
                fixed (byte* at = buffer)
                    if (!owner.OnWrite((nint)at, buffer.Length)) throw new IOException("The stream did not take the bytes.");
            }
            public override void Write(byte[] buffer, int offset, int count) => Write(buffer.AsSpan(offset, count));
            public override void Flush() => owner.OnFlush();
            public override int Read(byte[] buffer, int offset, int count) => throw new NotSupportedException();
            public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
            public override void SetLength(long value) => throw new NotSupportedException();
        }
    }

    public partial class SKAutoCoInitialize
    {
        private const int ChangedMode = unchecked((int)0x80010106);
        private int _result = OperatingSystem.IsWindows() ? CoInitializeEx(0, 0x2 | 0x4) : 0;

        public SKAutoCoInitialize() { }
        public bool Initialized => _result >= 0 || _result == ChangedMode;
        public void Dispose() => Uninitialize();
        public void Uninitialize()
        {
            if (_result < 0) return;
            if (OperatingSystem.IsWindows()) CoUninitialize();
            _result = -1;
        }

        [DllImport("ole32.dll")]
        private static extern int CoInitializeEx(nint reserved, uint options);
        [DllImport("ole32.dll")]
        private static extern void CoUninitialize();
    }

    public static partial class SkiaSharpVersion
    {
        public static unsafe bool CheckNativeLibraryCompatible(bool throwIfIncompatible = false)
            => throwIfIncompatible ? FerroSkiaNative.Api != null : FerroSkiaNative.IsAvailable;
    }

    public static partial class StringUtilities
    {
        private static Encoding Of(SKTextEncoding encoding) => encoding switch
        {
            SKTextEncoding.Utf8 => Encoding.UTF8,
            SKTextEncoding.Utf16 => Encoding.Unicode,
            SKTextEncoding.Utf32 => Encoding.UTF32,
            _ => throw new ArgumentOutOfRangeException(nameof(encoding), $"Encoding {encoding} is not supported."),
        };

        public static byte[] GetEncodedText(string text, SKTextEncoding encoding) => Of(encoding).GetBytes(text);
        public static byte[] GetEncodedText(ReadOnlySpan<char> text, SKTextEncoding encoding)
        {
            var bytes = new byte[Of(encoding).GetByteCount(text)];
            Of(encoding).GetBytes(text, bytes);
            return bytes;
        }
        public static string GetString(ReadOnlySpan<byte> data, SKTextEncoding encoding) => Of(encoding).GetString(data);
        public static unsafe string GetString(nint data, int dataLength, SKTextEncoding encoding) => GetString(new ReadOnlySpan<byte>((void*)data, dataLength), encoding);
        public static string GetString(ReadOnlySpan<byte> data, int index, int count, SKTextEncoding encoding) => GetString(data.Slice(index, count), encoding);
        public static int GetUnicodeCharacterCode(string character, SKTextEncoding encoding)
        {
            if (GetEncodedText(character, encoding).Length != 4 && character.Length != 1 && !(character.Length == 2 && char.IsSurrogatePair(character, 0)))
                throw new ArgumentException("Only a single character can be specified.", nameof(character));
            return char.ConvertToUtf32(character, 0);
        }
    }
}

namespace SkiaSharp.Internals
{
    public static partial class PlatformLock
    {
        public static IPlatformLock Create() => (Factory ?? DefaultFactory)();
        public static IPlatformLock DefaultFactory() => new ReaderWriterLock();

        private sealed class ReaderWriterLock : IPlatformLock
        {
            private readonly ReaderWriterLockSlim _lock = new();
            public void EnterReadLock() => _lock.EnterReadLock();
            public void ExitReadLock() => _lock.ExitReadLock();
            public void EnterWriteLock() => _lock.EnterWriteLock();
            public void ExitWriteLock() => _lock.ExitWriteLock();
            public void EnterUpgradeableReadLock() => _lock.EnterUpgradeableReadLock();
            public void ExitUpgradeableReadLock() => _lock.ExitUpgradeableReadLock();
        }
    }
}
