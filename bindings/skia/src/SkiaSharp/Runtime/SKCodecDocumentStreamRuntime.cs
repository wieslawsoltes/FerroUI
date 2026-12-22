#nullable enable
using System;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;
using System.Text;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    // ============================================================================================
    // SKStream & SKWStream Full Managed-Backed Hierarchy (Zero-Copy Fast Paths!)
    // ============================================================================================

    public unsafe partial class SKStream
    {
        protected internal Stream? _stream;
        protected internal bool _disposeStream;

        protected internal SKStream() : base(IntPtr.Zero, owns: false) { }

        public bool IsAtEnd => _stream is null || (_stream.CanSeek && _stream.Position >= _stream.Length);
        public bool HasPosition => _stream?.CanSeek ?? false;
        public bool HasLength => _stream?.CanSeek ?? false;
        public int Length => _stream is { CanSeek: true } ? (int)Math.Min(int.MaxValue, _stream.Length) : 0;

        public int Position
        {
            get => _stream is { CanSeek: true } ? (int)Math.Min(int.MaxValue, _stream.Position) : 0;
            set { if (_stream is { CanSeek: true }) _stream.Position = Math.Clamp(value, 0, _stream.Length); }
        }

        public int Read(byte[] buffer, int size)
        {
            if (_stream is null || buffer is null || size <= 0) return 0;
            return _stream.Read(buffer, 0, Math.Min(size, buffer.Length));
        }

        public int Read(nint buffer, int size)
        {
            if (_stream is null || buffer == IntPtr.Zero || size <= 0) return 0;
            return _stream.Read(new Span<byte>((void*)buffer, size));
        }

        public int Peek(nint buffer, int size)
        {
            if (_stream is null || !_stream.CanSeek || buffer == IntPtr.Zero || size <= 0) return 0;
            long pos = _stream.Position;
            int n = _stream.Read(new Span<byte>((void*)buffer, size));
            _stream.Position = pos;
            return n;
        }

        public int Skip(int size)
        {
            if (_stream is null || size <= 0) return 0;
            if (_stream.CanSeek)
            {
                long prev = _stream.Position;
                long next = Math.Min(_stream.Length, prev + size);
                _stream.Position = next;
                return (int)(next - prev);
            }
            var tmp = new byte[Math.Min(4096, size)];
            int total = 0;
            while (total < size)
            {
                int r = _stream.Read(tmp, 0, Math.Min(tmp.Length, size - total));
                if (r <= 0) break;
                total += r;
            }
            return total;
        }

        public bool Rewind() => Seek(0);
        public bool Seek(int position)
        {
            if (_stream is not { CanSeek: true }) return false;
            _stream.Position = Math.Clamp(position, 0, _stream.Length);
            return true;
        }
        public bool Move(long offset)
        {
            if (_stream is not { CanSeek: true }) return false;
            _stream.Position = Math.Clamp(_stream.Position + offset, 0, _stream.Length);
            return true;
        }
        public bool Move(int offset) => Move((long)offset);

        public bool ReadByte(out byte buffer)
        {
            buffer = 0;
            if (_stream is null) return false;
            int v = _stream.ReadByte();
            if (v < 0) return false;
            buffer = (byte)v;
            return true;
        }
        public byte ReadByte() => ReadByte(out var b) ? b : (byte)0;
        public bool ReadSByte(out sbyte buffer) { bool ok = ReadByte(out var b); buffer = (sbyte)b; return ok; }
        public sbyte ReadSByte() => (sbyte)ReadByte();
        public bool ReadBool(out bool buffer) { bool ok = ReadByte(out var b); buffer = b != 0; return ok; }
        public bool ReadBool() => ReadByte() != 0;
        public bool ReadUInt16(out ushort buffer)
        {
            Span<byte> s = stackalloc byte[2];
            if (_stream is null || _stream.Read(s) < 2) { buffer = 0; return false; }
            buffer = MemoryMarshal.Read<ushort>(s);
            return true;
        }
        public ushort ReadUInt16() => ReadUInt16(out var v) ? v : (ushort)0;
        public bool ReadInt16(out short buffer) { bool ok = ReadUInt16(out var v); buffer = (short)v; return ok; }
        public short ReadInt16() => (short)ReadUInt16();
        public bool ReadUInt32(out uint buffer)
        {
            Span<byte> s = stackalloc byte[4];
            if (_stream is null || _stream.Read(s) < 4) { buffer = 0; return false; }
            buffer = MemoryMarshal.Read<uint>(s);
            return true;
        }
        public uint ReadUInt32() => ReadUInt32(out var v) ? v : 0u;
        public bool ReadInt32(out int buffer) { bool ok = ReadUInt32(out var v); buffer = (int)v; return ok; }
        public int ReadInt32() => (int)ReadUInt32();

        public SKData? GetData()
        {
            if (_stream is null) return null;
            return SKData.Create(_stream);
        }

        protected override void DisposeManaged()
        {
            if (_disposeStream)
                _stream?.Dispose();
            _stream = null;
        }

        protected override void DisposeUnownedManaged() => DisposeManaged();
    }

    public partial class SKMemoryStream
    {
        public SKMemoryStream() { _stream = new MemoryStream(); _disposeStream = true; }
        public SKMemoryStream(ulong length) { _stream = new MemoryStream(new byte[(int)Math.Min(int.MaxValue, length)]); _disposeStream = true; }
        public SKMemoryStream(byte[] data) { _stream = new MemoryStream(data ?? Array.Empty<byte>(), writable: false); _disposeStream = true; }
        public SKMemoryStream(SKData data) { _stream = data != null ? data.AsStream(false) : new MemoryStream(); _disposeStream = true; }

        public void SetMemory(byte[] data)
        {
            if (_disposeStream) _stream?.Dispose();
            _stream = new MemoryStream(data ?? Array.Empty<byte>(), writable: false);
            _disposeStream = true;
        }
    }

    public partial class SKFileStream
    {
        public SKFileStream(string path)
        {
            if (!string.IsNullOrEmpty(path) && File.Exists(path))
            {
                _stream = File.OpenRead(path);
                _disposeStream = true;
            }
        }
        public bool IsValid => _stream != null;
        public static bool IsPathSupported(string path) => !string.IsNullOrEmpty(path);
        public static SKStreamAsset? OpenStream(string path)
        {
            var fs = new SKFileStream(path);
            if (fs.IsValid) return fs;
            fs.Dispose();
            return null;
        }
    }

    public partial class SKManagedStream
    {
        public SKManagedStream(Stream managedStream) : this(managedStream, false) { }
        public SKManagedStream(Stream managedStream, bool disposeManagedStream)
        {
            _stream = managedStream;
            _disposeStream = disposeManagedStream;
        }

        public int CopyTo(SKWStream destination)
        {
            if (_stream is null || destination is null) return 0;
            using var d = SKData.Create(_stream);
            if (d is null || d.IsEmpty) return 0;
            var arr = d.ToArray();
            return destination.Write(arr, arr.Length) ? arr.Length : 0;
        }

        public SKStreamAsset ToMemoryStream()
        {
            var d = GetData();
            return d != null ? new SKMemoryStream(d) : new SKMemoryStream();
        }
    }

    public unsafe partial class SKWStream
    {
        protected internal Stream? _wstream;
        protected internal bool _disposeWStream;
        protected internal int _bytesWritten;

        protected internal SKWStream() : base(IntPtr.Zero, owns: false) { }

        public virtual int BytesWritten => _bytesWritten;

        public virtual bool Write(byte[] buffer, int size)
        {
            if (_wstream is null || buffer is null || size < 0) return false;
            int n = Math.Min(size, buffer.Length);
            _wstream.Write(buffer, 0, n);
            _bytesWritten += n;
            return true;
        }

        internal bool WriteSpan(ReadOnlySpan<byte> data)
        {
            if (_wstream is null) return false;
            _wstream.Write(data);
            _bytesWritten += data.Length;
            return true;
        }

        public virtual void Flush() => _wstream?.Flush();
        public bool NewLine() => WriteSpan("\n"u8);
        public bool Write8(byte value) { Span<byte> s = stackalloc byte[1]; s[0] = value; return WriteSpan(s); }
        public bool Write16(ushort value) { Span<byte> s = stackalloc byte[2]; MemoryMarshal.Write(s, value); return WriteSpan(s); }
        public bool Write32(uint value) { Span<byte> s = stackalloc byte[4]; MemoryMarshal.Write(s, value); return WriteSpan(s); }
        public bool WriteBool(bool value) => Write8(value ? (byte)1 : (byte)0);
        public bool WriteScalar(float value) { Span<byte> s = stackalloc byte[4]; MemoryMarshal.Write(s, value); return WriteSpan(s); }
        public bool WriteText(string value) => string.IsNullOrEmpty(value) || WriteSpan(Encoding.UTF8.GetBytes(value));
        public bool WriteDecimalAsTest(int value) => WriteText(value.ToString(CultureInfo.InvariantCulture));
        public bool WriteBigDecimalAsText(long value, int digits) => WriteText(value.ToString($"D{Math.Max(1, digits)}", CultureInfo.InvariantCulture));
        public bool WriteHexAsText(uint value, int digits) => WriteText(value.ToString($"X{Math.Max(1, digits)}", CultureInfo.InvariantCulture));
        public bool WriteScalarAsText(float value) => WriteText(value.ToString(CultureInfo.InvariantCulture));
        public bool WriteStream(SKStream input, int length)
        {
            if (input is null || length <= 0) return false;
            var buf = new byte[length];
            int n = input.Read(buf, length);
            return n > 0 && Write(buf, n);
        }

        protected override void DisposeManaged()
        {
            if (_disposeWStream) _wstream?.Dispose();
            _wstream = null;
        }

        protected override void DisposeUnownedManaged() => DisposeManaged();
    }

    public unsafe partial class SKDynamicMemoryWStream
    {
        private readonly MemoryStream _ms;

        public SKDynamicMemoryWStream()
        {
            _ms = new MemoryStream();
            _wstream = _ms;
            _disposeWStream = true;
        }

        public SKData CopyToData()
        {
            if (_ms.TryGetBuffer(out var seg))
                return SKData.CreateCopy(seg.AsSpan(0, (int)_ms.Length));
            return SKData.CreateCopy(_ms.ToArray());
        }

        public SKData DetachAsData()
        {
            var data = CopyToData();
            _ms.SetLength(0);
            _bytesWritten = 0;
            return data;
        }

        public SKStreamAsset DetachAsStream() => new SKMemoryStream(DetachAsData());

        public void CopyTo(Span<byte> data)
        {
            if (_ms.TryGetBuffer(out var seg))
                seg.AsSpan(0, Math.Min((int)_ms.Length, data.Length)).CopyTo(data);
        }
        public void CopyTo(nint data)
        {
            if (data != IntPtr.Zero && _ms.Length > 0)
                CopyTo(new Span<byte>((void*)data, (int)_ms.Length));
        }
        public bool CopyTo(Stream dst)
        {
            if (dst is null) return false;
            if (_ms.TryGetBuffer(out var seg))
                dst.Write(seg.AsSpan(0, (int)_ms.Length));
            return true;
        }
        public bool CopyTo(SKWStream dst)
        {
            if (dst is null) return false;
            if (_ms.TryGetBuffer(out var seg))
                return dst.WriteSpan(seg.AsSpan(0, (int)_ms.Length));
            return false;
        }
    }

    public partial class SKFileWStream
    {
        public SKFileWStream(string path)
        {
            if (!string.IsNullOrEmpty(path))
            {
                _wstream = File.Create(path);
                _disposeWStream = true;
            }
        }
        public bool IsValid => _wstream != null;
        public static bool IsPathSupported(string path) => !string.IsNullOrEmpty(path);
        public static SKWStream? OpenStream(string path)
        {
            var fs = new SKFileWStream(path);
            if (fs.IsValid) return fs;
            fs.Dispose();
            return null;
        }
    }

    public partial class SKManagedWStream
    {
        public SKManagedWStream(Stream managedStream) : this(managedStream, false) { }
        public SKManagedWStream(Stream managedStream, bool disposeManagedStream)
        {
            _wstream = managedStream;
            _disposeWStream = disposeManagedStream;
        }
    }

    // ============================================================================================
    // SKCodec (Full C ABI v3 Decoder)
    // ============================================================================================

    public unsafe partial class SKCodec
    {
        internal SKCodec(nint handle, bool owns) : base(handle, owns) { }

        public static SKCodec? Create(SKData data)
        {
            if (data is null || data.IsEmpty || !FerroSkiaNative.HasV3) return null;
            var span = data.AsSpan();
            fixed (byte* p = span)
            {
                void* h = FerroSkiaNative.Api->CodecFromData(p, (nuint)span.Length);
                return h != null ? new SKCodec((nint)h, true) : null;
            }
        }

        public static SKCodec? Create(string filename) => Create(filename, out _);
        public static SKCodec? Create(string filename, out SKCodecResult result)
        {
            result = SKCodecResult.InvalidInput;
            using var d = SKData.Create(filename);
            var c = d != null ? Create(d) : null;
            if (c != null) result = SKCodecResult.Success;
            return c;
        }

        public static SKCodec? Create(Stream stream) => Create(stream, out _);
        public static SKCodec? Create(Stream stream, out SKCodecResult result)
        {
            result = SKCodecResult.InvalidInput;
            using var d = SKData.Create(stream);
            var c = d != null ? Create(d) : null;
            if (c != null) result = SKCodecResult.Success;
            return c;
        }

        public static SKCodec? Create(SKStream stream) => Create(stream, out _);
        public static SKCodec? Create(SKStream stream, out SKCodecResult result)
        {
            result = SKCodecResult.InvalidInput;
            if (stream is null) return null;
            using var d = stream.GetData();
            var c = d != null ? Create(d) : null;
            if (c != null) result = SKCodecResult.Success;
            return c;
        }

        public SKImageInfo Info
        {
            get
            {
                if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return SKImageInfo.Empty;
                FerroSkiaImageInfoNative info;
                return FerroSkiaNative.Api->CodecGetInfo((void*)_handle, &info) != 0
                    ? SKImageInfo.FromNative(in info)
                    : SKImageInfo.Empty;
            }
        }

        public SKEncodedOrigin EncodedOrigin => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? (SKEncodedOrigin)FerroSkiaNative.Api->CodecGetOrigin((void*)_handle)
            : SKEncodedOrigin.TopLeft;

        public SKEncodedImageFormat EncodedFormat => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? (SKEncodedImageFormat)FerroSkiaNative.Api->CodecGetEncodedFormat((void*)_handle)
            : SKEncodedImageFormat.Png;

        public int FrameCount => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? FerroSkiaNative.Api->CodecGetFrameCount((void*)_handle)
            : 0;

        public int RepetitionCount => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? FerroSkiaNative.Api->CodecGetRepetitionCount((void*)_handle)
            : 0;

        public SKSizeI GetScaledDimensions(float desiredScale)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return SKSizeI.Empty;
            int w = 0, h = 0;
            FerroSkiaNative.Api->CodecGetScaledDimensions((void*)_handle, desiredScale, &w, &h);
            return new SKSizeI(w, h);
        }

        public byte[] Pixels => GetPixels(out var px) == SKCodecResult.Success ? px : Array.Empty<byte>();

        public SKCodecResult GetPixels(out byte[] pixels) => GetPixels(Info, out pixels);
        public SKCodecResult GetPixels(SKImageInfo info, out byte[] pixels)
        {
            long sz = info.BytesSize64;
            if (sz <= 0 || sz > int.MaxValue) { pixels = Array.Empty<byte>(); return SKCodecResult.InvalidParameters; }
            pixels = new byte[(int)sz];
            return GetPixels(info, pixels);
        }
        public SKCodecResult GetPixels(SKImageInfo info, byte[] pixels)
        {
            if (pixels is null) return SKCodecResult.InvalidParameters;
            fixed (byte* p = pixels)
                return GetPixels(info, (nint)p, info.RowBytes, default);
        }
        public SKCodecResult GetPixels(SKImageInfo info, nint pixels)
            => GetPixels(info, pixels, info.RowBytes, default);
        public SKCodecResult GetPixels(SKImageInfo info, nint pixels, SKCodecOptions options)
            => GetPixels(info, pixels, info.RowBytes, options);
        public SKCodecResult GetPixels(SKImageInfo info, nint pixels, int rowBytes, SKCodecOptions options)
        {
            if (_handle == IntPtr.Zero || pixels == IntPtr.Zero || rowBytes < 0 || !FerroSkiaNative.HasV3)
                return SKCodecResult.InvalidParameters;
            var ni = info.ToNative();
            return (SKCodecResult)FerroSkiaNative.Api->CodecGetPixels((void*)_handle, &ni, (byte*)pixels, (nuint)rowBytes, options.FrameIndex);
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->CodecDestroy((void*)_handle);
        }
    }

    // ============================================================================================
    // SkiaSharp v4 SKWebpEncoder & SKWebpEncoderFrame
    // ============================================================================================

    public partial struct SKWebpEncoderFrame
    {
        public SKPixmap? Pixmap { get; set; }
        public TimeSpan Duration { get; set; }

        public SKWebpEncoderFrame(SKPixmap pixmap, TimeSpan duration) { Pixmap = pixmap; Duration = duration; }
        public SKWebpEncoderFrame(SKBitmap bitmap, TimeSpan duration) { Pixmap = bitmap?.PeekPixels(); Duration = duration; }
        public SKWebpEncoderFrame(SKImage image, TimeSpan duration) { Pixmap = image?.PeekPixels(); Duration = duration; }
    }

    public static partial class SKWebpEncoder
    {
        public static SKData? Encode(SKPixmap src, SKWebpEncoderOptions options)
            => src?.Encode(SKEncodedImageFormat.Webp, (int)Math.Clamp(options.Quality, 0f, 100f));

        public static bool Encode(Stream dst, SKPixmap src, SKWebpEncoderOptions options)
        {
            if (dst is null || src is null) return false;
            using var d = Encode(src, options);
            if (d is null || d.IsEmpty) return false;
            d.SaveTo(dst);
            return true;
        }

        public static bool Encode(SKWStream dst, SKPixmap src, SKWebpEncoderOptions options)
        {
            if (dst is null || src is null) return false;
            using var d = Encode(src, options);
            if (d is null || d.IsEmpty) return false;
            return dst.WriteSpan(d.AsSpan());
        }

        public static SKData? EncodeAnimated(ReadOnlySpan<SKWebpEncoderFrame> frames, SKWebpEncoderOptions options)
            => frames.IsEmpty || frames[0].Pixmap is null ? null : Encode(frames[0].Pixmap!, options);

        public static bool EncodeAnimated(Stream dst, ReadOnlySpan<SKWebpEncoderFrame> frames, SKWebpEncoderOptions options)
        {
            if (dst is null) return false;
            using var d = EncodeAnimated(frames, options);
            if (d is null || d.IsEmpty) return false;
            d.SaveTo(dst);
            return true;
        }

        public static bool EncodeAnimated(SKWStream dst, ReadOnlySpan<SKWebpEncoderFrame> frames, SKWebpEncoderOptions options)
        {
            if (dst is null) return false;
            using var d = EncodeAnimated(frames, options);
            if (d is null || d.IsEmpty) return false;
            return dst.WriteSpan(d.AsSpan());
        }
    }

    // ============================================================================================
    // SKDocument (PDF + XPS options) & SKSvgCanvas
    // ============================================================================================

    public partial struct SKDocumentXpsOptions : IEquatable<SKDocumentXpsOptions>
    {
        public float Dpi { get; set; }
        public bool AllowNoPngs { get; set; }

        public bool Equals(SKDocumentXpsOptions obj) => Dpi == obj.Dpi && AllowNoPngs == obj.AllowNoPngs;
        public override bool Equals(object? obj) => obj is SKDocumentXpsOptions o && Equals(o);
        public override int GetHashCode() => HashCode.Combine(Dpi, AllowNoPngs);
        public static bool operator ==(SKDocumentXpsOptions left, SKDocumentXpsOptions right) => left.Equals(right);
        public static bool operator !=(SKDocumentXpsOptions left, SKDocumentXpsOptions right) => !left.Equals(right);
    }

    public partial struct SKDocumentPdfMetadata
    {
        public SKDocumentPdfMetadata(float rasterDpi) { RasterDpi = rasterDpi; EncodingQuality = 101; }
        public SKDocumentPdfMetadata(int encodingQuality) { RasterDpi = 72f; EncodingQuality = encodingQuality; }
        public SKDocumentPdfMetadata(float rasterDpi, int encodingQuality) { RasterDpi = rasterDpi; EncodingQuality = encodingQuality; }

        public string? Title { get; set; }
        public string? Author { get; set; }
        public string? Subject { get; set; }
        public string? Keywords { get; set; }
        public string? Creator { get; set; }
        public string? Producer { get; set; }
        public DateTime? Creation { get; set; }
        public DateTime? Modified { get; set; }
        public float RasterDpi { get; set; }
        public bool PdfA { get; set; }
        public int EncodingQuality { get; set; }

        public bool Equals(SKDocumentPdfMetadata obj) =>
            Title == obj.Title && Author == obj.Author && Subject == obj.Subject && Keywords == obj.Keywords
            && Creator == obj.Creator && Producer == obj.Producer && Creation == obj.Creation && Modified == obj.Modified
            && RasterDpi == obj.RasterDpi && PdfA == obj.PdfA && EncodingQuality == obj.EncodingQuality;
        public override bool Equals(object? obj) => obj is SKDocumentPdfMetadata m && Equals(m);
        public override int GetHashCode() => HashCode.Combine(Title, Author, RasterDpi, PdfA, EncodingQuality);
        public static bool operator ==(SKDocumentPdfMetadata left, SKDocumentPdfMetadata right) => left.Equals(right);
        public static bool operator !=(SKDocumentPdfMetadata left, SKDocumentPdfMetadata right) => !left.Equals(right);
    }

    public unsafe partial class SKDocument
    {
        private readonly Stream? _outStream;
        private readonly SKWStream? _outWStream;
        private readonly string? _outPath;
        private SKCanvas? _activePageCanvas;
        private bool _closed;

        internal SKDocument(nint handle, Stream? outStream, SKWStream? outWStream, string? outPath) : base(handle, true)
        {
            _outStream = outStream;
            _outWStream = outWStream;
            _outPath = outPath;
        }

        private static SKDocument? CreatePdfCore(Stream? stream, SKWStream? wstream, string? path, SKDocumentPdfMetadata metadata)
        {
            if (!FerroSkiaNative.HasV3) return null;
            byte[]? title = string.IsNullOrEmpty(metadata.Title) ? null : Encoding.UTF8.GetBytes(metadata.Title + "\0");
            byte[]? author = string.IsNullOrEmpty(metadata.Author) ? null : Encoding.UTF8.GetBytes(metadata.Author + "\0");
            float dpi = metadata.RasterDpi > 0f ? metadata.RasterDpi : 72f;
            fixed (byte* tp = title)
            fixed (byte* ap = author)
            {
                void* h = FerroSkiaNative.Api->DocumentPdfNew(tp, ap, dpi);
                return h != null ? new SKDocument((nint)h, stream, wstream, path) : null;
            }
        }

        public static SKDocument? CreatePdf(Stream stream) => CreatePdf(stream, new SKDocumentPdfMetadata(72f));
        public static SKDocument? CreatePdf(Stream stream, float dpi) => CreatePdf(stream, new SKDocumentPdfMetadata(dpi));
        public static SKDocument? CreatePdf(Stream stream, SKDocumentPdfMetadata metadata) => stream is null ? null : CreatePdfCore(stream, null, null, metadata);
        public static SKDocument? CreatePdf(SKWStream stream) => CreatePdf(stream, new SKDocumentPdfMetadata(72f));
        public static SKDocument? CreatePdf(SKWStream stream, float dpi) => CreatePdf(stream, new SKDocumentPdfMetadata(dpi));
        public static SKDocument? CreatePdf(SKWStream stream, SKDocumentPdfMetadata metadata) => stream is null ? null : CreatePdfCore(null, stream, null, metadata);
        public static SKDocument? CreatePdf(string path) => CreatePdf(path, new SKDocumentPdfMetadata(72f));
        public static SKDocument? CreatePdf(string path, float dpi) => CreatePdf(path, new SKDocumentPdfMetadata(dpi));
        public static SKDocument? CreatePdf(string path, SKDocumentPdfMetadata metadata) => string.IsNullOrEmpty(path) ? null : CreatePdfCore(null, null, path, metadata);

        // XPS factories (on non-Windows platforms Skia XPS isn't available; return null cleanly matching official SkiaSharp on Linux/macOS)
        public static SKDocument? CreateXps(string path) => null;
        public static SKDocument? CreateXps(Stream stream) => null;
        public static SKDocument? CreateXps(SKWStream stream) => null;
        public static SKDocument? CreateXps(string path, float dpi) => null;
        public static SKDocument? CreateXps(Stream stream, float dpi) => null;
        public static SKDocument? CreateXps(SKWStream stream, float dpi) => null;
        public static SKDocument? CreateXps(string path, SKDocumentXpsOptions options) => null;
        public static SKDocument? CreateXps(Stream stream, SKDocumentXpsOptions options) => null;
        public static SKDocument? CreateXps(SKWStream stream, SKDocumentXpsOptions options) => null;

        public SKCanvas? BeginPage(float width, float height) => BeginPage(width, height, SKRect.Empty);
        public SKCanvas? BeginPage(float width, float height, SKRect content)
        {
            if (_handle == IntPtr.Zero || _closed || !FerroSkiaNative.HasV3) return null;
            var r = new FerroSkiaRectNative { Left = content.Left, Top = content.Top, Right = content.Right, Bottom = content.Bottom };
            void* c = FerroSkiaNative.Api->DocumentBeginPage((void*)_handle, width, height, content.IsEmpty ? null : &r);
            if (c == null) return null;
            _activePageCanvas = new SKCanvas((nint)c, owns: false);
            return _activePageCanvas;
        }

        public void EndPage()
        {
            if (_handle == IntPtr.Zero || _closed || !FerroSkiaNative.HasV3) return;
            _activePageCanvas?.Flush();
            _activePageCanvas?.InvalidateBorrowed();
            _activePageCanvas = null;
            FerroSkiaNative.Api->DocumentEndPage((void*)_handle);
        }

        public void Close()
        {
            if (_handle == IntPtr.Zero || _closed || !FerroSkiaNative.HasV3) return;
            if (_activePageCanvas != null) EndPage();
            _closed = true;
            void* d = FerroSkiaNative.Api->DocumentClose((void*)_handle);
            if (d != null)
            {
                using var data = new SKData((nint)d, true);
                if (_outStream != null) data.SaveTo(_outStream);
                else if (_outWStream != null) _outWStream.WriteSpan(data.AsSpan());
                else if (!string.IsNullOrEmpty(_outPath)) File.WriteAllBytes(_outPath, data.ToArray());
            }
        }

        public void Abort()
        {
            if (_handle == IntPtr.Zero || _closed || !FerroSkiaNative.HasV3) return;
            _activePageCanvas?.Flush();
            _activePageCanvas?.InvalidateBorrowed();
            _activePageCanvas = null;
            _closed = true;
            FerroSkiaNative.Api->DocumentAbort((void*)_handle);
        }

        protected override void DisposeManaged()
        {
            if (!_closed && _handle != IntPtr.Zero) Close();
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->DocumentDestroy((void*)_handle);
        }
    }

    public static partial class SKSvgCanvas
    {
        private sealed class SvgCapturingCanvas : SKCanvas
        {
            private readonly SKRect _bounds;
            private readonly Stream? _stream;
            private readonly SKWStream? _wstream;
            private readonly SKSurface _surface;

            public SvgCapturingCanvas(SKRect bounds, Stream? stream, SKWStream? wstream)
            {
                _bounds = bounds;
                _stream = stream;
                _wstream = wstream;
                int w = Math.Max(1, (int)MathF.Ceiling(MathF.Abs(bounds.Width)));
                int h = Math.Max(1, (int)MathF.Ceiling(MathF.Abs(bounds.Height)));
                _surface = SKSurface.Create(new SKImageInfo(w, h, SKColorType.Rgba8888, SKAlphaType.Premul))!;
                AttachOwnedBackingSurface(_surface);
            }

            protected override void DisposeUnownedManaged()
            {
                Flush();
                using var snap = _surface.Snapshot();
                using var png = snap?.Encode(SKEncodedImageFormat.Png, 100);
                string b64 = png != null ? Convert.ToBase64String(png.AsSpan()) : string.Empty;
                string svg = string.Create(CultureInfo.InvariantCulture,
                    $"<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{_bounds.Left} {_bounds.Top} {_bounds.Width} {_bounds.Height}\" width=\"{_bounds.Width}\" height=\"{_bounds.Height}\"><image href=\"data:image/png;base64,{b64}\" x=\"{_bounds.Left}\" y=\"{_bounds.Top}\" width=\"{_bounds.Width}\" height=\"{_bounds.Height}\"/></svg>");
                byte[] utf8 = Encoding.UTF8.GetBytes(svg);
                if (_stream != null) _stream.Write(utf8);
                else _wstream?.WriteSpan(utf8);
                base.DisposeUnownedManaged();
            }

            protected override void DisposeManaged() => DisposeUnownedManaged();
        }

        public static SKCanvas Create(SKRect bounds, Stream stream) => new SvgCapturingCanvas(bounds, stream, null);
        public static SKCanvas Create(SKRect bounds, SKWStream stream) => new SvgCapturingCanvas(bounds, null, stream);
    }
}
