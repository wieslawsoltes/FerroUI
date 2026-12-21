#nullable enable
using System;
using System.IO;
using System.Runtime.InteropServices;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Media.Imaging
{
    public partial class Bitmap
    {
        internal byte[]? _ownedPixels;
        internal nint _externalPtr;
        internal int _stride;
        internal PixelSize _pixelSize;
        internal Vector _dpi = new(96, 96);
        internal PixelFormat _format = PixelFormats.Rgba8888;
        internal AlphaFormat _alphaFormat = Platform.AlphaFormat.Unpremul;
        internal ulong _nativeBitmapId;
        internal bool _nativeDirty = true;

        protected internal Bitmap() { }

        ~Bitmap()
        {
            var id = System.Threading.Interlocked.Exchange(ref _nativeBitmapId, 0);
            if (id != 0 && FerroNative.IsAvailable)
            {
                if (FerroNative.IsUiThread)
                    FerroNative.BitmapRelease(id);
                else
                    FerroNative.PostToUiThread(() => FerroNative.BitmapRelease(id));
            }
        }

        internal ulong EnsureNativeBitmapId()
        {
            if (!_nativeDirty && _nativeBitmapId != 0)
                return _nativeBitmapId;
            if (!FerroNative.IsAvailable || _pixelSize.Width <= 0 || _pixelSize.Height <= 0)
                return 0;

            var oldId = System.Threading.Interlocked.Exchange(ref _nativeBitmapId, 0);
            if (oldId != 0)
                FerroNative.BitmapRelease(oldId);

            bool isOpaque = _alphaFormat == Platform.AlphaFormat.Opaque;
            if (_ownedPixels != null && _ownedPixels.Length > 0)
            {
                _nativeBitmapId = FerroNative.BitmapCreateRgba(
                    _pixelSize.Width, _pixelSize.Height, _stride, _ownedPixels, isOpaque);
                _nativeDirty = false;
            }
            else if (_externalPtr != 0 && _stride > 0)
            {
                int len = checked(_stride * _pixelSize.Height);
                unsafe
                {
                    var span = new ReadOnlySpan<byte>((void*)_externalPtr, len);
                    _nativeBitmapId = FerroNative.BitmapCreateRgba(
                        _pixelSize.Width, _pixelSize.Height, _stride, span, isOpaque);
                    _nativeDirty = false;
                }
            }
            return _nativeBitmapId;
        }

        public unsafe Bitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride)
        {
            _format = format;
            _alphaFormat = alphaFormat;
            _pixelSize = size;
            _dpi = dpi;
            int minStride = size.Width > 0 ? checked((format.BitsPerPixel * size.Width + 7) / 8) : 0;
            if (size.Width > 0 && size.Height > 0 && stride < minStride)
                throw new ArgumentOutOfRangeException(nameof(stride));

            int bpp = Math.Max(1, (format.BitsPerPixel + 7) / 8);
            _stride = Math.Max(bpp, minStride);
            int rows = Math.Max(1, size.Height);
            _ownedPixels = new byte[checked(_stride * rows)];
            if (data != 0 && size.Width > 0 && size.Height > 0 && minStride > 0)
            {
                fixed (byte* dstBase = _ownedPixels)
                {
                    byte* srcBase = (byte*)data;
                    for (int y = 0; y < size.Height; y++)
                    {
                        Buffer.MemoryCopy(
                            srcBase + (long)y * stride,
                            dstBase + (long)y * _stride,
                            _stride,
                            minStride);
                    }
                }
            }
            _nativeDirty = true;
        }

        public Bitmap(string fileName)
        {
            _pixelSize = new PixelSize(1, 1);
            _stride = 4;
            _ownedPixels = new byte[4];
        }

        public Bitmap(Stream stream)
        {
            _pixelSize = new PixelSize(1, 1);
            _stride = 4;
            _ownedPixels = new byte[4];
        }

        public virtual PixelFormat? Format => _format;
        public virtual AlphaFormat? AlphaFormat => _alphaFormat;
        public PixelSize PixelSize => _pixelSize;
        public Vector Dpi => _dpi;
        public Size Size => _pixelSize.ToSize(_dpi.X > 0 ? _dpi.X / 96.0 : 1.0);

        public virtual void CopyPixels(PixelRect sourceRect, nint buffer, int bufferSize, int stride)
        {
            if (buffer == 0 || bufferSize <= 0 || stride <= 0 || _stride <= 0 || _pixelSize.Width <= 0 || _pixelSize.Height <= 0) return;
            if (sourceRect.X < 0 || sourceRect.Y < 0 || sourceRect.Width <= 0 || sourceRect.Height <= 0) return;
            if (sourceRect.X >= _pixelSize.Width || sourceRect.Y >= _pixelSize.Height) return;

            int bpp = Math.Max(1, (_format.BitsPerPixel + 7) / 8);
            int maxWidth = Math.Min(sourceRect.Width, _pixelSize.Width - sourceRect.X);
            int rows = Math.Min(sourceRect.Height, _pixelSize.Height - sourceRect.Y);
            long srcXOff = (long)sourceRect.X * bpp;
            long availSrcRow = _stride - srcXOff;
            if (availSrcRow <= 0) return;
            int rowBytes = (int)Math.Min(stride, Math.Min(availSrcRow, (long)maxWidth * bpp));
            if (rows <= 0 || rowBytes <= 0) return;
            if ((long)(rows - 1) * stride + rowBytes > bufferSize)
            {
                rows = Math.Min(rows, bufferSize / stride);
                if (rows <= 0) return;
            }

            unsafe
            {
                if (_externalPtr != 0)
                {
                    byte* src = (byte*)_externalPtr;
                    byte* dst = (byte*)buffer;
                    for (int y = 0; y < rows; y++)
                    {
                        Buffer.MemoryCopy(src + (long)(sourceRect.Y + y) * _stride + srcXOff, dst + (long)y * stride, rowBytes, rowBytes);
                    }
                }
                else if (_ownedPixels != null)
                {
                    long ownedLen = _ownedPixels.Length;
                    fixed (byte* src = _ownedPixels)
                    {
                        byte* dst = (byte*)buffer;
                        for (int y = 0; y < rows; y++)
                        {
                            long sOff = (long)(sourceRect.Y + y) * _stride + srcXOff;
                            if (sOff < 0 || sOff + rowBytes > ownedLen) break;
                            Buffer.MemoryCopy(src + sOff, dst + (long)y * stride, rowBytes, rowBytes);
                        }
                    }
                }
            }
        }

        public void Save(string fileName, int? quality = null)
        {
            if (FerroNative.IsAvailable && FerroBackendHost.SaveLastPng(fileName))
                return;
            using var fs = File.Create(fileName);
            Save(fs, quality);
        }

        public void Save(Stream stream, int? quality = null)
        {
            if (_ownedPixels != null)
                stream.Write(_ownedPixels, 0, _ownedPixels.Length);
        }

        public virtual void Dispose()
        {
            var id = System.Threading.Interlocked.Exchange(ref _nativeBitmapId, 0);
            if (id != 0 && FerroNative.IsAvailable)
            {
                if (FerroNative.IsUiThread)
                    FerroNative.BitmapRelease(id);
                else
                    FerroNative.PostToUiThread(() => FerroNative.BitmapRelease(id));
            }
            GC.SuppressFinalize(this);
        }
    }

    public partial class WriteableBitmap
    {
        public WriteableBitmap(PixelSize size, Vector dpi, PixelFormat? format = null, AlphaFormat? alphaFormat = null)
        {
            _pixelSize = size;
            _dpi = dpi;
            _format = format ?? PixelFormats.Rgba8888;
            _alphaFormat = alphaFormat ?? Platform.AlphaFormat.Unpremul;
            int bpp = Math.Max(1, (_format.BitsPerPixel + 7) / 8);
            _stride = Math.Max(bpp, size.Width * bpp);
            _ownedPixels = new byte[checked(_stride * Math.Max(1, size.Height))];
            _nativeDirty = true;
        }

        public WriteableBitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride)
            : base(format, alphaFormat, data, size, dpi, stride)
        {
            _nativeDirty = true;
        }

        public override PixelFormat? Format => _format;

        public ILockedFramebuffer Lock()
        {
            if (_externalPtr != 0)
                return new FerroLockedFramebuffer(this, _externalPtr, _pixelSize, _stride, _dpi, _format, _alphaFormat, default);
            _ownedPixels ??= new byte[Math.Max(4, _stride * Math.Max(1, _pixelSize.Height))];
            var handle = GCHandle.Alloc(_ownedPixels, GCHandleType.Pinned);
            return new FerroLockedFramebuffer(this, handle.AddrOfPinnedObject(), _pixelSize, _stride, _dpi, _format, _alphaFormat, handle);
        }

        private sealed class FerroLockedFramebuffer(Bitmap owner, nint address, PixelSize size, int rowBytes, Vector dpi, PixelFormat format, AlphaFormat alphaFormat, GCHandle pin) : ILockedFramebuffer
        {
            private GCHandle _pin = pin;
            private int _disposed;
            public nint Address => address;
            public PixelSize Size => size;
            public int RowBytes => rowBytes;
            public Vector Dpi => dpi;
            public PixelFormat Format => format;
            public AlphaFormat AlphaFormat => alphaFormat;
            public void Dispose()
            {
                if (System.Threading.Interlocked.Exchange(ref _disposed, 1) != 0) return;
                if (_pin.IsAllocated) _pin.Free();
                owner._nativeDirty = true;
            }
        }
    }
}
