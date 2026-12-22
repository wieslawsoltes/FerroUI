#nullable enable
// The services of the platform a window gives out, which are those of the window of FerroUI.
using Avalonia.Input.Platform;
using Avalonia.Rendering;

namespace Avalonia.Controls
{
    public partial class TopLevel
    {
        private IClipboard? _clipboard;
        private RendererDiagnostics? _diagnostics;

        private T? Feature<T>() where T : class => PlatformImpl?.TryGetFeature(typeof(T)) as T;

        public IClipboard? Clipboard => Feature<IClipboard>() ?? (_clipboard ??= new FerroClipboard(() => FerroHandle));
        public RendererDiagnostics RendererDiagnostics => _diagnostics ??= new RendererDiagnostics();

        public IClipboard? TryGetClipboard(ClipboardType type) => type == ClipboardType.Default ? Clipboard : null;
    }
}
