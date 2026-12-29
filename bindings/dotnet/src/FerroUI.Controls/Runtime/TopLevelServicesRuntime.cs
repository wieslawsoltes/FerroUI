// The clipboards of a window with a platform in .NET, for the controls of FerroUI.
using FerroUI.Input;
using FerroUI.Input.Platform;
using FerroUI.Platform.Storage;

namespace FerroUI.Controls;

internal static unsafe partial class FerroClipboards
{
    internal static void Own(TopLevel window) => FerroNative.Check(FerroImports.OwnClipboards(window.FerroHandle));

    private static bool Has(TopLevel window, int type) => window.OfPlatform((ClipboardType)type) != null;

    private static void Ask(TopLevel window, int type, int asked, long data, byte* formats, long length, long question)
        => FerroGiven.Ask(window.OfPlatform((ClipboardType)type)!, (FerroAsks)asked, FerroData.Of(new(data, new ReadOnlySpan<byte>(formats, (int)length).ToArray())), question);
}
