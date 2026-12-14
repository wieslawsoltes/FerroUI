#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using FerroUI.SkiaSharp.Interop;

namespace SkiaSharp
{
    public unsafe partial class SKBlender
    {
        internal readonly SKBlendMode? _blendMode;

        internal SKBlender(nint handle, bool owns, SKBlendMode? blendMode = null) : base(handle, owns)
            => _blendMode = blendMode;

        public static SKBlender? CreateBlendMode(SKBlendMode mode)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->BlenderNewMode((int)mode);
            return h != null ? new SKBlender((nint)h, true, mode) : null;
        }

        public static SKBlender? CreateArithmetic(float k1, float k2, float k3, float k4, bool enforcePMColor)
        {
            if (!FerroSkiaNative.HasV3) return null;
            void* h = FerroSkiaNative.Api->BlenderNewArithmetic(k1, k2, k3, k4, enforcePMColor ? (byte)1 : (byte)0);
            return h != null ? new SKBlender((nint)h, true) : null;
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->BlenderDestroy((void*)_handle);
        }
    }

    public unsafe partial class SKVertices
    {
        internal SKVertices(nint handle, bool owns) : base(handle, owns) { }

        public static SKVertices? CreateCopy(SKVertexMode vmode, SKPoint[] positions, SKColor[]? colors)
            => CreateCopy(vmode, positions, null, colors, null);
        public static SKVertices? CreateCopy(SKVertexMode vmode, SKPoint[] positions, SKPoint[]? texs, SKColor[]? colors)
            => CreateCopy(vmode, positions, texs, colors, null);

        public static SKVertices? CreateCopy(SKVertexMode vmode, SKPoint[] positions, SKPoint[]? texs, SKColor[]? colors, ushort[]? indices)
        {
            if (positions is null || positions.Length == 0 || !FerroSkiaNative.HasV3) return null;
            var posF = MemoryMarshal.Cast<SKPoint, float>(positions.AsSpan());
            var texF = texs != null && texs.Length >= positions.Length ? MemoryMarshal.Cast<SKPoint, float>(texs.AsSpan(0, positions.Length)) : ReadOnlySpan<float>.Empty;
            fixed (float* pp = posF)
            fixed (float* tp = texF)
            fixed (SKColor* cp = colors != null && colors.Length >= positions.Length ? colors : null)
            fixed (ushort* ip = indices != null && indices.Length > 0 ? indices : null)
            {
                void* h = FerroSkiaNative.Api->VerticesNewCopy(
                    (int)vmode, pp, texF.IsEmpty ? null : tp, (uint*)cp,
                    positions.Length, ip, indices?.Length ?? 0);
                return h != null ? new SKVertices((nint)h, true) : null;
            }
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->VerticesDestroy((void*)_handle);
        }
    }

    public readonly ref partial struct SKRuntimeEffectUniform
    {
        public static SKRuntimeEffectUniform Empty => default;

        private readonly ReadOnlySpan<byte> _bytes;
        private readonly float _f0, _f1, _f2, _f3;
        private readonly int _inlineLen;

        private SKRuntimeEffectUniform(ReadOnlySpan<byte> bytes) { _bytes = bytes; _inlineLen = -1; }
        private SKRuntimeEffectUniform(float f0) { _f0 = f0; _inlineLen = 4; }
        private SKRuntimeEffectUniform(float f0, float f1) { _f0 = f0; _f1 = f1; _inlineLen = 8; }
        private SKRuntimeEffectUniform(float f0, float f1, float f2) { _f0 = f0; _f1 = f1; _f2 = f2; _inlineLen = 12; }
        private SKRuntimeEffectUniform(float f0, float f1, float f2, float f3) { _f0 = f0; _f1 = f1; _f2 = f2; _f3 = f3; _inlineLen = 16; }

        public bool IsEmpty => Size == 0;
        public int Size => _inlineLen >= 0 ? _inlineLen : _bytes.Length;

        public void WriteTo(Span<byte> data)
        {
            int sz = Size;
            if (sz == 0 || data.Length < sz) return;
            if (_inlineLen < 0)
            {
                _bytes.CopyTo(data);
                return;
            }
            if (_inlineLen >= 4) MemoryMarshal.Write(data, _f0);
            if (_inlineLen >= 8) MemoryMarshal.Write(data.Slice(4), _f1);
            if (_inlineLen >= 12) MemoryMarshal.Write(data.Slice(8), _f2);
            if (_inlineLen >= 16) MemoryMarshal.Write(data.Slice(12), _f3);
        }

        public static implicit operator SKRuntimeEffectUniform(float value) => new(value);
        public static implicit operator SKRuntimeEffectUniform(float[] value) => value is null ? Empty : new(MemoryMarshal.AsBytes(value.AsSpan()));
        public static implicit operator SKRuntimeEffectUniform(Span<float> value) => new(MemoryMarshal.AsBytes(value));
        public static implicit operator SKRuntimeEffectUniform(ReadOnlySpan<float> value) => new(MemoryMarshal.AsBytes(value));
        public static implicit operator SKRuntimeEffectUniform(SKPoint value) => new(value.X, value.Y);
        public static implicit operator SKRuntimeEffectUniform(SKSize value) => new(value.Width, value.Height);
        public static implicit operator SKRuntimeEffectUniform(SKPoint3 value) => new(value.X, value.Y, value.Z);
        public static implicit operator SKRuntimeEffectUniform(int value) => new(BitConverter.Int32BitsToSingle(value));
        public static implicit operator SKRuntimeEffectUniform(int[] value) => value is null ? Empty : new(MemoryMarshal.AsBytes(value.AsSpan()));
        public static implicit operator SKRuntimeEffectUniform(Span<int> value) => new(MemoryMarshal.AsBytes(value));
        public static implicit operator SKRuntimeEffectUniform(ReadOnlySpan<int> value) => new(MemoryMarshal.AsBytes(value));
        public static implicit operator SKRuntimeEffectUniform(SKPointI value) => new(BitConverter.Int32BitsToSingle(value.X), BitConverter.Int32BitsToSingle(value.Y));
        public static implicit operator SKRuntimeEffectUniform(SKSizeI value) => new(BitConverter.Int32BitsToSingle(value.Width), BitConverter.Int32BitsToSingle(value.Height));
        public static implicit operator SKRuntimeEffectUniform(SKColor value) => new(value.Red / 255f, value.Green / 255f, value.Blue / 255f, value.Alpha / 255f);
        public static implicit operator SKRuntimeEffectUniform(SKColorF value) => new(value.Red, value.Green, value.Blue, value.Alpha);
        public static implicit operator SKRuntimeEffectUniform(SKMatrix value)
        {
            float[] m = [value.ScaleX, value.SkewY, value.Persp0, value.SkewX, value.ScaleY, value.Persp1, value.TransX, value.TransY, value.Persp2];
            return new(MemoryMarshal.AsBytes(m.AsSpan()));
        }
        public static implicit operator SKRuntimeEffectUniform(float[][] value)
        {
            if (value is null || value.Length == 0) return Empty;
            int total = 0;
            for (int i = 0; i < value.Length; i++) total += value[i]?.Length ?? 0;
            var flat = new float[total];
            int idx = 0;
            for (int i = 0; i < value.Length; i++)
            {
                if (value[i] != null) { Array.Copy(value[i], 0, flat, idx, value[i].Length); idx += value[i].Length; }
            }
            return new(MemoryMarshal.AsBytes(flat.AsSpan()));
        }
    }

    public readonly partial struct SKRuntimeEffectChild
    {
        private readonly SKObject? _value;

        public SKRuntimeEffectChild(SKShader? shader) => _value = shader;
        public SKRuntimeEffectChild(SKColorFilter? colorFilter) => _value = colorFilter;
        public SKRuntimeEffectChild(SKBlender? blender) => _value = blender;

        public SKShader? Shader => _value as SKShader;
        public SKColorFilter? ColorFilter => _value as SKColorFilter;
        public SKBlender? Blender => _value as SKBlender;
        public SKObject? Value => _value;

        public static implicit operator SKRuntimeEffectChild(SKShader? shader) => new(shader);
        public static implicit operator SKRuntimeEffectChild(SKColorFilter? colorFilter) => new(colorFilter);
        public static implicit operator SKRuntimeEffectChild(SKBlender? blender) => new(blender);
    }

    internal readonly struct UniformEntry
    {
        public readonly string Name;
        public readonly int Offset;
        public readonly int Size;
        public UniformEntry(string name, int offset, int size) { Name = name; Offset = offset; Size = size; }
    }

    internal readonly struct ChildEntry
    {
        public readonly string Name;
        public readonly int Kind; // 0=shader, 1=colorFilter, 2=blender
        public ChildEntry(string name, int kind) { Name = name; Kind = kind; }
    }

    public partial class SKRuntimeEffectUniforms
    {
        private readonly string[] _names;
        private readonly Dictionary<string, UniformEntry> _map;
        internal byte[] _buffer;

        public SKRuntimeEffectUniforms(SKRuntimeEffect effect)
        {
            if (effect is null) throw new ArgumentNullException(nameof(effect));
            int sz = effect.UniformSize;
            _buffer = sz > 0 ? new byte[sz] : Array.Empty<byte>();
            _map = new Dictionary<string, UniformEntry>(StringComparer.Ordinal);
            var entries = effect.GetUniformEntries();
            _names = new string[entries.Length];
            for (int i = 0; i < entries.Length; i++)
            {
                _names[i] = entries[i].Name;
                _map[entries[i].Name] = entries[i];
            }
        }

        public SKRuntimeEffectUniforms(SKMeshSpecification specification)
        {
            if (specification is null) throw new ArgumentNullException(nameof(specification));
            _buffer = specification.UniformSize > 0 ? new byte[specification.UniformSize] : Array.Empty<byte>();
            _map = new Dictionary<string, UniformEntry>(StringComparer.Ordinal);
            _names = new string[specification.Uniforms.Count];
            for (int i = 0; i < specification.Uniforms.Count; i++)
                _names[i] = specification.Uniforms[i];
        }

        public IReadOnlyList<string> Names => _names;
        public int Count => _names.Length;
        public int Size => _buffer.Length;

        public SKRuntimeEffectUniform this[string name] { set => Add(name, value); }

        public bool Contains(string name) => name != null && _map.ContainsKey(name);

        public void Add(string name, SKRuntimeEffectUniform value)
        {
            if (!_map.TryGetValue(name, out var entry))
                throw new ArgumentException($"Uniform '{name}' not found.", nameof(name));
            if (entry.Offset >= 0 && entry.Offset + entry.Size <= _buffer.Length)
            {
                var dst = _buffer.AsSpan(entry.Offset, entry.Size);
                dst.Clear();
                if (!value.IsEmpty)
                    value.WriteTo(dst.Slice(0, Math.Min(dst.Length, value.Size)));
            }
        }

        public void Reset() => Array.Clear(_buffer);
        public SKData ToData() => SKData.CreateCopy(_buffer);
        public IEnumerator<string> GetEnumerator() => ((IEnumerable<string>)_names).GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _names.GetEnumerator();
        public void Dispose() { }
    }

    public partial class SKRuntimeEffectChildren
    {
        private readonly string[] _names;
        private readonly Dictionary<string, int> _index;
        internal readonly SKObject?[] _values;
        internal readonly int[] _kinds;

        public SKRuntimeEffectChildren(SKRuntimeEffect effect)
        {
            if (effect is null) throw new ArgumentNullException(nameof(effect));
            var entries = effect.GetChildEntries();
            _names = new string[entries.Length];
            _index = new Dictionary<string, int>(StringComparer.Ordinal);
            _values = new SKObject?[entries.Length];
            _kinds = new int[entries.Length];
            for (int i = 0; i < entries.Length; i++)
            {
                _names[i] = entries[i].Name;
                _index[entries[i].Name] = i;
                _kinds[i] = entries[i].Kind;
            }
        }

        public SKRuntimeEffectChildren(SKMeshSpecification specification)
        {
            if (specification is null) throw new ArgumentNullException(nameof(specification));
            _names = new string[specification.Children.Count];
            _index = new Dictionary<string, int>(StringComparer.Ordinal);
            _values = new SKObject?[specification.Children.Count];
            _kinds = new int[specification.Children.Count];
            for (int i = 0; i < specification.Children.Count; i++)
            {
                _names[i] = specification.Children[i];
                _index[_names[i]] = i;
            }
        }

        public IReadOnlyList<string> Names => _names;
        public int Count => _names.Length;
        public SKRuntimeEffectChild? this[string name] { set => Add(name, value); }
        public bool Contains(string name) => name != null && _index.ContainsKey(name);

        public void Add(string name, SKRuntimeEffectChild? value)
        {
            if (!_index.TryGetValue(name, out int idx))
                throw new ArgumentException($"Child '{name}' not found.", nameof(name));
            var obj = value?.Value;
            _values[idx] = obj;
            _kinds[idx] = obj switch
            {
                SKShader => 0,
                SKColorFilter => 1,
                SKBlender => 2,
                _ => _kinds[idx],
            };
        }

        public void Reset() => Array.Clear(_values);
        public SKObject[] ToArray()
        {
            var res = new SKObject[_values.Length];
            for (int i = 0; i < _values.Length; i++) res[i] = _values[i]!;
            return res;
        }
        public IEnumerator<string> GetEnumerator() => ((IEnumerable<string>)_names).GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _names.GetEnumerator();
        public void Dispose() { }
    }

    public partial class SKRuntimeEffectBuilder
    {
        public SKRuntimeEffect Effect { get; }
        public SKRuntimeEffectUniforms Uniforms { get; }
        public SKRuntimeEffectChildren Children { get; }

        public SKRuntimeEffectBuilder(SKRuntimeEffect effect)
        {
            Effect = effect ?? throw new ArgumentNullException(nameof(effect));
            Uniforms = new SKRuntimeEffectUniforms(effect);
            Children = new SKRuntimeEffectChildren(effect);
        }

        public void Dispose()
        {
            Uniforms.Dispose();
            Children.Dispose();
        }
    }

    public partial class SKRuntimeShaderBuilder
    {
        public SKRuntimeShaderBuilder(SKRuntimeEffect effect) : base(effect) { }
        public SKShader? Build() => Effect.ToShader(Uniforms, Children);
        public SKShader? Build(SKMatrix localMatrix) => Effect.ToShader(Uniforms, Children, localMatrix);
    }

    public partial class SKRuntimeColorFilterBuilder
    {
        public SKRuntimeColorFilterBuilder(SKRuntimeEffect effect) : base(effect) { }
        public SKColorFilter? Build() => Effect.ToColorFilter(Uniforms, Children);
    }

    public partial class SKRuntimeBlenderBuilder
    {
        public SKRuntimeBlenderBuilder(SKRuntimeEffect effect) : base(effect) { }
        public SKBlender? Build() => Effect.ToBlender(Uniforms, Children);
    }

    public unsafe partial class SKRuntimeEffect
    {
        private UniformEntry[]? _uniformEntries;
        private ChildEntry[]? _childEntries;
        private string[]? _uniformNames;
        private string[]? _childNames;

        internal SKRuntimeEffect(nint handle, bool owns) : base(handle, owns) { }

        public int UniformSize => _handle != IntPtr.Zero && FerroSkiaNative.HasV3
            ? (int)FerroSkiaNative.Api->RuntimeEffectUniformSize((void*)_handle)
            : 0;

        internal UniformEntry[] GetUniformEntries()
        {
            if (_uniformEntries != null) return _uniformEntries;
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return _uniformEntries = Array.Empty<UniformEntry>();
            int n = FerroSkiaNative.Api->RuntimeEffectUniformCount((void*)_handle);
            if (n <= 0) return _uniformEntries = Array.Empty<UniformEntry>();
            var list = new UniformEntry[n];
            Span<byte> nameBuf = stackalloc byte[256];
            fixed (byte* nb = nameBuf)
            {
                for (int i = 0; i < n; i++)
                {
                    FerroSkiaRuntimeUniformInfoNative info;
                    int len = FerroSkiaNative.Api->RuntimeEffectUniformInfo((void*)_handle, i, &info, nb, 256);
                    string nm = len > 0 ? Encoding.UTF8.GetString(nameBuf.Slice(0, Math.Min(len, 256))) : $"u{i}";
                    list[i] = new UniformEntry(nm, info.Offset, info.SizeInBytes);
                }
            }
            return _uniformEntries = list;
        }

        internal ChildEntry[] GetChildEntries()
        {
            if (_childEntries != null) return _childEntries;
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return _childEntries = Array.Empty<ChildEntry>();
            int n = FerroSkiaNative.Api->RuntimeEffectChildCount((void*)_handle);
            if (n <= 0) return _childEntries = Array.Empty<ChildEntry>();
            var list = new ChildEntry[n];
            Span<byte> nameBuf = stackalloc byte[256];
            fixed (byte* nb = nameBuf)
            {
                for (int i = 0; i < n; i++)
                {
                    int kind = 0;
                    int len = FerroSkiaNative.Api->RuntimeEffectChildName((void*)_handle, i, &kind, nb, 256);
                    string nm = len > 0 ? Encoding.UTF8.GetString(nameBuf.Slice(0, Math.Min(len, 256))) : $"c{i}";
                    list[i] = new ChildEntry(nm, kind);
                }
            }
            return _childEntries = list;
        }

        public IReadOnlyList<string> Uniforms
        {
            get
            {
                if (_uniformNames != null) return _uniformNames;
                var e = GetUniformEntries();
                _uniformNames = new string[e.Length];
                for (int i = 0; i < e.Length; i++) _uniformNames[i] = e[i].Name;
                return _uniformNames;
            }
        }

        public IReadOnlyList<string> Children
        {
            get
            {
                if (_childNames != null) return _childNames;
                var e = GetChildEntries();
                _childNames = new string[e.Length];
                for (int i = 0; i < e.Length; i++) _childNames[i] = e[i].Name;
                return _childNames;
            }
        }

        private static SKRuntimeEffect? CreateCore(int kind, string sksl, out string? errors)
        {
            errors = null;
            if (string.IsNullOrEmpty(sksl) || !FerroSkiaNative.HasV3) { errors = "Empty SkSL."; return null; }
            byte[] utf8 = Encoding.UTF8.GetBytes(sksl);
            Span<byte> errBuf = stackalloc byte[1024];
            fixed (byte* sp = utf8)
            fixed (byte* ep = errBuf)
            {
                void* h = kind switch
                {
                    0 => FerroSkiaNative.Api->RuntimeEffectMakeShader(sp, utf8.Length, ep, errBuf.Length),
                    1 => FerroSkiaNative.Api->RuntimeEffectMakeColorFilter(sp, utf8.Length, ep, errBuf.Length),
                    _ => FerroSkiaNative.Api->RuntimeEffectMakeBlender(sp, utf8.Length, ep, errBuf.Length),
                };
                if (h != null) return new SKRuntimeEffect((nint)h, true);
                int nul = errBuf.IndexOf((byte)0);
                errors = Encoding.UTF8.GetString(nul >= 0 ? errBuf[..nul] : errBuf);
                return null;
            }
        }

        public static SKRuntimeEffect? CreateShader(string sksl, out string? errors) => CreateCore(0, sksl, out errors);
        public static SKRuntimeEffect? CreateColorFilter(string sksl, out string? errors) => CreateCore(1, sksl, out errors);
        public static SKRuntimeEffect? CreateBlender(string sksl, out string? errors) => CreateCore(2, sksl, out errors);

        public static SKRuntimeShaderBuilder BuildShader(string sksl)
        {
            var eff = CreateShader(sksl, out var err) ?? throw new SKRuntimeEffectBuilderException(err ?? "Failed to compile SkSL shader.");
            return new SKRuntimeShaderBuilder(eff);
        }
        public static SKRuntimeColorFilterBuilder BuildColorFilter(string sksl)
        {
            var eff = CreateColorFilter(sksl, out var err) ?? throw new SKRuntimeEffectBuilderException(err ?? "Failed to compile SkSL color filter.");
            return new SKRuntimeColorFilterBuilder(eff);
        }
        public static SKRuntimeBlenderBuilder BuildBlender(string sksl)
        {
            var eff = CreateBlender(sksl, out var err) ?? throw new SKRuntimeEffectBuilderException(err ?? "Failed to compile SkSL blender.");
            return new SKRuntimeBlenderBuilder(eff);
        }

        public SKShader? ToShader() => ToShader(null, null, SKMatrix.Identity);
        public SKShader? ToShader(SKRuntimeEffectUniforms? uniforms) => ToShader(uniforms, null, SKMatrix.Identity);
        public SKShader? ToShader(SKRuntimeEffectUniforms? uniforms, SKRuntimeEffectChildren? children) => ToShader(uniforms, children, SKMatrix.Identity);
        public SKShader? ToShader(SKRuntimeEffectUniforms? uniforms, SKRuntimeEffectChildren? children, SKMatrix localMatrix)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            byte[] uBuf = uniforms?._buffer ?? (UniformSize > 0 ? new byte[UniformSize] : Array.Empty<byte>());
            int cc = children?.Count ?? 0;
            int* ck = stackalloc int[Math.Max(1, cc)];
            void** cp = stackalloc void*[Math.Max(1, cc)];
            for (int i = 0; i < cc; i++)
            {
                ck[i] = children!._kinds[i];
                cp[i] = children._values[i] != null ? (void*)children._values[i]!._handle : null;
            }
            Span<float> m = stackalloc float[9]; localMatrix.CopyTo(m);
            fixed (byte* up = uBuf)
            fixed (float* mp = m)
            {
                void* h = FerroSkiaNative.Api->RuntimeEffectBuildShader(
                    (void*)_handle, uBuf.Length > 0 ? up : null, (nuint)uBuf.Length,
                    cc > 0 ? ck : null, cc > 0 ? cp : null, cc,
                    localMatrix.IsIdentity ? null : mp);
                return h != null ? new SKShader((nint)h, true) : null;
            }
        }

        public SKColorFilter? ToColorFilter() => ToColorFilter(null, null);
        public SKColorFilter? ToColorFilter(SKRuntimeEffectUniforms? uniforms) => ToColorFilter(uniforms, null);
        public SKColorFilter? ToColorFilter(SKRuntimeEffectUniforms? uniforms, SKRuntimeEffectChildren? children)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            byte[] uBuf = uniforms?._buffer ?? (UniformSize > 0 ? new byte[UniformSize] : Array.Empty<byte>());
            int cc = children?.Count ?? 0;
            int* ck = stackalloc int[Math.Max(1, cc)];
            void** cp = stackalloc void*[Math.Max(1, cc)];
            for (int i = 0; i < cc; i++)
            {
                ck[i] = children!._kinds[i];
                cp[i] = children._values[i] != null ? (void*)children._values[i]!._handle : null;
            }
            fixed (byte* up = uBuf)
            {
                void* h = FerroSkiaNative.Api->RuntimeEffectBuildColorFilter(
                    (void*)_handle, uBuf.Length > 0 ? up : null, (nuint)uBuf.Length,
                    cc > 0 ? ck : null, cc > 0 ? cp : null, cc);
                return h != null ? new SKColorFilter((nint)h, true) : null;
            }
        }

        public SKBlender? ToBlender() => ToBlender(null, null);
        public SKBlender? ToBlender(SKRuntimeEffectUniforms? uniforms) => ToBlender(uniforms, null);
        public SKBlender? ToBlender(SKRuntimeEffectUniforms? uniforms, SKRuntimeEffectChildren? children)
        {
            if (_handle == IntPtr.Zero || !FerroSkiaNative.HasV3) return null;
            byte[] uBuf = uniforms?._buffer ?? (UniformSize > 0 ? new byte[UniformSize] : Array.Empty<byte>());
            int cc = children?.Count ?? 0;
            int* ck = stackalloc int[Math.Max(1, cc)];
            void** cp = stackalloc void*[Math.Max(1, cc)];
            for (int i = 0; i < cc; i++)
            {
                ck[i] = children!._kinds[i];
                cp[i] = children._values[i] != null ? (void*)children._values[i]!._handle : null;
            }
            fixed (byte* up = uBuf)
            {
                void* h = FerroSkiaNative.Api->RuntimeEffectBuildBlender(
                    (void*)_handle, uBuf.Length > 0 ? up : null, (nuint)uBuf.Length,
                    cc > 0 ? ck : null, cc > 0 ? cp : null, cc);
                return h != null ? new SKBlender((nint)h, true) : null;
            }
        }

        protected override void DisposeNative()
        {
            if (_handle != IntPtr.Zero && FerroSkiaNative.HasV3)
                FerroSkiaNative.Api->RuntimeEffectDestroy((void*)_handle);
        }
    }

    // ============================================================================================
    // SkiaSharp v4 SKMesh* API (Full spec/buffer/builder + real triangle rasterization via SKVertices)
    // ============================================================================================

    public readonly partial struct SKMeshSpecificationAttribute
    {
        public SKMeshSpecificationAttributeType Type { get; }
        public int Offset { get; }
        public string Name { get; }

        public SKMeshSpecificationAttribute(SKMeshSpecificationAttributeType type, int offset, string name)
        {
            Type = type; Offset = offset; Name = name ?? string.Empty;
        }
    }

    public readonly partial struct SKMeshSpecificationVarying
    {
        public SKMeshSpecificationVaryingType Type { get; }
        public string Name { get; }

        public SKMeshSpecificationVarying(SKMeshSpecificationVaryingType type, string name)
        {
            Type = type; Name = name ?? string.Empty;
        }
    }

    public partial class SKMeshSpecificationBuilder
    {
        private readonly string _vertexShader;
        private readonly string _fragmentShader;
        private readonly List<SKMeshSpecificationAttribute> _attributes = new();
        private readonly List<SKMeshSpecificationVarying> _varyings = new();
        private int _nextOffset;

        public SKMeshSpecificationBuilder(string vertexShader, string fragmentShader)
        {
            _vertexShader = vertexShader ?? string.Empty;
            _fragmentShader = fragmentShader ?? string.Empty;
        }

        public IList<SKMeshSpecificationAttribute> Attributes => _attributes;
        public IList<SKMeshSpecificationVarying> Varyings => _varyings;
        public int VertexStride { get; set; }
        public SKColorSpace? ColorSpace { get; set; }
        public SKAlphaType AlphaType { get; set; } = SKAlphaType.Premul;

        private static int SizeOfAttribute(SKMeshSpecificationAttributeType t) => t switch
        {
            SKMeshSpecificationAttributeType.Float => 4,
            SKMeshSpecificationAttributeType.Float2 => 8,
            SKMeshSpecificationAttributeType.Float3 => 12,
            SKMeshSpecificationAttributeType.Float4 => 16,
            SKMeshSpecificationAttributeType.Ubyte4Unorm => 4,
            _ => 4,
        };

        public void AddAttribute(string name, SKMeshSpecificationAttributeType type)
        {
            int off = (_nextOffset + 3) & ~3;
            _attributes.Add(new SKMeshSpecificationAttribute(type, off, name));
            _nextOffset = off + SizeOfAttribute(type);
        }

        public void AddAttribute(string name, SKMeshSpecificationAttributeType type, int offset)
        {
            _attributes.Add(new SKMeshSpecificationAttribute(type, offset, name));
            _nextOffset = Math.Max(_nextOffset, offset + SizeOfAttribute(type));
        }

        public void AddVarying(string name, SKMeshSpecificationVaryingType type)
            => _varyings.Add(new SKMeshSpecificationVarying(type, name));

        public SKMeshSpecification? Build() => Build(out _);

        public SKMeshSpecification? Build(out string? errors)
        {
            int stride = VertexStride > 0 ? VertexStride : ((_nextOffset + 3) & ~3);
            return SKMeshSpecification.Create(
                CollectionsMarshal.AsSpan(_attributes), stride,
                CollectionsMarshal.AsSpan(_varyings),
                _vertexShader, _fragmentShader, ColorSpace, AlphaType, out errors);
        }
    }

    public partial class SKMeshSpecification
    {
        public const int MaxStride = 1024;
        public const int MaxAttributes = 8;
        public const int StrideAlignment = 4;
        public const int OffsetAlignment = 4;
        public const int MaxVaryings = 6;

        internal readonly SKMeshSpecificationAttribute[] _attributes;
        internal readonly SKMeshSpecificationVarying[] _varyings;
        internal readonly string _vertexShader;
        internal readonly string _fragmentShader;
        internal readonly SKColorSpace? _colorSpace;

        internal SKMeshSpecification(
            SKMeshSpecificationAttribute[] attributes,
            int stride,
            SKMeshSpecificationVarying[] varyings,
            string vertexShader,
            string fragmentShader,
            SKColorSpace? colorSpace) : base(IntPtr.Zero, owns: false)
        {
            _attributes = attributes;
            VertexStride = stride;
            _varyings = varyings;
            _vertexShader = vertexShader;
            _fragmentShader = fragmentShader;
            _colorSpace = colorSpace;
        }

        public int VertexStride { get; }
        public int UniformSize => 0;
        public SKColorSpace? ColorSpace => _colorSpace;
        public IReadOnlyList<string> Uniforms => Array.Empty<string>();
        public IReadOnlyList<string> Children => Array.Empty<string>();

        public static SKMeshSpecification? Create(
            ReadOnlySpan<SKMeshSpecificationAttribute> attributes,
            int vertexStride,
            ReadOnlySpan<SKMeshSpecificationVarying> varyings,
            string vertexShader,
            string fragmentShader,
            SKColorSpace? colorSpace,
            SKAlphaType alphaType,
            out string? errors)
        {
            errors = null;
            if (attributes.IsEmpty || attributes.Length > MaxAttributes) { errors = "Invalid attribute count."; return null; }
            if (vertexStride <= 0 || vertexStride > MaxStride || (vertexStride % StrideAlignment) != 0) { errors = "Invalid vertex stride."; return null; }
            if (varyings.Length > MaxVaryings) { errors = "Too many varyings."; return null; }
            if (string.IsNullOrWhiteSpace(vertexShader) || string.IsNullOrWhiteSpace(fragmentShader)) { errors = "Vertex and fragment shaders are required."; return null; }
            return new SKMeshSpecification(attributes.ToArray(), vertexStride, varyings.ToArray(), vertexShader, fragmentShader, colorSpace);
        }

        public static SKMeshSpecificationBuilder CreateBuilder(string vertexShader, string fragmentShader)
            => new(vertexShader, fragmentShader);

        public SKMeshBuilder CreateMeshBuilder() => new(this);
        public SKIndexedMeshBuilder CreateIndexedMeshBuilder() => new(this);

        public SKMesh? ToMesh(
            SKMeshMode mode, SKMeshVertexBuffer vertexBuffer, int vertexCount, int vertexOffset,
            SKRuntimeEffectUniforms? uniforms, SKRuntimeEffectChildren? children, SKRect bounds, out string? errors)
        {
            errors = null;
            if (vertexBuffer is null || vertexCount <= 0 || vertexOffset < 0 || vertexOffset + vertexCount * VertexStride > vertexBuffer.Size)
            {
                errors = "Invalid vertex buffer range.";
                return null;
            }
            return new SKMesh(this, mode, vertexBuffer, vertexCount, vertexOffset, null, 0, 0, bounds);
        }

        public SKMesh? ToMeshIndexed(
            SKMeshMode mode, SKMeshVertexBuffer vertexBuffer, int vertexCount, int vertexOffset,
            SKMeshIndexBuffer indexBuffer, int indexCount, int indexOffset,
            SKRuntimeEffectUniforms? uniforms, SKRuntimeEffectChildren? children, SKRect bounds, out string? errors)
        {
            errors = null;
            if (vertexBuffer is null || indexBuffer is null || vertexCount <= 0 || indexCount <= 0)
            {
                errors = "Invalid mesh buffers.";
                return null;
            }
            if (vertexOffset < 0 || vertexOffset + vertexCount * VertexStride > vertexBuffer.Size ||
                indexOffset < 0 || indexOffset + indexCount * 2 > indexBuffer.Size)
            {
                errors = "Mesh buffer out of bounds.";
                return null;
            }
            return new SKMesh(this, mode, vertexBuffer, vertexCount, vertexOffset, indexBuffer, indexCount, indexOffset, bounds);
        }
    }

    public unsafe partial class SKMeshVertexBuffer
    {
        internal byte[] _data;

        internal SKMeshVertexBuffer(byte[] data) : base(IntPtr.Zero, owns: false) => _data = data;

        public int Size => _data.Length;

        public static SKMeshVertexBuffer? Create(ReadOnlySpan<byte> data) => data.IsEmpty ? null : new SKMeshVertexBuffer(data.ToArray());
        public static SKMeshVertexBuffer? Create(GRContext? context, ReadOnlySpan<byte> data) => Create(data);
        public static SKMeshVertexBuffer? Create(nint data, int size) => data == IntPtr.Zero || size <= 0 ? null : Create(new ReadOnlySpan<byte>((void*)data, size));
        public static SKMeshVertexBuffer? Create(GRContext? context, nint data, int size) => Create(data, size);
        public static SKMeshVertexBuffer? Create(int size) => size <= 0 ? null : new SKMeshVertexBuffer(new byte[size]);
        public static SKMeshVertexBuffer? Create(GRContext? context, int size) => Create(size);

        public SKMeshVertexBuffer Copy() => new((byte[])_data.Clone());
        public SKMeshVertexBuffer Copy(GRContext? context) => Copy();

        public bool Update(ReadOnlySpan<byte> data, int offset)
        {
            if (offset < 0 || offset + data.Length > _data.Length) return false;
            data.CopyTo(_data.AsSpan(offset));
            return true;
        }
        public bool Update(GRContext? context, ReadOnlySpan<byte> data, int offset) => Update(data, offset);
        public bool Update(nint data, int offset, int size) => data != IntPtr.Zero && size >= 0 && Update(new ReadOnlySpan<byte>((void*)data, size), offset);
        public bool Update(GRContext? context, nint data, int offset, int size) => Update(data, offset, size);
    }

    public unsafe partial class SKMeshIndexBuffer
    {
        internal byte[] _data;

        internal SKMeshIndexBuffer(byte[] data) : base(IntPtr.Zero, owns: false) => _data = data;

        public int Size => _data.Length;

        public static SKMeshIndexBuffer? Create(ReadOnlySpan<byte> data) => data.IsEmpty ? null : new SKMeshIndexBuffer(data.ToArray());
        public static SKMeshIndexBuffer? Create(GRContext? context, ReadOnlySpan<byte> data) => Create(data);
        public static SKMeshIndexBuffer? Create(nint data, int size) => data == IntPtr.Zero || size <= 0 ? null : Create(new ReadOnlySpan<byte>((void*)data, size));
        public static SKMeshIndexBuffer? Create(GRContext? context, nint data, int size) => Create(data, size);
        public static SKMeshIndexBuffer? Create(int size) => size <= 0 ? null : new SKMeshIndexBuffer(new byte[size]);
        public static SKMeshIndexBuffer? Create(GRContext? context, int size) => Create(size);

        public SKMeshIndexBuffer Copy() => new((byte[])_data.Clone());
        public SKMeshIndexBuffer Copy(GRContext? context) => Copy();

        public bool Update(ReadOnlySpan<byte> data, int offset)
        {
            if (offset < 0 || offset + data.Length > _data.Length) return false;
            data.CopyTo(_data.AsSpan(offset));
            return true;
        }
        public bool Update(GRContext? context, ReadOnlySpan<byte> data, int offset) => Update(data, offset);
        public bool Update(nint data, int offset, int size) => data != IntPtr.Zero && size >= 0 && Update(new ReadOnlySpan<byte>((void*)data, size), offset);
        public bool Update(GRContext? context, nint data, int offset, int size) => Update(data, offset, size);
    }

    public partial class SKMeshBuilder
    {
        public SKMeshSpecification Specification { get; }
        public int VertexStride => Specification.VertexStride;
        public SKRuntimeEffectUniforms Uniforms { get; }
        public SKRuntimeEffectChildren Children { get; }
        public SKMeshMode Mode { get; set; } = SKMeshMode.Triangles;
        public SKRect Bounds { get; set; }
        public SKMeshVertexBuffer? VertexBuffer { get; private set; }
        public int VertexCount { get; private set; }
        public int VertexOffset { get; private set; }

        public SKMeshBuilder(SKMeshSpecification specification)
        {
            Specification = specification ?? throw new ArgumentNullException(nameof(specification));
            Uniforms = new SKRuntimeEffectUniforms(specification);
            Children = new SKRuntimeEffectChildren(specification);
        }

        public void SetVertexBuffer(SKMeshVertexBuffer buffer)
            => SetVertexBuffer(buffer, buffer != null && VertexStride > 0 ? buffer.Size / VertexStride : 0, 0);
        public void SetVertexBuffer(SKMeshVertexBuffer buffer, int count) => SetVertexBuffer(buffer, count, 0);
        public void SetVertexBuffer(SKMeshVertexBuffer buffer, int count, int offset)
        {
            VertexBuffer = buffer;
            VertexCount = count;
            VertexOffset = offset;
        }

        public SKMesh? Build() => Build(out _);
        public SKMesh? Build(out string? errors)
            => Specification.ToMesh(Mode, VertexBuffer!, VertexCount, VertexOffset, Uniforms, Children, Bounds, out errors);

        public void Dispose()
        {
            Uniforms.Dispose();
            Children.Dispose();
        }
    }

    public partial class SKIndexedMeshBuilder
    {
        public SKMeshIndexBuffer? IndexBuffer { get; private set; }
        public int IndexCount { get; private set; }
        public int IndexOffset { get; private set; }

        public SKIndexedMeshBuilder(SKMeshSpecification specification) : base(specification) { }

        public void SetIndexBuffer(SKMeshIndexBuffer buffer)
            => SetIndexBuffer(buffer, buffer != null ? buffer.Size / 2 : 0, 0);
        public void SetIndexBuffer(SKMeshIndexBuffer buffer, int count) => SetIndexBuffer(buffer, count, 0);
        public void SetIndexBuffer(SKMeshIndexBuffer buffer, int count, int offset)
        {
            IndexBuffer = buffer;
            IndexCount = count;
            IndexOffset = offset;
        }

        public new SKMesh? Build() => Build(out _);
        public new SKMesh? Build(out string? errors)
            => Specification.ToMeshIndexed(Mode, VertexBuffer!, VertexCount, VertexOffset, IndexBuffer!, IndexCount, IndexOffset, Uniforms, Children, Bounds, out errors);
    }

    public partial class SKMesh
    {
        private readonly SKMeshSpecification _spec;
        private readonly SKMeshVertexBuffer _vb;
        private readonly SKMeshIndexBuffer? _ib;
        private SKVertices? _cachedVertices;

        internal SKMesh(
            SKMeshSpecification spec, SKMeshMode mode,
            SKMeshVertexBuffer vb, int vCount, int vOff,
            SKMeshIndexBuffer? ib, int iCount, int iOff, SKRect bounds) : base(IntPtr.Zero, owns: false)
        {
            _spec = spec;
            Mode = mode;
            _vb = vb;
            VertexCount = vCount;
            VertexOffset = vOff;
            _ib = ib;
            IndexCount = iCount;
            IndexOffset = iOff;
            Bounds = bounds;
        }

        public bool IsValid => _vb != null && VertexCount > 0;
        public SKMeshMode Mode { get; }
        public int VertexCount { get; }
        public int VertexOffset { get; }
        public int IndexCount { get; }
        public int IndexOffset { get; }
        public SKRect Bounds { get; }

        public static SKMeshBuilder CreateBuilder(SKMeshSpecification specification) => new(specification);
        public static SKIndexedMeshBuilder CreateIndexedBuilder(SKMeshSpecification specification) => new(specification);

        internal SKVertices? GetOrBuildVertices()
        {
            if (_cachedVertices != null) return _cachedVertices;
            if (!IsValid) return null;
            int stride = _spec.VertexStride;
            int posOff = -1;
            int colorOff = -1;
            SKMeshSpecificationAttributeType colorType = default;
            int texOff = -1;
            for (int i = 0; i < _spec._attributes.Length; i++)
            {
                var a = _spec._attributes[i];
                if (posOff < 0 && a.Type is SKMeshSpecificationAttributeType.Float2 or SKMeshSpecificationAttributeType.Float3 or SKMeshSpecificationAttributeType.Float4)
                    posOff = a.Offset;
                else if (colorOff < 0 && (a.Name.Contains("color", StringComparison.OrdinalIgnoreCase) || a.Type == SKMeshSpecificationAttributeType.Ubyte4Unorm))
                {
                    colorOff = a.Offset;
                    colorType = a.Type;
                }
                else if (texOff < 0 && a.Type == SKMeshSpecificationAttributeType.Float2)
                    texOff = a.Offset;
            }
            if (posOff < 0) return null;

            var positions = new SKPoint[VertexCount];
            SKColor[]? colors = colorOff >= 0 ? new SKColor[VertexCount] : null;
            SKPoint[]? texs = texOff >= 0 ? new SKPoint[VertexCount] : null;
            var span = _vb._data.AsSpan();
            for (int i = 0; i < VertexCount; i++)
            {
                int baseOff = VertexOffset + i * stride;
                float x = MemoryMarshal.Read<float>(span.Slice(baseOff + posOff));
                float y = MemoryMarshal.Read<float>(span.Slice(baseOff + posOff + 4));
                positions[i] = new SKPoint(x, y);
                if (colors != null)
                {
                    if (colorType == SKMeshSpecificationAttributeType.Ubyte4Unorm)
                    {
                        byte r = span[baseOff + colorOff], g = span[baseOff + colorOff + 1], b = span[baseOff + colorOff + 2], a = span[baseOff + colorOff + 3];
                        colors[i] = new SKColor(r, g, b, a);
                    }
                    else if (colorType == SKMeshSpecificationAttributeType.Float4)
                    {
                        float r = MemoryMarshal.Read<float>(span.Slice(baseOff + colorOff));
                        float g = MemoryMarshal.Read<float>(span.Slice(baseOff + colorOff + 4));
                        float b = MemoryMarshal.Read<float>(span.Slice(baseOff + colorOff + 8));
                        float a = MemoryMarshal.Read<float>(span.Slice(baseOff + colorOff + 12));
                        colors[i] = (SKColor)new SKColorF(r, g, b, a);
                    }
                    else
                    {
                        colors[i] = SKColors.White;
                    }
                }
                if (texs != null)
                {
                    float u = MemoryMarshal.Read<float>(span.Slice(baseOff + texOff));
                    float v = MemoryMarshal.Read<float>(span.Slice(baseOff + texOff + 4));
                    texs[i] = new SKPoint(u, v);
                }
            }
            ushort[]? indices = null;
            if (_ib != null && IndexCount > 0)
            {
                indices = new ushort[IndexCount];
                MemoryMarshal.Cast<byte, ushort>(_ib._data.AsSpan(IndexOffset, IndexCount * 2)).CopyTo(indices);
            }
            var vmode = Mode == SKMeshMode.TriangleStrip ? SKVertexMode.TriangleStrip : SKVertexMode.Triangles;
            return _cachedVertices = SKVertices.CreateCopy(vmode, positions, texs, colors, indices);
        }

        protected override void DisposeManaged()
        {
            _cachedVertices?.Dispose();
            _cachedVertices = null;
        }

        protected override void DisposeUnownedManaged() => DisposeManaged();
    }
}
