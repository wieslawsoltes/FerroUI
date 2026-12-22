#nullable enable
namespace Avalonia.Media.Imaging
{
    /// <summary>A bitmap of FerroUI: its pixels, its decoder and its encoder are there.</summary>
    public unsafe partial class Bitmap
    {
        private Func<ulong>? _make;
        private FerroOwned? _ferro;
        private FerroBitmapInfo _info;

        protected internal Bitmap() { }

        /// <summary>Makes the bitmap: at once on the UI thread, and from another one when it is first asked about.</summary>
        private protected Bitmap(Func<ulong> make)
        {
            _make = make;
            if (Dispatcher.UIThread.CheckAccess()) Made();
        }

        public Bitmap(string fileName) : this(Encoded(File.ReadAllBytes(fileName))) { }
        public Bitmap(Stream stream) : this(Encoded(ReadAll(stream))) { }
        public Bitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride) : this(Pixels(format, alphaFormat, data, size, dpi, stride, writeable: false)) { }

        internal static byte[] ReadAll(Stream stream)
        {
            using var bytes = new MemoryStream();
            FerroBound.NotNull(stream).CopyTo(bytes);
            return bytes.ToArray();
        }

        private protected static Func<ulong> Encoded(byte[] bytes, int width = 0, int height = 0, BitmapInterpolationMode mode = BitmapInterpolationMode.HighQuality, bool writeable = false)
            => () => FerroImports.BitmapDecode(bytes, width, height, (int)mode, writeable);

        private protected static Func<ulong> Pixels(PixelFormat? format, AlphaFormat? alphaFormat, nint data, PixelSize size, Vector dpi, int stride, bool writeable)
        {
            if (data != 0 && format is { } known && stride < (known.BitsPerPixel * size.Width + 7) / 8) throw new ArgumentOutOfRangeException(nameof(stride));
            // The memory of the caller lives through the constructor only.
            var copy = data == 0 || Dispatcher.UIThread.CheckAccess() ? null : new ReadOnlySpan<byte>((byte*)data, checked(stride * size.Height)).ToArray();
            return () =>
            {
                fixed (byte* kept = copy) return FerroImports.BitmapCreate(NumberOf(format), (int)(alphaFormat ?? Platform.AlphaFormat.Premul), copy is null ? (byte*)data : kept, size.Width, size.Height, dpi.X, dpi.Y, stride, writeable);
            };
        }

        /// <summary>The number of a format for FerroUI, 0 for none.</summary>
        private static int NumberOf(PixelFormat? format) => format is { } known ? Unsafe.BitCast<PixelFormat, int>(known) + 1 : 0;

        private ulong Made()
        {
            if (_make is { } make)
            {
                _make = null;
                FerroNative.EnsureUiInitialized();
                _ferro = new(make() is not 0 and var made ? made : throw new ArgumentException("Unable to load bitmap from provided data"));
                fixed (FerroBitmapInfo* info = &_info) FerroImports.BitmapInfo(made, info);
            }
            return _ferro?.Handle ?? 0;
        }

        internal ulong FerroHandle => _make is null ? _ferro?.Handle ?? 0 : Dispatcher.UIThread.Invoke(Made);
        private ref readonly FerroBitmapInfo Info { get { ObjectDisposedException.ThrowIf(FerroHandle == 0, this); return ref _info; } }

        public PixelSize PixelSize => new(Info.Width, Info.Height);
        public Vector Dpi => new(Info.DpiX, Info.DpiY);
        public Size Size => PixelSize.ToSizeWithDpi(Dpi);
        public virtual PixelFormat? Format => Info.Format == 0 ? null : Unsafe.BitCast<int, PixelFormat>(Info.Format - 1);
        public virtual AlphaFormat? AlphaFormat => Info.Format == 0 ? null : (AlphaFormat)Info.Alpha;

        public static Bitmap DecodeToWidth(Stream stream, int width, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality) => new(Encoded(ReadAll(stream), width: width, mode: interpolationMode));
        public static Bitmap DecodeToHeight(Stream stream, int height, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality) => new(Encoded(ReadAll(stream), height: height, mode: interpolationMode));
        public Bitmap CreateScaledBitmap(PixelSize destinationSize, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality)
            => new(() => FerroImports.BitmapScale(FerroHandle, destinationSize.Width, destinationSize.Height, (int)interpolationMode));

        public virtual void CopyPixels(PixelRect sourceRect, nint buffer, int bufferSize, int stride)
        {
            if (Format is null) throw new NotSupportedException("CopyPixels is not supported for this bitmap type");
            if (FerroImports.BitmapCopy(FerroHandle, sourceRect.X, sourceRect.Y, sourceRect.Width, sourceRect.Height, (byte*)buffer, bufferSize, stride) != 0) throw new ArgumentOutOfRangeException(nameof(sourceRect));
        }

        public void CopyPixels(ILockedFramebuffer buffer)
        {
            if (FerroImports.BitmapCopyInto(FerroHandle, (byte*)buffer.Address, buffer.Size.Width, buffer.Size.Height, buffer.RowBytes, NumberOf(buffer.Format), (int)buffer.AlphaFormat) != 0) throw new ArgumentOutOfRangeException(nameof(buffer));
        }

        public void Save(Stream stream, int? quality = null) => Save(stream, PngBitmapEncoderOptions.Default);
        public void Save(Stream stream, BitmapEncoderOptions options) => FerroBound.NotNull(stream).Write(FerroImports.BitmapSave<byte>(FerroHandle, options is JpegBitmapEncoderOptions jpeg ? jpeg.Quality : -1));

        void IImage.Draw(DrawingContext context, Rect sourceRect, Rect destRect) { if (FerroHandle != 0) context.DrawImage(this, sourceRect, destRect); }

        public virtual void Dispose()
        {
            _make = null;
            _ferro?.Release();
            _ferro = null;
        }
    }

    public unsafe partial class WriteableBitmap
    {
        private WriteableBitmap(Func<ulong> make) : base(make) { }
        public WriteableBitmap(PixelSize size, Vector dpi, PixelFormat? format = null, AlphaFormat? alphaFormat = null) : base(Pixels(format, alphaFormat, 0, size, dpi, 0, writeable: true)) { }
        public WriteableBitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride) : base(Pixels(format, alphaFormat, data, size, dpi, stride, writeable: true)) { }

        public static WriteableBitmap Decode(Stream stream) => new(Encoded(ReadAll(stream), writeable: true));
        public static new WriteableBitmap DecodeToWidth(Stream stream, int width, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality) => new(Encoded(ReadAll(stream), width: width, mode: interpolationMode, writeable: true));
        public static new WriteableBitmap DecodeToHeight(Stream stream, int height, BitmapInterpolationMode interpolationMode = BitmapInterpolationMode.HighQuality) => new(Encoded(ReadAll(stream), height: height, mode: interpolationMode, writeable: true));

        /// <summary>The memory of the bitmap itself, until the lock is disposed; what shows it is drawn again then.</summary>
        public ILockedFramebuffer Lock() => Dispatcher.UIThread.Invoke<ILockedFramebuffer>(() =>
        {
            var buffer = new FerroBuffer { Layout = 1 };
            long token = FerroImports.BufferLock(FerroHandle, 3, &buffer);
            if (token <= 0) throw new InvalidOperationException("The bitmap can not be locked.");
            return new LockedFramebuffer((nint)buffer.Data, PixelSize, buffer.Stride, Dpi, Format ?? PixelFormat.Bgra8888, AlphaFormat ?? Platform.AlphaFormat.Premul, () => Dispatcher.UIThread.Invoke(() => FerroImports.BufferRelease(token)));
        });
    }

    public partial class RenderTargetBitmap
    {
        public RenderTargetBitmap(PixelSize pixelSize, Vector dpi) : base(() => FerroImports.TargetCreate(pixelSize.Width, pixelSize.Height, dpi.X, dpi.Y)) { }

        public void Render(Visual visual)
        {
            FerroSharedRing.FlushIfPending();
            FerroImports.TargetRender(FerroHandle, visual.FerroHandle);
        }

        public DrawingContext CreateDrawingContext(bool clear) => new FerroDrawingContext(FerroImports.TargetDraw(FerroHandle, clear), isOwn: true);
    }
}
