#nullable enable
using System;
using System.Collections.ObjectModel;
using System.Linq;
using System.Runtime.InteropServices;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Dialogs
{
    public static unsafe partial class ManagedFileDialogExtensions
    {
        private static IDisposable? s_volumes;

        /// <summary>FerroUI draws the dialogs (`managed_dialogs.rs`), in what the application makes and with its volumes.</summary>
        private static void Use(ManagedFileDialogOptions? options)
        {
            var (volumes, root) = (options?.CustomVolumeInfoProvider, options?.ContentRootFactory);
            FerroNative.Check(FerroImports.ManagedDialogs(options?.AllowDirectorySelection == true, volumes != null, &RootCalled, root is null ? null : (void*)GCHandle.ToIntPtr(GCHandle.Alloc(root))));
            if (volumes is null) return;
            var mounted = new ObservableCollection<MountedVolumeInfo>();
            void Tell() => FerroNative.Check(FerroImports.MountedVolumes(string.Join('\0', mounted.SelectMany(static one => new[] { one.VolumeLabel, one.VolumePath, one.VolumeSizeBytes.ToString() }))));
            s_volumes = volumes.Listen(mounted);
            mounted.CollectionChanged += (_, _) => Tell();
            Tell();
        }

        private static ulong Root(Func<ContentControl> factory) => factory().FerroHandle;
    }
}
