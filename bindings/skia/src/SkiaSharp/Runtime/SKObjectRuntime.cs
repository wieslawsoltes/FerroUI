#nullable enable
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    public abstract partial class SKNativeObject
    {
        private nint _handle;
        private bool _ownsHandle = true;
        private int _disposed;
        private bool _ignorePublicDispose;

        protected internal SKNativeObject() { }

        internal SKNativeObject(nint handle, bool owns)
        {
            _handle = handle;
            _ownsHandle = owns;
            if (!owns || handle == IntPtr.Zero)
                GC.SuppressFinalize(this);
        }

        internal void AdoptOwnedNativeHandle(nint handle)
        {
            _handle = handle;
            _ownsHandle = true;
            if (handle != IntPtr.Zero)
                GC.ReRegisterForFinalize(this);
        }

        internal void ThrowIfDisposed()
        {
            if (IsDisposed)
                throw new ObjectDisposedException(GetType().Name);
        }

        public virtual nint Handle
        {
            get => _handle;
            protected set => _handle = value;
        }

        protected internal virtual bool OwnsHandle
        {
            get => _ownsHandle;
            protected set => _ownsHandle = value;
        }

        protected internal bool IgnorePublicDispose
        {
            get => _ignorePublicDispose;
            set => _ignorePublicDispose = value;
        }

        protected internal bool IsDisposed => Volatile.Read(ref _disposed) != 0;

        public void Dispose()
        {
            if (_ignorePublicDispose) return;
            DisposeInternal();
        }

        protected internal void DisposeInternal()
        {
            if (Interlocked.Exchange(ref _disposed, 1) != 0)
                return;
            Dispose(true);
            GC.SuppressFinalize(this);
        }

        protected virtual void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_ownsHandle) DisposeManaged();
                else DisposeUnownedManaged();
            }
            if (_handle != IntPtr.Zero && _ownsHandle)
            {
                if (FerroSkiaNative.IsLoaded)
                {
                    if (disposing)
                        FerroSkiaRing.FlushCurrentIfNativeRefs();
                    DisposeNative();
                }
                _handle = IntPtr.Zero;
            }
            else if (!_ownsHandle)
            {
                _handle = IntPtr.Zero;
            }
        }

        protected virtual void DisposeManaged() { }
        protected virtual void DisposeUnownedManaged() { }
        protected virtual void DisposeNative() { }

        ~SKNativeObject()
        {
            if (Interlocked.Exchange(ref _disposed, 1) == 0)
            {
                Dispose(false);
            }
        }
    }

    public abstract partial class SKObject
    {
        protected internal SKObject() { }
        internal SKObject(nint handle, bool owns) : base(handle, owns) { }

        public override nint Handle
        {
            get => base.Handle;
            protected set => base.Handle = value;
        }
    }

    public partial class SKAutoCanvasRestore
    {
        private SKCanvas? _canvas;
        private readonly int _saveCount;

        public SKAutoCanvasRestore(SKCanvas canvas) : this(canvas, true) { }

        public SKAutoCanvasRestore(SKCanvas canvas, bool doSave)
        {
            _canvas = canvas;
            if (canvas != null)
            {
                _saveCount = doSave ? canvas.Save() : canvas.SaveCount;
            }
        }

        public void Restore()
        {
            if (_canvas != null)
            {
                _canvas.RestoreToCount(_saveCount);
                _canvas = null;
            }
        }

        public void Dispose() => Restore();
    }

    public unsafe partial class SKData
    {
        private static SKData? s_empty;

        internal SKData(nint handle, bool owns) : base(handle, owns) { }

        public static SKData Empty
        {
            get
            {
                var existing = Volatile.Read(ref s_empty);
                if (existing != null) return existing;
                var created = new SKData((nint)FerroSkiaNative.Api->DataNewEmpty(), true) { IgnorePublicDispose = true };
                var prev = Interlocked.CompareExchange(ref s_empty, created, null);
                if (prev != null)
                {
                    created.DisposeInternal();
                    return prev;
                }
                return created;
            }
        }

        public nint Data => Handle != IntPtr.Zero ? (nint)FerroSkiaNative.Api->DataGetPtr((void*)Handle) : IntPtr.Zero;
        public long Size => Handle != IntPtr.Zero ? (long)FerroSkiaNative.Api->DataGetSize((void*)Handle) : 0;
        public bool IsEmpty => Size == 0;

        public Span<byte> Span
        {
            get
            {
                var ptr = Data;
                long size = Size;
                return ptr != IntPtr.Zero && size > 0 && size <= int.MaxValue
                    ? new Span<byte>((void*)ptr, (int)size)
                    : Span<byte>.Empty;
            }
        }

        public ReadOnlySpan<byte> AsSpan() => Span;

        public byte[] ToArray() => AsSpan().ToArray();

        public void SaveTo(Stream target)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            var span = AsSpan();
            if (!span.IsEmpty) target.Write(span);
        }

        public Stream AsStream() => AsStream(false);

        public Stream AsStream(bool streamDisposesData)
        {
            var bytes = ToArray();
            return streamDisposesData
                ? new DisposingSKDataStream(bytes, this)
                : new MemoryStream(bytes, writable: false);
        }

        private sealed class DisposingSKDataStream : MemoryStream
        {
            private SKData? _owner;

            public DisposingSKDataStream(byte[] buffer, SKData owner) : base(buffer, writable: false)
                => _owner = owner;

            protected override void Dispose(bool disposing)
            {
                base.Dispose(disposing);
                if (disposing)
                {
                    Interlocked.Exchange(ref _owner, null)?.Dispose();
                }
            }
        }

        public static SKData CreateCopy(ReadOnlySpan<byte> bytes)
        {
            if (bytes.IsEmpty) return new SKData((nint)FerroSkiaNative.Api->DataNewEmpty(), true);
            fixed (byte* ptr = bytes)
                return new SKData((nint)FerroSkiaNative.Api->DataNewCopy(ptr, (nuint)bytes.Length), true);
        }

        public static SKData CreateCopy(byte[] bytes)
            => bytes is null ? CreateCopy(ReadOnlySpan<byte>.Empty) : CreateCopy((ReadOnlySpan<byte>)bytes);

        public static SKData CreateCopy(byte[] bytes, ulong length)
        {
            if (bytes is null || length == 0) return CreateCopy(ReadOnlySpan<byte>.Empty);
            int len = (int)Math.Min((ulong)bytes.Length, length);
            return CreateCopy(bytes.AsSpan(0, len));
        }

        public static SKData CreateCopy(nint bytes, int length)
        {
            if (bytes == IntPtr.Zero || length <= 0) return CreateCopy(ReadOnlySpan<byte>.Empty);
            return new((nint)FerroSkiaNative.Api->DataNewCopy((byte*)bytes, (nuint)length), true);
        }

        public static SKData CreateCopy(nint bytes, long length)
        {
            if (bytes == IntPtr.Zero || length <= 0) return CreateCopy(ReadOnlySpan<byte>.Empty);
            return new((nint)FerroSkiaNative.Api->DataNewCopy((byte*)bytes, (nuint)length), true);
        }

        public static SKData CreateCopy(nint bytes, ulong length)
        {
            if (bytes == IntPtr.Zero || length == 0) return CreateCopy(ReadOnlySpan<byte>.Empty);
            return new((nint)FerroSkiaNative.Api->DataNewCopy((byte*)bytes, (nuint)length), true);
        }

        public static SKData? Create(string filename)
        {
            if (string.IsNullOrEmpty(filename) || !File.Exists(filename)) return null;
            return CreateCopy(File.ReadAllBytes(filename));
        }

        public static SKData? Create(Stream stream)
        {
            if (stream is null) return null;
            if (stream is MemoryStream existingMs && existingMs.TryGetBuffer(out var seg))
            {
                long pos64 = existingMs.Position;
                if (pos64 < 0 || pos64 >= seg.Count)
                    return CreateCopy(ReadOnlySpan<byte>.Empty);
                int pos = (int)pos64;
                int rem = seg.Count - pos;
                existingMs.Position = seg.Count;
                return CreateCopy(seg.AsSpan(pos, rem));
            }
            using var ms = new MemoryStream();
            stream.CopyTo(ms);
            if (ms.TryGetBuffer(out var buf))
                return CreateCopy(buf.AsSpan(0, (int)ms.Length));
            return CreateCopy(ms.ToArray());
        }

        public static SKData Create(int size) => size <= 0 ? CreateCopy(ReadOnlySpan<byte>.Empty) : CreateCopy(new byte[size]);
        public static SKData Create(long size) => size <= 0 ? CreateCopy(ReadOnlySpan<byte>.Empty) : CreateCopy(new byte[checked((int)size)]);
        public static SKData Create(nint address, int length) => CreateCopy(address, length);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->DataDestroy((void*)Handle);
        }
    }

    public unsafe partial class SKColorSpace
    {
        internal SKColorSpace(nint handle, bool owns) : base(handle, owns) { }

        public static SKColorSpace CreateSrgb() => new((nint)FerroSkiaNative.Api->ColorSpaceNewSrgb(), true);
        public static SKColorSpace CreateSrgbLinear() => new((nint)FerroSkiaNative.Api->ColorSpaceNewSrgbLinear(), true);

        protected override void DisposeNative()
        {
            if (Handle != IntPtr.Zero)
                FerroSkiaNative.Api->ColorSpaceDestroy((void*)Handle);
        }
    }
}
