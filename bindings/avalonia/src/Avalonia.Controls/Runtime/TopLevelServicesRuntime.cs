#nullable enable
// The services of the platform a window gives out, which are those of the window of FerroUI.
using System.Runtime.InteropServices;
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

        public unsafe IPlatformHandle? TryGetPlatformHandle()
        {
            string? name = null;
            var window = FerroImports.PlatformHandle(FerroHandle, &OnText, &name);
            return window == null ? null : new PlatformHandle((nint)window, name);
        }

#pragma warning disable CS8500 // the text is written while the caller waits
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe void OnText(void* state, byte* text, long length) => *(string?*)state = Encoding.UTF8.GetString(text, (int)length);
#pragma warning restore CS8500
    }
}
