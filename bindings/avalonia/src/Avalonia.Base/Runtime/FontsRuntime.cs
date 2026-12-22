#nullable enable
using Avalonia.Media.Fonts;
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
            int* look = stackalloc int[3];
            return handle == 0 ? default : new Typeface(new FontFamily(FerroImports.TypefaceTake(handle, look)), (FontStyle)look[0], (FontWeight)look[1], (FontStretch)look[2]);
        }

        public IFontCollection SystemFonts
        {
            get
            {
                if (_systemFonts != null) return _systemFonts;
                ulong fonts;
                using var manager = Native();
                FerroAbi.Check(FerroAbi.ferro_font_manager_system_fonts(manager.Handle, &fonts));
                return _systemFonts = new FontsOfSystem(fonts);
            }
        }

        public void AddFontCollection(IFontCollection fontCollection)
        {
            _typefaces.Clear();
            using var manager = Native();
            FerroAbi.Check(FerroAbi.ferro_font_manager_add_font_collection(manager.Handle, FontCollectionBase.HandleOf(fontCollection)));
            GC.KeepAlive(fontCollection);
        }

        /// <summary>A typeface is the same object each time it is asked for.</summary>
        public bool TryGetGlyphTypeface(Typeface typeface, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            if (_typefaces.TryGetValue(typeface, out glyphTypeface)) return true;
            if (FerroImports.TypefaceGlyphs((typeface.FontFamily ?? FontFamily.Default).FerroHandle, (int)typeface.Style, (int)typeface.Weight, (int)typeface.Stretch) is not 0 and var found) _typefaces[typeface] = glyphTypeface = new GlyphTypeface(found);
            return glyphTypeface != null;
        }
    }

    public sealed unsafe partial class GlyphTypeface
    {
        private readonly string[]?[] _texts = new string[]?[4];

        /// <summary>What the font says of itself (<c>managed_typefaces.rs</c>).</summary>
        private string[] Lines(int what) => _texts[what] ??= Encoding.UTF8.GetString(FerroImports.TypefaceText<byte>(FerroHandle, what)).Split('\n', StringSplitOptions.RemoveEmptyEntries);

        private static float Number(string text) => float.Parse(text, CultureInfo.InvariantCulture);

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
        {
            fixed (ushort* first = glyphIndices) fixed (GlyphMetrics* into = metrics) return metrics.Length >= glyphIndices.Length && FerroImports.GlyphMetrics(FerroHandle, (char*)first, glyphIndices.Length, into);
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
            fixed (byte* key = FerroBound.Utf8(Key.OriginalString, stackalloc byte[256], out long length)) asked = FerroImports.FontCollection(key, length, &filled, (void*)Finder, &FindCalled);
            if (asked == 0) throw new ArgumentException($"'{Key}' is no key of a collection of fonts.");
            (_asked, _filled) = (new(asked), new(filled));
            return _asked;
        }

        /// <summary>This object, where its class finds typefaces for characters itself.</summary>
        private nint Finder => OwnAssemblies.Contains(((Match)TryMatchCharacterFromPlatform).Method.DeclaringType!) ? 0 : Animation.OwnTransitions.NumberOf(this);
        private delegate bool Match(int codepoint, FontCollectionKey key, string? familyName, CultureInfo? culture, out GlyphTypeface? glyphTypeface);

        private static ulong Find(FontCollectionBase own, int codepoint, FontCollectionKey* key, string? family, string? culture)
            => own.TryMatchCharacterFromPlatform(codepoint, *key, family, culture is null ? null : new(culture), out var found) ? found.FerroHandle : 0;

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
            glyphTypeface = FerroImports.FontAdd(BaseHandle, Imaging.Bitmap.ReadAll(stream)) is not 0 and var added ? new GlyphTypeface(added) : null;
            return glyphTypeface != null;
        }

        public virtual bool TryGetFamilyTypefaces(string familyName, [System.Diagnostics.CodeAnalysis.NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces)
        {
            familyTypefaces = new FontFamily($"{Key.OriginalString}#{familyName}").FamilyTypefaces;
            return familyTypefaces.Count > 0;
        }

        public IEnumerator<FontFamily> GetEnumerator() { for (int i = 0; i < Count; i++) yield return this[i]; }
    }

    internal sealed class FontsOfSystem(ulong collection) : FontCollectionBase(collection)
    {
        public override Uri Key { get; } = new("fonts:SystemFonts");
    }

    /// <summary>The assets of .NET, which FerroUI reads the fonts of a family from (<c>managed_fonts.rs</c>).</summary>
    internal static unsafe partial class FontAssets
    {
        internal static void Start() => FerroImports.Assets(&ReadCalled);

        private static void Read(string address, bool isFolder, void* into)
        {
            var uri = new Uri(address);
            if (isFolder) FerroImports.AssetGive(into, Encoding.UTF8.GetBytes(string.Join('\n', AssetLoader.GetAssets(uri, null).Select(static asset => asset.AbsoluteUri))));
            else if (AssetLoader.Exists(uri)) FerroImports.AssetGive(into, Imaging.Bitmap.ReadAll(AssetLoader.Open(uri)));
        }
    }
}

namespace Avalonia.Media.Fonts.Tables.Cmap
{
    public readonly partial struct CharacterToGlyphMap
    {
        public CodepointRangeEnumerator GetMappedRanges() => new(FerroImports.GlyphRanges<CodepointRange>(FerroHandle));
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
