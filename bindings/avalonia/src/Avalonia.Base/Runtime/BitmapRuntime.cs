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
            var id = _nativeBitmapId;
            _nativeBitmapId = 0;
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

            if (_nativeBitmapId != 0)
            {
                FerroNative.BitmapRelease(_nativeBitmapId);
                _nativeBitmapId = 0;
            }

            bool isOpaque = _alphaFormat == Platform.AlphaFormat.Opaque;
            if (_ownedPixels != null && _ownedPixels.Length > 0)
            {
                _nativeBitmapId = FerroNative.BitmapCreateRgba(
                    _pixelSize.Width, _pixelSize.Height, _stride, _ownedPixels, isOpaque);
                _nativeDirty = false;
            }
            else if (_externalPtr != 0 && _stride > 0)
            {
                int len = _stride * _pixelSize.Height;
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

        public Bitmap(PixelFormat format, AlphaFormat alphaFormat, nint data, PixelSize size, Vector dpi, int stride)
        {
            _format = format;
            _alphaFormat = alphaFormat;
            _externalPtr = data;
            _pixelSize = size;
            _dpi = dpi;
            _stride = stride;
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
            if (buffer == 0 || _pixelSize.Width <= 0 || _pixelSize.Height <= 0) return;
            int rows = Math.Min(sourceRect.Height, _pixelSize.Height - sourceRect.Y);
            int rowBytes = Math.Min(stride, Math.Min(_stride, sourceRect.Width * 4));
            if (rows <= 0 || rowBytes <= 0) return;

            unsafe
            {
                if (_externalPtr != 0)
                {
                    byte* src = (byte*)_externalPtr;
                    byte* dst = (byte*)buffer;
                    for (int y = 0; y < rows; y++)
                    {
                        Buffer.MemoryCopy(src + (sourceRect.Y + y) * _stride + sourceRect.X * 4, dst + y * stride, rowBytes, rowBytes);
                    }
                }
                else if (_ownedPixels != null)
                {
                    fixed (byte* src = _ownedPixels)
                    {
                        byte* dst = (byte*)buffer;
                        for (int y = 0; y < rows; y++)
                        {
                            Buffer.MemoryCopy(src + (sourceRect.Y + y) * _stride + sourceRect.X * 4, dst + y * stride, rowBytes, rowBytes);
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
            var id = _nativeBitmapId;
            _nativeBitmapId = 0;
            if (id != 0 && FerroNative.IsAvailable)
                FerroNative.BitmapRelease(id);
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
            _stride = Math.Max(4, size.Width * 4);
            _ownedPixels = new byte[_stride * Math.Max(1, size.Height)];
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
            public nint Address => address;
            public PixelSize Size => size;
            public int RowBytes => rowBytes;
            public Vector Dpi => dpi;
            public PixelFormat Format => format;
            public AlphaFormat AlphaFormat => alphaFormat;
            public void Dispose()
            {
                if (_pin.IsAllocated) _pin.Free();
                owner._nativeDirty = true;
            }
        }
    }
}
