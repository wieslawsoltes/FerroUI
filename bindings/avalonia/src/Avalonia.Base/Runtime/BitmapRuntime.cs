#nullable enable
using System;
using System.IO;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Avalonia.Platform;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Media.Imaging
{
    /// <summary>A bitmap of FerroUI: its pixels, its decoder and its encoder are there.</summary>
    public unsafe partial class Bitmap
    {
        /// <summary>Releases the bitmap of FerroUI when nothing holds the one of .NET.</summary>
        private sealed class Handle(ulong value)
        {
            public ulong Value => value;
            ~Handle() => FerroHandleRegistry.ScheduleRelease(value, 0);
        }

        private Handle? _handle;
        private Func<ulong>? _make;
        private protected FerroBitmapInfo _info;

        protected internal Bitmap() { }

        /// <summary>Makes the bitmap: at once on the UI thread, and from another one when it is first asked about.</summary>
        private protected Bitmap(Func<ulong> make)
        {
            if (Dispatcher.UIThread.CheckAccess()) Make(make);
            else _make = make;
        }

        public Bitmap(string fileName) : this(Encoded(File.ReadAllBytes(fileName))) { }
        public Bitmap(Stream stream) : this(Encoded(ReadAll(stream))) { }

        public Bitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride)
            : this(Pixels(format, alphaFormat, data, size, dpi, stride, writeable: false)) { }

        private protected static byte[] ReadAll(Stream stream)
        {
            ArgumentNullException.ThrowIfNull(stream);
            using var bytes = new MemoryStream();
            stream.CopyTo(bytes);
            return bytes.ToArray();
        }

        private protected static Func<ulong> Encoded(byte[] bytes, int width = 0, int height = 0, BitmapInterpolationMode mode = BitmapInterpolationMode.HighQuality, bool writeable = false)
            => () =>
            {
                fixed (byte* first = bytes) return FerroImports.BitmapDecode(first, bytes.Length, width, height, (int)mode, writeable);
            };

        private protected static Func<ulong> Pixels(PixelFormat? format, AlphaFormat? alphaFormat, nint data, PixelSize size, Vector dpi, int stride, bool writeable)
        {
            if (data != 0 && format is { } known && stride < (known.BitsPerPixel * size.Width + 7) / 8) throw new ArgumentOutOfRangeException(nameof(stride));
            ulong Make(byte* pixels) => FerroImports.BitmapCreate(format?._id ?? 0, (int)(alphaFormat ?? Platform.AlphaFormat.Premul), pixels, size.Width, size.Height, dpi.X, dpi.Y, stride, writeable);
            if (data == 0 || Dispatcher.UIThread.CheckAccess()) return () => Make((byte*)data);
            // The caller's memory lives through the constructor only.
            var copy = new ReadOnlySpan<byte>((byte*)data, checked(stride * size.Height)).ToArray();
            return () => { fixed (byte* first = copy) return Make(first); };
        }

        private void Make(Func<ulong> make)
        {
            FerroNative.EnsureUiInitialized();
            Adopt(make());
        }

        private protected void Adopt(ulong handle)
        {
            if (handle == 0) throw new ArgumentException("Unable to load bitmap from provided data");
            _handle = new Handle(handle);
            fixed (FerroBitmapInfo* info = &_info) FerroImports.BitmapInfo(handle, info);
        }

        private void Ensure()
        {
            if (_make is null) return;
            if (!Dispatcher.UIThread.CheckAccess()) { Dispatcher.UIThread.Invoke(Ensure); return; }
            if (_make is not { } make) return;
            _make = null;
            Make(make);
        }

        internal ulong FerroHandle
        {
            get
            {
                Ensure();
                return _handle?.Value ?? 0;
            }
        }

        private protected ref FerroBitmapInfo Info
        {
            get
            {
                Ensure();
                return ref _info;
            }
        }

        public PixelSize PixelSize => new(Info.Width, Info.Height);
        public Vector Dpi => new(Info.DpiX, Info.DpiY);
        public Size Size => PixelSize.ToSizeWithDpi(Dpi);
        public virtual PixelFormat? Format => Info.Format == 0 ? null : PixelFormats.Of(Info.Format);
        public virtual AlphaFormat? AlphaFormat => Info.Format == 0 ? null : (AlphaFormat)Info.Alpha;

        public static Bitmap DecodeToWidth(Stream stream, int width, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality)
            => new(Encoded(ReadAll(stream), width: width, mode: interpolationMode));

        public static Bitmap DecodeToHeight(Stream stream, int height, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality)
            => new(Encoded(ReadAll(stream), height: height, mode: interpolationMode));

        public Bitmap CreateScaledBitmap(PixelSize destinationSize, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality)
            => new(() => FerroImports.BitmapScale(FerroHandle, destinationSize.Width, destinationSize.Height, (int)interpolationMode));

        public virtual void CopyPixels(PixelRect sourceRect, nint buffer, int bufferSize, int stride)
            => FerroImports.BitmapCopy(FerroHandle, sourceRect.X, sourceRect.Y, sourceRect.Width, sourceRect.Height, (byte*)buffer, bufferSize, stride);

        public void CopyPixels(ILockedFramebuffer buffer)
            => CopyPixels(new PixelRect(PixelSize), buffer.Address, buffer.RowBytes * buffer.Size.Height, buffer.RowBytes);

        public void Save(string fileName, int? quality = null)
        {
            using var file = File.Create(fileName);
            Save(file, quality);
        }

        public void Save(Stream stream, int? quality = null) => Encode(stream, -1);

        public void Save(string fileName, BitmapEncoderOptions options)
        {
            using var file = File.Create(fileName);
            Save(file, options);
        }

        public void Save(Stream stream, BitmapEncoderOptions options) => Encode(stream, options is JpegBitmapEncoderOptions jpeg ? jpeg.Quality : -1);

        private void Encode(Stream stream, int quality)
        {
            ArgumentNullException.ThrowIfNull(stream);
            NativeBytes.Of((write, state) => FerroImports.BitmapSave(FerroHandle, quality, write, state)).CopyTo(stream);
        }

        void IImage.Draw(DrawingContext context, Rect sourceRect, Rect destRect)
        {
            // A part of an image is in pixels where its size is in units.
            double scale = Dpi.X > 0 ? Dpi.X / 96 : 1;
            context.DrawNativeImage(FerroHandle, scale == 1 ? sourceRect : sourceRect * scale, destRect);
        }

        public virtual void Dispose()
        {
            _make = null;
            if (_handle is not { } handle) return;
            _handle = null;
            GC.SuppressFinalize(handle);
            FerroHandleRegistry.ScheduleRelease(handle.Value, 0);
        }
    }

    /// <summary>The bytes FerroUI hands over in a call. Nothing may be thrown through it: they are collected first.</summary>
    internal static unsafe class NativeBytes
    {
        internal delegate int Call(delegate* unmanaged[Cdecl]<void*, byte*, long, void> write, void* state);

        internal static MemoryStream Of(Call call)
        {
            var bytes = new MemoryStream();
            var state = GCHandle.Alloc(bytes);
            try
            {
                if (call(&Write, (void*)GCHandle.ToIntPtr(state)) < 0) throw new IOException("FerroUI can not write this.");
            }
            finally { state.Free(); }
            bytes.Position = 0;
            return bytes;
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void Write(void* state, byte* bytes, long length)
            => ((MemoryStream)GCHandle.FromIntPtr((nint)state).Target!).Write(new ReadOnlySpan<byte>(bytes, (int)length));
    }

    public unsafe partial class WriteableBitmap
    {
        private WriteableBitmap(Func<ulong> make) : base(make) { }

        public WriteableBitmap(PixelSize size, Vector dpi, PixelFormat? format = null, AlphaFormat? alphaFormat = null)
            : base(Pixels(format, alphaFormat, 0, size, dpi, 0, writeable: true)) { }

        public WriteableBitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride)
            : base(Pixels(format, alphaFormat, data, size, dpi, stride, writeable: true)) { }

        public static WriteableBitmap Decode(Stream stream) => new(Encoded(ReadAll(stream), writeable: true));
        public static WriteableBitmap DecodeToWidth(Stream stream, int width, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality)
            => new(Encoded(ReadAll(stream), width: width, mode: interpolationMode, writeable: true));
        public static WriteableBitmap DecodeToHeight(Stream stream, int height, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality)
            => new(Encoded(ReadAll(stream), height: height, mode: interpolationMode, writeable: true));

        /// <summary>The memory of the bitmap itself, until the lock is disposed; what shows it is drawn again then.</summary>
        public ILockedFramebuffer Lock()
        {
            if (!Dispatcher.UIThread.CheckAccess()) return Dispatcher.UIThread.Invoke(Lock);
            var buffer = new FerroBuffer { Layout = 1 };
            long token = FerroImports.BufferLock(FerroHandle, 3, &buffer);
            if (token <= 0) throw new InvalidOperationException("The bitmap can not be locked.");
            return new LockedFramebuffer((nint)buffer.Data, PixelSize, buffer.Stride, Dpi, Format ?? PixelFormat.Bgra8888, AlphaFormat ?? Platform.AlphaFormat.Premul, () => Unlock(token));
        }

        private static void Unlock(long token)
        {
            if (Dispatcher.UIThread.CheckAccess()) FerroImports.BufferRelease(token);
            else Dispatcher.UIThread.Invoke(() => Unlock(token));
        }
    }

    /// <summary>A bitmap that is drawn into.</summary>
    public partial class RenderTargetBitmap
    {
        public RenderTargetBitmap(PixelSize pixelSize) : this(pixelSize, new Vector(96, 96)) { }
        public RenderTargetBitmap(PixelSize pixelSize, Vector dpi) : base(() => FerroImports.TargetCreate(pixelSize.Width, pixelSize.Height, dpi.X, dpi.Y)) { }

        public void Render(Visual visual)
        {
            FerroSharedRing.FlushIfPending();
            FerroImports.TargetRender(FerroHandle, visual.FerroHandle);
        }

        public DrawingContext CreateDrawingContext() => CreateDrawingContext(clear: true);
        public DrawingContext CreateDrawingContext(bool clear) => new FerroDrawingContext(FerroImports.TargetDraw(FerroHandle, clear), isOwn: true);

        public override void Dispose()
        {
            if (FerroHandle is not 0 and var handle) FerroImports.TargetRelease(handle);
            base.Dispose();
        }
    }

    public partial class CroppedBitmap
    {
        public CroppedBitmap() { }
        public CroppedBitmap(IImage source, PixelRect sourceRect) => (Source, SourceRect) = (source, sourceRect);

        public event EventHandler? Invalidated;
        public virtual void Dispose() => (Source as IDisposable)?.Dispose();

        public Size Size => Source switch
        {
            null => default,
            var _ when SourceRect.Width > 0 || SourceRect.Height > 0 => Source is Bitmap bitmap ? SourceRect.Size.ToSizeWithDpi(bitmap.Dpi) : SourceRect.Size.ToSize(1),
            var source => source.Size,
        };

        public void Draw(DrawingContext context, Rect sourceRect, Rect destRect) => context.DrawNativeImage(FerroHandle, sourceRect, destRect);

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            Invalidated?.Invoke(this, EventArgs.Empty);
        }
    }
}

namespace Avalonia.Platform
{
    /// <summary>The pixels of a bitmap while it is locked.</summary>
    public partial class LockedFramebuffer
    {
        private Action? _onDispose;

        public LockedFramebuffer(nint address, PixelSize size, int rowBytes, Vector dpi, PixelFormat format, AlphaFormat alphaFormat, Action onDispose)
            => (Address, Size, RowBytes, Dpi, Format, AlphaFormat, _onDispose) = (address, size, rowBytes, dpi, format, alphaFormat, onDispose);

        public nint Address { get; }
        public PixelSize Size { get; }
        public int RowBytes { get; }
        public Vector Dpi { get; }
        public PixelFormat Format { get; }
        public AlphaFormat AlphaFormat { get; }

        public void Dispose() => System.Threading.Interlocked.Exchange(ref _onDispose, null)?.Invoke();
    }
}
