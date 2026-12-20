#nullable enable
// The services of the platform a window gives out, which are those of the window of FerroUI.
using Avalonia.Reactive;
using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using Avalonia.Controls.Platform;
using Avalonia.Input.Platform;
using Avalonia.Platform;
using Avalonia.Platform.Storage;
using Avalonia.Rendering;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class TopLevel
    {
        private IClipboard? _clipboard;
        private ILauncher? _launcher;
        private IStorageProvider? _storageProvider;
        private RendererDiagnostics? _diagnostics;

        private T? Feature<T>() where T : class => _platformImpl?.TryGetFeature(typeof(T)) as T;

        public IClipboard? Clipboard => Feature<IClipboard>() ?? (_clipboard ??= new FerroClipboard(() => FerroHandle));
        public ILauncher Launcher => Feature<ILauncher>() ?? (_launcher ??= new FerroLauncher(() => FerroHandle));
        public IInsetsManager? InsetsManager => Feature<IInsetsManager>();
        public RendererDiagnostics RendererDiagnostics => _diagnostics ??= new RendererDiagnostics();

        public IStorageProvider StorageProvider => _storageProvider ??= AvaloniaLocator.Current.GetService<IStorageProviderFactory>()?.CreateProvider(this)
            ?? Feature<IStorageProvider>() ?? new FerroStorageProvider(() => FerroHandle);

        public IClipboard? TryGetClipboard(ClipboardType type) => type == ClipboardType.Default ? Clipboard : null;

        public Task<IDisposable> RequestPlatformInhibition(PlatformInhibitionType type, string reason) => Task.FromResult<IDisposable>(Disposable.Empty);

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
