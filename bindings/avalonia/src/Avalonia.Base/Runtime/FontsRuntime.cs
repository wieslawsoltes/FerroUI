#nullable enable
using System.Diagnostics.CodeAnalysis;
using Avalonia.Media.Fonts;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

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
            var own = FerroBound.NotNull(fontCollection) as FontCollectionBase ?? throw new NotSupportedException($"{fontCollection.GetType()} is no {nameof(FontCollectionBase)}.");
            _typefaces.Clear();
            using var manager = Native();
            FerroAbi.Check(FerroAbi.ferro_font_manager_add_font_collection(manager.Handle, own.FerroHandle));
            GC.KeepAlive(own);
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

        private protected FontCollectionBase(ulong collection) => _asked = new(collection);

        internal ulong FerroHandle => Made().Handle;
        private ulong BaseHandle => Made() is var _ && _filled is { } filled ? filled.Handle : throw new NotSupportedException("The fonts of the system are those of the system.");

        private FerroOwned Made()
        {
            if (_asked is { } known) return known;
            ulong filled, asked = FerroImports.FontCollection(Key.OriginalString, &filled, OwnAssemblies.Contains(GetType()) ? null : (void*)Animation.OwnTransitions.NumberOf(this), &FindCalled);
            if (asked == 0) throw new ArgumentException($"'{Key}' is no key of a collection of fonts.");
            _filled = new(filled);
            return _asked = new(asked);
        }

        /// <summary>Asks a collection of an application for a character.</summary>
        private static ulong Find(FontCollectionBase own, int codepoint, FontCollectionKey* key, string? family, string? culture)
            => own.TryMatchCharacterFromPlatform(codepoint, *key, family, culture is null ? null : new(culture), out var found) ? found.FerroHandle : 0;

        protected bool TryGetNearestMatch(IDictionary<FontCollectionKey, GlyphTypeface?> glyphTypefaces, FontCollectionKey key, [NotNullWhen(true)] out GlyphTypeface? glyphTypeface)
        {
            var (keys, typefaces) = (glyphTypefaces.Keys.Append(key).ToArray(), glyphTypefaces.Values.ToArray());
            long found = FerroImports.FontNearest(MemoryMarshal.Cast<FontCollectionKey, int>(keys), Array.ConvertAll(typefaces, static typeface => typeface?.FerroHandle ?? 0));
            GC.KeepAlive(typefaces);
            return (glyphTypeface = found < 0 ? null : typefaces[found]) != null;
        }

        public virtual bool TryGetFamilyTypefaces(string familyName, [NotNullWhen(true)] out IReadOnlyList<Typeface>? familyTypefaces)
            => (familyTypefaces = new FontFamily($"{Key.OriginalString}#{familyName}").FamilyTypefaces).Count > 0;

        public IEnumerator<FontFamily> GetEnumerator() { for (int i = 0; i < Count; i++) yield return this[i]; }
    }

    internal sealed class SystemFontCollection(ulong collection) : FontCollectionBase(collection)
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
