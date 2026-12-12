#nullable enable
using System;
using System.IO;
using System.Runtime.InteropServices;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    public abstract partial class SKNativeObject
    {
        private nint _handle;
        private bool _ownsHandle = true;
        private bool _isDisposed;
        private bool _ignorePublicDispose;

        protected internal SKNativeObject() { }

        internal SKNativeObject(nint handle, bool owns)
        {
            _handle = handle;
            _ownsHandle = owns;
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

        protected internal bool IsDisposed => _isDisposed;

        public void Dispose()
        {
            if (_ignorePublicDispose) return;
            DisposeInternal();
        }

        protected internal void DisposeInternal()
        {
            if (_isDisposed) return;
            _isDisposed = true;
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
                if (disposing)
                    FerroSkiaRing.FlushCurrentIfNativeRefs();
                DisposeNative();
                _handle = IntPtr.Zero;
            }
        }

        protected virtual void DisposeManaged() { }
        protected virtual void DisposeUnownedManaged() { }
        protected virtual void DisposeNative() { }

        ~SKNativeObject()
        {
            if (!_isDisposed)
            {
                _isDisposed = true;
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

        public static SKData Empty => s_empty ??= new SKData((nint)FerroSkiaNative.Api->DataNewEmpty(), true) { IgnorePublicDispose = true };

        public nint Data => Handle != IntPtr.Zero ? (nint)FerroSkiaNative.Api->DataGetPtr((void*)Handle) : IntPtr.Zero;
        public long Size => Handle != IntPtr.Zero ? (long)FerroSkiaNative.Api->DataGetSize((void*)Handle) : 0;
        public bool IsEmpty => Size == 0;

        public Span<byte> Span => Data != IntPtr.Zero && Size > 0 ? new Span<byte>((void*)Data, (int)Size) : Span<byte>.Empty;
        public ReadOnlySpan<byte> AsSpan() => Span;

        public byte[] ToArray() => AsSpan().ToArray();

        public void SaveTo(Stream target)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            var span = AsSpan();
            if (!span.IsEmpty) target.Write(span);
        }

        public Stream AsStream() => AsStream(false);
        public Stream AsStream(bool streamDisposesData) => new MemoryStream(ToArray(), writable: false);

        public static SKData CreateCopy(ReadOnlySpan<byte> bytes)
        {
            if (bytes.IsEmpty) return new SKData((nint)FerroSkiaNative.Api->DataNewEmpty(), true);
            fixed (byte* ptr = bytes)
                return new SKData((nint)FerroSkiaNative.Api->DataNewCopy(ptr, (nuint)bytes.Length), true);
        }

        public static SKData CreateCopy(byte[] bytes) => CreateCopy((ReadOnlySpan<byte>)bytes);
        public static SKData CreateCopy(byte[] bytes, ulong length) => CreateCopy(bytes.AsSpan(0, (int)length));
        public static SKData CreateCopy(nint bytes, int length) => new((nint)FerroSkiaNative.Api->DataNewCopy((byte*)bytes, (nuint)Math.Max(0, length)), true);
        public static SKData CreateCopy(nint bytes, long length) => new((nint)FerroSkiaNative.Api->DataNewCopy((byte*)bytes, (nuint)Math.Max(0, length)), true);
        public static SKData CreateCopy(nint bytes, ulong length) => new((nint)FerroSkiaNative.Api->DataNewCopy((byte*)bytes, (nuint)length), true);

        public static SKData Create(string filename) => CreateCopy(File.ReadAllBytes(filename));
        public static SKData Create(Stream stream)
        {
            using var ms = new MemoryStream();
            stream.CopyTo(ms);
            return CreateCopy(ms.ToArray());
        }
        public static SKData Create(int size) => CreateCopy(new byte[size]);
        public static SKData Create(long size) => CreateCopy(new byte[size]);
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
