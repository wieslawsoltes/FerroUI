#nullable enable
using System.Diagnostics.CodeAnalysis;
using Avalonia.Media.Fonts;

namespace Avalonia.Media
{
    public sealed unsafe partial class FontManager
    {
        private readonly Dictionary<Typeface, GlyphTypeface?> _typefaces = new();

        public static FontManager Current { get; } = new(null!);
        public IFontCollection SystemFonts => field ??= new SystemFontCollection(FerroImports.SystemFonts());

        /// <summary>The fonts of FerroUI now: an application that starts has others.</summary>
        private static FerroBound.Temporary Native() => new(FerroImports.FontManager(), null);

        /// <summary>The typeface of a handle, which it takes over.</summary>
        internal static Typeface TypefaceOf(ulong handle)
        {
            FerroTypeface look;
            return !FerroImports.TypefaceTake(handle, &look) ? default
                : new(new FontFamily(look.FontFamily), (FontStyle)look.Style, (FontWeight)look.Weight, (FontStretch)look.Stretch, look.FontVariations == 0 ? null : new(look.FontVariations));
        }

        public void AddFontCollection(IFontCollection fontCollection)
        {
            FontCollectionBase.Add(FerroBound.NotNull(fontCollection));
            _typefaces.Clear();
        }

        public void RemoveFontCollection(Uri key)
        {
            FerroNative.Check(FerroImports.FontCollectionRemove(FerroBound.NotNull(key).OriginalString));
            _typefaces.Clear();
        }

        /// <summary>A typeface is the same object each time it is asked for.</summary>
        public bool TryGetGlyphTypeface(Typeface typeface, [NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            ref var known = ref CollectionsMarshal.GetValueRefOrAddDefault(_typefaces, typeface, out _);
            return (glyphTypeface = known ??= FerroImports.TypefaceGlyphs(typeface.Sent) is not 0 and var found ? new(found) : null) != null;
        }
    }
}

namespace Avalonia.Media.Fonts
{
    /// <summary>A collection of FerroUI: it is made there when somebody first asks it or adds a font.</summary>
    public abstract unsafe partial class FontCollectionBase
    {
        private FerroOwned? _asked, _filled;

        /// <summary>A collection may be given an address of assets before the program names any font.</summary>
        static partial void Started() => FontAssets.Start();

        private protected FontCollectionBase(ulong collection) => _asked = new(collection);

        internal ulong FerroHandle => Made().Handle;
        private ulong BaseHandle => Made() is var _ && _filled is { } filled ? filled.Handle : throw new NotSupportedException("The fonts of the system are those of the system.");

        private delegate bool Finds(string family, FontStyle style, FontWeight weight, FontStretch stretch, out GlyphTypeface? found);
        private delegate bool Makes(GlyphTypeface from, FontStyle style, FontWeight weight, FontStretch stretch, out GlyphTypeface? made);
        private delegate bool Lists(string family, out IReadOnlyList<Typeface>? faces);
        private delegate bool Matches(int codepoint, FontStyle style, FontWeight weight, FontStretch stretch, string? family, System.Globalization.CultureInfo? culture, out Typeface match);
        private delegate bool Falls(int codepoint, FontCollectionKey key, string? family, System.Globalization.CultureInfo? culture, out GlyphTypeface? found);

        /// <summary>Whether the class is one that finds fonts itself, which FerroUI asks. Most only say where their fonts are.</summary>
        private bool FindsItself => AvaloniaObject.IsOfApplication((Finds)TryGetGlyphTypeface) || AvaloniaObject.IsOfApplication((Makes)TryCreateSyntheticGlyphTypeface) || AvaloniaObject.IsOfApplication((Lists)TryGetFamilyTypefaces)
            || AvaloniaObject.IsOfApplication((Matches)TryMatchCharacter) || AvaloniaObject.IsOfApplication((Falls)TryMatchCharacterFromPlatform);

        private FerroOwned Made()
        {
            if (_asked is { } known) return known;
            ulong filled, asked = FerroImports.FontCollection(Key.OriginalString, &filled, FindsItself ? (ulong)FerroElementBridge.TemplateId(this) : 0);
            if (asked == 0) throw new ArgumentException($"'{Key}' is no key of a collection of fonts.");
            _filled = new(filled);
            return _asked = new(asked);
        }

        /// <summary>Gives FerroUI a collection, whose object it keeps until the fonts are taken away.</summary>
        internal static void Add(IFontCollection fonts)
        {
            var (own, key) = ((fonts as FontCollectionBase)?.FerroHandle ?? 0, fonts.Key.OriginalString);
            var kept = KeptValues.Keep(fonts);
            FerroNative.Check(FerroImports.FontCollectionAdd(own, key, (ulong)FerroElementBridge.TemplateId(fonts), &kept));
        }

        private static FontFamily Family(IFontCollection own, int index) => own[index];

        private static void Faces(IFontCollection own, string family, void* into)
        {
            if (own.TryGetFamilyTypefaces(family, out var found)) FerroImports.FontFacesGive(into, found.Select(static typeface => typeface.Sent).ToArray());
            GC.KeepAlive(found);
        }

        protected bool TryGetNearestMatch(IDictionary<FontCollectionKey, GlyphTypeface?> glyphTypefaces, FontCollectionKey key, [NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            var (keys, typefaces) = (glyphTypefaces.Keys.Append(key).ToArray(), glyphTypefaces.Values.ToArray());
            long found = FerroImports.FontNearest(MemoryMarshal.Cast<FontCollectionKey, int>(keys), Array.ConvertAll(typefaces, static typeface => typeface?.FerroHandle ?? 0));
            GC.KeepAlive(typefaces);
            return (glyphTypeface = found < 0 ? null : typefaces[found]) != null;
        }

        public IEnumerator<FontFamily> GetEnumerator() { for (int i = 0; i < Count; i++) yield return this[i]; }
    }

    internal sealed class SystemFontCollection(ulong collection) : FontCollectionBase(collection)
    {
        public override Uri Key { get; } = new("fonts:SystemFonts");
    }

    /// <summary>The assets of .NET, which FerroUI reads the fonts of a family from (<c>managed_fonts.rs</c>). It has them once the program names a font in a text
    /// or loads a document: before that no address of one can reach it, and a program that never does either has no code that reads assets.</summary>
    internal static unsafe partial class FontAssets
    {
        internal static void Start()
        {
            if (Threading.Dispatcher.Given != null) return;
            Threading.Dispatcher.Given = static () => FerroImports.Assets(&ReadCalled);
            Threading.Dispatcher.Given();
        }

        private static void Read(string address, bool isFolder, void* into)
        {
            var uri = new Uri(address);
            if (isFolder) FerroImports.AssetGive(into, Encoding.UTF8.GetBytes(string.Join('\n', AssetLoader.GetAssets(uri, null).Select(static asset => asset.AbsoluteUri))));
            else if (AssetLoader.Exists(uri)) FerroImports.AssetGive(into, Imaging.Bitmap.ReadAll(AssetLoader.Open(uri)));
        }
    }
}
