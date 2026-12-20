#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using Avalonia.Media.Fonts;
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Media
{
    public sealed unsafe partial class FontManager
    {
        private readonly Dictionary<Typeface, GlyphTypeface> _typefaces = new();
        private IFontCollection? _systemFonts;

        public static FontManager Current { get; } = new(null!);

        /// <summary>The fonts of FerroUI now: an application that starts has others.</summary>
        private static FerroBound.Temporary Native()
        {
            ulong manager;
            FerroAbi.Check(FerroAbi.ferro_font_manager_current(&manager));
            return new(manager, null);
        }

        /// <summary>The typeface of a handle, which it takes over.</summary>
        internal static Typeface TypefaceOf(ulong handle)
        {
            if (handle == 0) return default;
            using var known = new FerroBound.Temporary(handle, null);
            ulong family;
            int style, weight, stretch;
            FerroAbi.Check(FerroAbi.ferro_typeface_font_family(handle, &family));
            FerroAbi.Check(FerroAbi.ferro_typeface_style(handle, &style));
            FerroAbi.Check(FerroAbi.ferro_typeface_weight(handle, &weight));
            FerroAbi.Check(FerroAbi.ferro_typeface_stretch(handle, &stretch));
            return new Typeface(new FontFamily(family), (FontStyle)style, (FontWeight)weight, (FontStretch)stretch);
        }

        public IFontCollection SystemFonts
        {
            get
            {
                if (_systemFonts != null) return _systemFonts;
                ulong fonts;
                using var manager = Native();
                FerroAbi.Check(FerroAbi.ferro_font_manager_system_fonts(manager.Handle, &fonts));
                return _systemFonts = new FontsOfFerro(new Uri("fonts:SystemFonts"), fonts);
            }
        }

        public void AddFontCollection(IFontCollection fontCollection)
        {
            // The Inter of the package is built into FerroUI.
            if (fontCollection is { Count: 0, Key.OriginalString: "fonts:Inter" }) return;
            _typefaces.Clear();
            using var manager = Native();
            FerroAbi.Check(FerroAbi.ferro_font_manager_add_font_collection(manager.Handle, FontCollectionBase.HandleOf(fontCollection)));
            GC.KeepAlive(fontCollection);
        }

        /// <summary>A typeface is the same object each time it is asked for.</summary>
        public bool TryGetGlyphTypeface(Typeface typeface, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            if (_typefaces.TryGetValue(typeface, out glyphTypeface)) return true;
            ulong wanted, found;
            var family = (typeface.FontFamily ?? FontFamily.Default).Native;
            FerroAbi.Check(FerroAbi.ferro_typeface_with_style(family.FerroHandle, (int)typeface.Style, (int)typeface.Weight, (int)typeface.Stretch, &wanted));
            using var manager = Native();
            using var known = new FerroBound.Temporary(wanted, family);
            FerroAbi.Check(FerroAbi.ferro_font_manager_try_get_glyph_typeface(manager.Handle, wanted, &found));
            if (found == 0) return false;
            _typefaces[typeface] = glyphTypeface = new GlyphTypeface(found);
            return true;
        }
    }
}

namespace Avalonia.Media.Fonts
{
    /// <summary>A collection of FerroUI: it is made there when somebody first asks it or adds a font.</summary>
    public abstract unsafe partial class FontCollectionBase
    {
        private FerroOwned? _asked, _filled;

        private protected FontCollectionBase(ulong collection) => _asked = new(collection);

        private FerroOwned Made()
        {
            if (_asked is { } known) return known;
            ulong filled, asked;
            fixed (byte* key = FerroBound.Utf8(Key.OriginalString, stackalloc byte[256], out long length)) asked = FerroImports.FontCollection(key, length, &filled, (void*)Finder, &Find);
            if (asked == 0) throw new ArgumentException($"'{Key}' is no key of a collection of fonts.");
            (_asked, _filled) = (new(asked), new(filled));
            return _asked;
        }

        /// <summary>This object, where its class finds typefaces for characters itself.</summary>
        private nint Finder => OwnAssemblies.Contains(((Match)TryMatchCharacterFromPlatform).Method.DeclaringType!) ? 0 : Animation.OwnTransitions.NumberOf(this);
        private delegate bool Match(int codepoint, FontCollectionKey key, string? familyName, System.Globalization.CultureInfo? culture, out GlyphTypeface? glyphTypeface);

        [UnmanagedCallersOnly(CallConvs = [typeof(System.Runtime.CompilerServices.CallConvCdecl)])]
        private static ulong Find(void* collection, int codepoint, int* key, byte* family, long familyLength, byte* culture, long cultureLength)
        {
            try
            {
                static string? Text(byte* text, long length) => text == null ? null : System.Text.Encoding.UTF8.GetString(text, (int)length);
                return GCHandle.FromIntPtr((nint)collection).Target is FontCollectionBase own
                    && own.TryMatchCharacterFromPlatform(codepoint, *(FontCollectionKey*)key, Text(family, familyLength), Text(culture, cultureLength) is { } name ? new(name) : null, out var found) ? found.FerroHandle : 0;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        protected virtual bool TryMatchCharacterFromPlatform(int codepoint, FontCollectionKey key, string? familyName, System.Globalization.CultureInfo? culture, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            glyphTypeface = null;
            return false;
        }

        protected bool TryGetNearestMatch(IDictionary<FontCollectionKey, GlyphTypeface?> glyphTypefaces, FontCollectionKey key, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            var (keys, typefaces) = (glyphTypefaces.Keys.ToArray(), glyphTypefaces.Values.ToArray());
            long found;
            fixed (FontCollectionKey* first = keys)
            fixed (ulong* handles = Array.ConvertAll(typefaces, static typeface => typeface?.FerroHandle ?? 0)) found = FerroImports.FontNearest((int*)first, handles, keys.Length, (int*)&key);
            GC.KeepAlive(typefaces);
            glyphTypeface = found < 0 ? null : typefaces[found];
            return glyphTypeface != null;
        }

        internal ulong FerroHandle => Made().Handle;
        private ulong BaseHandle => Made() is var _ && _filled is { } filled ? filled.Handle : throw new NotSupportedException("The fonts of the system are those of the system.");

        internal static ulong HandleOf(IFontCollection collection)
            => FerroBound.NotNull(collection) is FontCollectionBase known ? known.FerroHandle : throw new NotSupportedException($"{collection.GetType()} is no {nameof(FontCollectionBase)}.");

        protected void AddFontFamily(FontFamily fontFamily)
        {
            FerroNative.Check(FerroImports.FontFamilyAdd(BaseHandle, FerroBound.NotNull(fontFamily).FerroHandle));
            GC.KeepAlive(fontFamily);
        }

        public bool TryAddGlyphTypeface(Stream stream, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            using var copy = new MemoryStream();
            stream.CopyTo(copy);
            ulong added;
            fixed (byte* first = copy.GetBuffer()) added = FerroImports.FontAdd(BaseHandle, first, copy.Length);
            glyphTypeface = added == 0 ? null : new GlyphTypeface(added);
            return added != 0;
        }

        public bool TryAddFontSource(Uri source)
        {
            if (source is null) return false;
            bool any = false;
            if (source.IsAbsoluteUri && source.IsFile)
            {
                foreach (var file in File.Exists(source.LocalPath) ? [source.LocalPath] : Directory.Exists(source.LocalPath) ? Directory.EnumerateFiles(source.LocalPath).Where(FontFamilyLoader.IsFontFile) : [])
                {
                    using var stream = File.OpenRead(file);
                    any |= TryAddGlyphTypeface(stream, out _);
                }
                return any;
            }
            foreach (var asset in FontFamilyLoader.LoadFontAssets(source))
            {
                using var stream = Platform.AssetLoader.Open(asset);
                any |= TryAddGlyphTypeface(stream, out _);
            }
            return any;
        }

        public virtual bool TryGetFamilyTypefaces(string familyName, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces)
        {
            familyTypefaces = new FontFamily($"{Key.OriginalString}#{familyName}").FamilyTypefaces;
            return familyTypefaces.Count > 0;
        }

        public IEnumerator<FontFamily> GetEnumerator() { for (int i = 0; i < Count; i++) yield return this[i]; }
        System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => GetEnumerator();
    }

    /// <summary>A collection FerroUI has itself, or that of the fonts a path leads to.</summary>
    internal sealed class FontsOfFerro : FontCollectionBase
    {
        private static readonly Dictionary<Uri, string?> s_assets = new();

        public override Uri Key { get; }
        internal FontsOfFerro(Uri key, ulong collection) : base(collection) => Key = key;
        private FontsOfFerro(Uri key) => Key = key;

        /// <summary>The key of the collection of the fonts a path leads to, which FerroUI gets when a family of them is first used: null for the fonts
        /// of the system. <paramref name="isFinal"/> becomes false where FerroUI does not run yet.</summary>
        internal static string? KeyOf(string? path, Uri? baseUri, ref bool isFinal)
        {
            if (path is null || path.StartsWith("fonts:", StringComparison.OrdinalIgnoreCase)) return path;
            if (!Uri.TryCreate(path, UriKind.RelativeOrAbsolute, out var source) || !source.IsAbsoluteUri && (baseUri is null || !Uri.TryCreate(baseUri, source, out source))) return null;
            if (!FerroNative.IsAvailable || !FerroNative.IsUiThread) { isFinal = false; return null; }
            if (s_assets.TryGetValue(source, out var known)) return known;
            var fonts = new FontsOfFerro(new Uri($"fonts:assets{s_assets.Count}"));
            bool any = fonts.TryAddFontSource(source);
            if (any) FontManager.Current.AddFontCollection(fonts);
            return s_assets[source] = any ? fonts.Key.OriginalString : source.Host.Equals("avalonia.fonts.inter", StringComparison.OrdinalIgnoreCase) ? "fonts:Inter" : null;
        }
    }
}

namespace Avalonia.Media
{
    /// <summary>What FerroUI knows of a font or a text, read at once (<c>managed_typefaces.rs</c>).</summary>
    internal static unsafe class FontReads
    {
        public static string[] Lines(ulong typeface, int what) => System.Text.Encoding.UTF8.GetString(Imaging.NativeBytes.Of((write, state) => FerroImports.TypefaceText(typeface, what, write, state)).ToArray())
            .Split('\n', StringSplitOptions.RemoveEmptyEntries);

        public static bool Metrics(ulong typeface, ReadOnlySpan<ushort> glyphs, Span<GlyphMetrics> metrics)
        {
            fixed (ushort* first = glyphs) fixed (GlyphMetrics* into = metrics) return FerroImports.GlyphMetrics(typeface, (char*)first, glyphs.Length, into);
        }

        public static ReadOnlySpan<Fonts.Tables.Cmap.CodepointRange> Ranges(ulong map)
            => MemoryMarshal.Cast<byte, Fonts.Tables.Cmap.CodepointRange>(Imaging.NativeBytes.Of((write, state) => FerroImports.GlyphRanges(map, write, state)).ToArray());

        public static ReadOnlySpan<int> Parts(ReadOnlySpan<char> text, int kind)
        {
            fixed (char* first = text)
            {
                var (units, length) = ((nint)first, text.Length);
                return MemoryMarshal.Cast<byte, int>(Imaging.NativeBytes.Of((write, state) => FerroImports.TextBreaks((char*)units, length, kind, write, state)).ToArray());
            }
        }
    }

    public sealed partial class GlyphTypeface
    {
        private string[]?[] _texts = new string[]?[4];
        private string[] Lines(int what) => _texts[what] ??= FontReads.Lines(FerroHandle, what);

        private static float Number(string text) => float.Parse(text, System.Globalization.CultureInfo.InvariantCulture);

        public ReadOnlySpan<string> DesignLanguages => Lines(0);
        public ReadOnlySpan<string> SupportedLanguages => Lines(1);
        public IReadOnlyList<FontVariationAxis> VariationAxes => Array.ConvertAll(Lines(2), static line => line.Split('\t') is var v
            ? new FontVariationAxis(OpenTypeTag.Parse(v[0]), v[1], Number(v[2]), Number(v[3]), Number(v[4]), v[5] == "1") : default);
        public IReadOnlyList<FontVariationInstance> NamedInstances => Lines(3).Select(static (line, index) => new FontVariationInstance(line[..line.IndexOf('\t')], index,
            line[(line.IndexOf('\t') + 1)..].Split(',', StringSplitOptions.RemoveEmptyEntries).ToDictionary(static at => OpenTypeTag.Parse(at[..at.IndexOf('=')]), static at => Number(at[(at.IndexOf('=') + 1)..])), null)).ToArray();

        public GlyphTypeface WithVariations(FontVariationSettings? settings, int? instanceIndex = null)
        {
            var varied = FerroImports.TypefaceVaried(FerroHandle, settings?.FerroHandle ?? 0, instanceIndex ?? -1);
            GC.KeepAlive(settings);
            return varied == 0 ? this : new GlyphTypeface(varied);
        }

        public bool TryGetGlyphMetrics(ReadOnlySpan<ushort> glyphIndices, Span<GlyphMetrics> metrics)
            => metrics.Length >= glyphIndices.Length && FontReads.Metrics(FerroHandle, glyphIndices, metrics);
    }
}

namespace Avalonia.Media.Fonts.Tables.Cmap
{
    public readonly partial struct CharacterToGlyphMap
    {
        public CodepointRangeEnumerator GetMappedRanges() => new(FontReads.Ranges(FerroHandle));

        public IReadOnlyDictionary<int, ushort> AsReadOnlyDictionary()
        {
            var all = new Dictionary<int, ushort>();
            for (var ranges = GetMappedRanges(); ranges.MoveNext();)
            {
                var points = Enumerable.Range(ranges.Current.Start, ranges.Current.End - ranges.Current.Start + 1).ToArray();
                var glyphs = new ushort[points.Length];
                GetGlyphs(points, glyphs);
                for (int i = 0; i < points.Length; i++) if (glyphs[i] != 0) all[points[i]] = glyphs[i];
            }
            return all;
        }
    }

    public ref partial struct CodepointRangeEnumerator
    {
        private readonly ReadOnlySpan<CodepointRange> _ranges;
        private int _next;
        internal CodepointRangeEnumerator(ReadOnlySpan<CodepointRange> ranges) => _ranges = ranges;
        public CodepointRange Current => _ranges[_next - 1];
        public bool MoveNext() => _next < _ranges.Length && ++_next > 0;
    }
}

namespace Avalonia.Media.TextFormatting.Unicode
{
    /// <summary>The parts of a text, which FerroUI finds all at once: <paramref name="size"/> numbers for each (<c>ferro_avalonia_text_breaks</c>).</summary>
    internal ref struct TextParts(ReadOnlySpan<char> text, int kind, int size)
    {
        private readonly ReadOnlySpan<int> _all = FontReads.Parts(text, kind);
        private int _next;

        public bool Next(out ReadOnlySpan<int> part)
        {
            part = _next < _all.Length ? _all.Slice(_next, size) : default;
            _next += size;
            return !part.IsEmpty;
        }
    }

    public ref partial struct GraphemeEnumerator
    {
        private TextParts _parts;
        public GraphemeEnumerator(ReadOnlySpan<char> text) => _parts = new(text, 0, 3);
        public bool MoveNext(out Grapheme grapheme)
        {
            bool has = _parts.Next(out var part);
            grapheme = has ? new(new Codepoint((uint)part[0]), part[1], part[2]) : default;
            return has;
        }
    }

    public ref partial struct WordBreakEnumerator
    {
        private readonly ReadOnlySpan<char> _text;
        private TextParts _parts;
        public WordBreakEnumerator(ReadOnlySpan<char> text) { _text = text; _parts = new(text, 1, 4); }
        public bool MoveNext(out WordSegment segment)
        {
            bool has = _parts.Next(out var part);
            segment = has ? new(part[0], _text.Slice(part[0], part[1]), part[2], part[3]) : default;
            return has;
        }
    }

    public ref partial struct SentenceBreakEnumerator
    {
        private readonly ReadOnlySpan<char> _text;
        private TextParts _parts;
        public SentenceBreakEnumerator(ReadOnlySpan<char> text) { _text = text; _parts = new(text, 2, 2); }
        public bool MoveNext(out SentenceSegment segment)
        {
            bool has = _parts.Next(out var part);
            segment = has ? new(part[0], _text.Slice(part[0], part[1])) : default;
            return has;
        }
    }

    public ref partial struct LineBreakEnumerator
    {
        private TextParts _parts;
        public LineBreakEnumerator(ReadOnlySpan<char> text) { _text = text; _parts = new(text, 3, 3); }
        public bool MoveNext(out LineBreak lineBreak)
        {
            bool has = _parts.Next(out var part);
            lineBreak = has ? new(part[0], part[1], part[2] != 0) : default;
            return has;
        }
    }
}
