#nullable enable
using System;
using System.Collections.ObjectModel;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Dialogs
{
    public static partial class ManagedFileDialogExtensions
    {
        private static IDisposable? s_volumes;

        /// <summary>FerroUI draws the dialogs (`managed_dialogs.rs`), in what the application makes and with its volumes.</summary>
        private static void Use(ManagedFileDialogOptions? options)
        {
            ManagedDialogs(options?.AllowDirectorySelection == true, options?.CustomVolumeInfoProvider != null, options?.ContentRootFactory);
            var mounted = new ObservableCollection<MountedVolumeInfo>();
            mounted.CollectionChanged += (_, _) => FerroNative.Check(FerroImports.MountedVolumes(string.Join('\0', mounted.SelectMany(static one => new[] { one.VolumeLabel, one.VolumePath, one.VolumeSizeBytes.ToString() }))));
            s_volumes = options?.CustomVolumeInfoProvider?.Listen(mounted);
        }

        private static ulong Root(Func<ContentControl> factory) => factory().FerroHandle;
    }
}
