#nullable enable
// The services of the platform a window gives out: those of its platform in .NET, or those of the window of FerroUI.
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Platform.Storage;
using Avalonia.Rendering;

namespace Avalonia.Controls
{
    public partial class TopLevel
    {
        private readonly IClipboard?[] _clipboards = new IClipboard?[2];
        private RendererDiagnostics? _diagnostics;

        private T? Feature<T>() where T : class => PlatformImpl?.TryGetFeature(typeof(T)) as T;

        public IClipboard? Clipboard => TryGetClipboard(ClipboardType.Default);
        public RendererDiagnostics RendererDiagnostics => _diagnostics ??= new RendererDiagnostics();

        public IClipboard? TryGetClipboard(ClipboardType type) => OfPlatform(type) ?? OfFerro(type);

        internal IClipboard? OfPlatform(ClipboardType type)
            => Feature<IPlatformClipboardManagerImpl>() is { } all ? all.TryGetClipboard(type) : type == ClipboardType.Default ? Feature<IClipboard>() : null;

        private IClipboard? OfFerro(ClipboardType type) => !FerroImports.HasClipboard(FerroHandle, (int)type) ? null
            : _clipboards[(int)type] ??= new FerroClipboard(() => FerroHandle) { Among = type == ClipboardType.Default ? 0 : (int)FerroAsks.OfPrimarySelection };
    }

    /// <summary>The clipboards of a window with a platform in .NET, for the controls of FerroUI.</summary>
    internal static unsafe partial class FerroClipboards
    {
        internal static void Own(TopLevel window) => FerroNative.Check(FerroImports.OwnClipboards(window.FerroHandle));

        private static bool Has(TopLevel window, int type) => window.OfPlatform((ClipboardType)type) != null;

        private static void Ask(TopLevel window, int type, int asked, long data, byte* formats, long length, long question)
            => FerroGiven.Ask(window.OfPlatform((ClipboardType)type)!, (FerroAsks)asked, FerroData.Of(new(data, new ReadOnlySpan<byte>(formats, (int)length).ToArray())), question);
    }
}
