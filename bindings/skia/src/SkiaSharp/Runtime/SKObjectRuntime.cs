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
        internal nint _handle;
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

#if FERRO_SKIA_V4
        protected internal bool IgnorePublicDispose
        {
            get => _ignorePublicDispose;
            internal set => _ignorePublicDispose = value;
        }
#else
        protected internal bool IgnorePublicDispose
        {
            get => _ignorePublicDispose;
            set => _ignorePublicDispose = value;
        }
#endif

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
            get => _handle;
            protected set => _handle = value;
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

        public nint Data => _handle != IntPtr.Zero ? (nint)FerroSkiaNative.Api->DataGetPtr((void*)_handle) : IntPtr.Zero;
        public long Size => _handle != IntPtr.Zero ? (long)FerroSkiaNative.Api->DataGetSize((void*)_handle) : 0;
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

        /// <summary>
        /// Zero-copy read-only stream directly over native `skia_safe::Data` memory.
        /// Retains a reference to this `SKData` so GC cannot finalize the backing buffer
        /// while the stream is open, and optionally disposes it when `streamDisposesData` is true.
        /// </summary>
        public Stream AsStream(bool streamDisposesData)
        {
            var ptr = Data;
            long size = Size;
            if (ptr == IntPtr.Zero || size <= 0)
            {
                return streamDisposesData
                    ? new DisposingEmptyDataStream(this)
                    : new MemoryStream(Array.Empty<byte>(), writable: false);
            }
            return new NativeSKDataStream((byte*)ptr, size, this, streamDisposesData);
        }

        private sealed class NativeSKDataStream : UnmanagedMemoryStream
        {
            private SKData? _owner;
            private readonly bool _disposeOwner;

            public NativeSKDataStream(byte* ptr, long length, SKData owner, bool disposeOwner)
                : base(ptr, length, length, FileAccess.Read)
            {
                _owner = owner;
                _disposeOwner = disposeOwner;
            }

            protected override void Dispose(bool disposing)
            {
                base.Dispose(disposing);
                var owner = Interlocked.Exchange(ref _owner, null);
                if (disposing && _disposeOwner)
                    owner?.Dispose();
            }
        }

        private sealed class DisposingEmptyDataStream : MemoryStream
        {
            private SKData? _owner;

            public DisposingEmptyDataStream(SKData owner) : base(Array.Empty<byte>(), writable: false)
                => _owner = owner;

            protected override void Dispose(bool disposing)
            {
                base.Dispose(disposing);
                if (disposing)
                    Interlocked.Exchange(ref _owner, null)?.Dispose();
            }
        }

        public SKData Subset(long offset, long length)
        {
            if (_handle == IntPtr.Zero || offset < 0 || length <= 0)
                return CreateCopy(ReadOnlySpan<byte>.Empty);
            if (FerroSkiaNative.HasV3)
            {
                void* sub = FerroSkiaNative.Api->DataSubset((void*)_handle, (nuint)offset, (nuint)length);
                return sub != null ? new SKData((nint)sub, true) : CreateCopy(ReadOnlySpan<byte>.Empty);
            }
            var span = AsSpan();
            if (offset >= span.Length) return CreateCopy(ReadOnlySpan<byte>.Empty);
            int take = (int)Math.Min(length, span.Length - offset);
            return CreateCopy(span.Slice((int)offset, take));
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
        public static SKData Create(nint address, int length, SKDataReleaseDelegate releaseProc) => Create(address, length, releaseProc, null);
        public static SKData Create(nint address, int length, SKDataReleaseDelegate releaseProc, object? context)
        {
            var data = CreateCopy(address, length);
            releaseProc?.Invoke(address, context);
            return data;
        }
        public static SKData? Create(SKStream stream, long length)
        {
            if (stream is null) throw new ArgumentNullException(nameof(stream));
            var data = Create(length);
            if (stream.Read(data.Data, checked((int)length)) == length) return data;
            data.Dispose();
            return null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->DataDestroy((void*)_handle);
        }
    }

    public partial struct SKColorSpaceTransferFn
    {
        public static SKColorSpaceTransferFn Srgb => new(2.4f, 1f / 1.055f, 0.055f / 1.055f, 1f / 12.92f, 0.04045f, 0f, 0f);
        public static SKColorSpaceTransferFn TwoDotTwo => new(2.2f, 1f, 0f, 0f, 0f, 0f, 0f);
        public static SKColorSpaceTransferFn Linear => new(1f, 1f, 0f, 0f, 0f, 0f, 0f);
        public static SKColorSpaceTransferFn Rec2020 => new(2.22222f, 0.909672f, 0.0903276f, 0.222222f, 0.0812429f, 0f, 0f);
        public static SKColorSpaceTransferFn Pq => new(-2f, -1.555223f, 1.860454f, 32f / 2523f, 2413f / 128f, -2392f / 128f, 8192f / 1305f);
        public static SKColorSpaceTransferFn Hlg => new(-3f, 2f, 2f, 1f / 0.17883277f, 0.28466892f, 0.55991073f, 0f);

        public SKColorSpaceTransferFn(float[] values)
        {
            if (values is null || values.Length < 7)
                throw new ArgumentException("Transfer function requires 7 floats.", nameof(values));
            G = values[0]; A = values[1]; B = values[2]; C = values[3]; D = values[4]; E = values[5]; F = values[6];
        }

        public SKColorSpaceTransferFn(float g, float a, float b, float c, float d, float e, float f)
        {
            G = g; A = a; B = b; C = c; D = d; E = e; F = f;
        }

        public float G { get; set; }
        public float A { get; set; }
        public float B { get; set; }
        public float C { get; set; }
        public float D { get; set; }
        public float E { get; set; }
        public float F { get; set; }

        public float[] Values => [G, A, B, C, D, E, F];

        public float Transform(float x)
        {
            float sign = x < 0f ? -1f : 1f;
            float ax = MathF.Abs(x);
            float y = ax < D ? C * ax + F : MathF.Pow(A * ax + B, G) + E;
            return sign * y;
        }

        public SKColorSpaceTransferFn Invert()
        {
            if (MathF.Abs(G - 1f) < 1e-5f && MathF.Abs(A - 1f) < 1e-5f && B == 0f && C == 0f && D == 0f)
                return Linear;
            float invG = G != 0f ? 1f / G : 1f;
            float invA = A != 0f ? 1f / A : 1f;
            return new(invG, invA, -B * invA, C != 0f ? 1f / C : 0f, C * D + F, -E, -F);
        }

        public bool Equals(SKColorSpaceTransferFn obj) =>
            G == obj.G && A == obj.A && B == obj.B && C == obj.C && D == obj.D && E == obj.E && F == obj.F;
        public override bool Equals(object? obj) => obj is SKColorSpaceTransferFn fn && Equals(fn);
        public override int GetHashCode() => HashCode.Combine(G, A, B, C, D, E, F);
        public static bool operator ==(SKColorSpaceTransferFn left, SKColorSpaceTransferFn right) => left.Equals(right);
        public static bool operator !=(SKColorSpaceTransferFn left, SKColorSpaceTransferFn right) => !left.Equals(right);
    }

    public unsafe partial class SKColorSpaceIccProfile
    {
        private byte[]? _bytes;
        private SKData? _data;

        public SKColorSpaceIccProfile() : base(IntPtr.Zero, owns: false) { }
        internal SKColorSpaceIccProfile(byte[] bytes) : base(IntPtr.Zero, owns: false) { _bytes = bytes; }

        public long Size => _bytes?.Length ?? 0;
        public nint Buffer => (_data ??= ToData()).Data;

        public byte[] ToByteArray() => _bytes != null ? (byte[])_bytes.Clone() : Array.Empty<byte>();
        public SKData ToData() => _bytes != null ? SKData.CreateCopy(_bytes) : SKData.Empty;

        public static SKColorSpaceIccProfile? Create(nint data, long length) => Create(new ReadOnlySpan<byte>((void*)data, checked((int)length)));
        public static SKColorSpaceIccProfile? Create(ReadOnlySpan<byte> data)
            => data.IsEmpty ? null : new SKColorSpaceIccProfile(data.ToArray());
        public static SKColorSpaceIccProfile? Create(byte[] data)
            => data is null || data.Length == 0 ? null : new SKColorSpaceIccProfile((byte[])data.Clone());
        public static SKColorSpaceIccProfile? Create(SKData data)
            => data is null || data.IsEmpty ? null : new SKColorSpaceIccProfile(data.ToArray());
    }

    public unsafe partial class SKColorSpace
    {
        internal SKColorSpace(nint handle, bool owns) : base(handle, owns) { }

        public static SKColorSpace CreateSrgb() => new((nint)FerroSkiaNative.Api->ColorSpaceNewSrgb(), true);
        public static SKColorSpace CreateSrgbLinear() => new((nint)FerroSkiaNative.Api->ColorSpaceNewSrgbLinear(), true);

        public static SKColorSpace? CreateCicp(SKColorspacePrimariesCicp colorPrimaries, SKColorspaceTransferFnCicp transferCharacteristics)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ColorSpaceNewCicp((int)colorPrimaries, (int)transferCharacteristics);
            return h != null ? new SKColorSpace((nint)h, true) : null;
        }

        public static SKColorSpace? CreateIcc(nint input, long length)
        {
            if (input == IntPtr.Zero || length <= 0 || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ColorSpaceNewIcc((byte*)input, (nuint)length);
            return h != null ? new SKColorSpace((nint)h, true) : null;
        }

        public static SKColorSpace? CreateIcc(ReadOnlySpan<byte> input)
        {
            if (input.IsEmpty || !FerroSkiaNative.HasV3) return null;
            fixed (byte* p = input)
            {
                void* h = FerroSkiaNative.Api->ColorSpaceNewIcc(p, (nuint)input.Length);
                return h != null ? new SKColorSpace((nint)h, true) : null;
            }
        }

        public static SKColorSpace? CreateIcc(byte[] input) => input is null ? null : CreateIcc((ReadOnlySpan<byte>)input);
        public static SKColorSpace? CreateIcc(byte[] input, long length)
            => input is null || length <= 0 ? null : CreateIcc(input.AsSpan(0, (int)Math.Min(input.Length, length)));
        public static SKColorSpace? CreateIcc(SKData input) => input is null ? null : CreateIcc(input.AsSpan());
        public static SKColorSpace? CreateIcc(SKColorSpaceIccProfile profile)
            => profile is null ? null : CreateIcc(profile.ToByteArray());

        public bool IsSrgb => _handle != IntPtr.Zero && FerroSkiaNative.HasV3 && FerroSkiaNative.Api->ColorSpaceIsSrgb((void*)_handle) != 0;

        public bool IsNumericalTransferFunction => GetNumericalTransferFunction(out _);

        public bool GammaIsLinear
        {
            get
            {
                if (!GetNumericalTransferFunction(out var fn)) return false;
                return MathF.Abs(fn.G - 1f) < 1e-4f && MathF.Abs(fn.A - 1f) < 1e-4f && MathF.Abs(fn.B) < 1e-4f && MathF.Abs(fn.D) < 1e-4f;
            }
        }

        public bool GammaIsCloseToSrgb
        {
            get
            {
                if (IsSrgb) return true;
                if (!GetNumericalTransferFunction(out var fn)) return false;
                var srgb = SKColorSpaceTransferFn.Srgb;
                return MathF.Abs(fn.G - srgb.G) < 0.1f && MathF.Abs(fn.A - srgb.A) < 0.05f;
            }
        }

        public bool GetNumericalTransferFunction(out SKColorSpaceTransferFn fn)
        {
            fn = default;
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return false;
            FerroSkiaTransferFnNative n;
            if (FerroSkiaNative.Api->ColorSpaceTransferFn((void*)_handle, &n) == 0)
                return false;
            fn = new SKColorSpaceTransferFn(n.G, n.A, n.B, n.C, n.D, n.E, n.F);
            return true;
        }

        public SKColorSpaceTransferFn GetNumericalTransferFunction()
            => GetNumericalTransferFunction(out var fn) ? fn : default;

        public SKColorSpace? ToLinearGamma()
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ColorSpaceToLinearGamma((void*)_handle);
            return h != null ? new SKColorSpace((nint)h, true) : null;
        }

        public SKColorSpace? ToSrgbGamma()
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->ColorSpaceToSrgbGamma((void*)_handle);
            return h != null ? new SKColorSpace((nint)h, true) : null;
        }

        public static bool Equal(SKColorSpace? left, SKColorSpace? right)
        {
            if (ReferenceEquals(left, right)) return true;
            if (left is null || right is null) return false;
            if (left._handle == right._handle) return true;
            if (!FerroSkiaNative.HasV3) return false;
            return FerroSkiaNative.Api->ColorSpaceEquals((void*)left._handle, (void*)right._handle) != 0;
        }

        internal SKData? Serialize()
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            void* d = FerroSkiaNative.Api->ColorSpaceSerialize((void*)_handle);
            return d != null ? new SKData((nint)d, true) : null;
        }

        internal static SKColorSpace? Deserialize(ReadOnlySpan<byte> bytes)
        {
            if (bytes.IsEmpty || !FerroSkiaNative.HasV3) return null;
            fixed (byte* p = bytes)
            {
                void* h = FerroSkiaNative.Api->ColorSpaceDeserialize(p, (nuint)bytes.Length);
                return h != null ? new SKColorSpace((nint)h, true) : null;
            }
        }

        internal static SKColorSpace? Deserialize(SKData data) => data is null ? null : Deserialize(data.AsSpan());

        public SKColorSpaceIccProfile? ToProfile()
        {
            using var ser = Serialize();
            return ser != null && !ser.IsEmpty ? new SKColorSpaceIccProfile(ser.ToArray()) : null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero)
                FerroSkiaNative.Api->ColorSpaceDestroy((void*)_handle);
        }
    }
}
