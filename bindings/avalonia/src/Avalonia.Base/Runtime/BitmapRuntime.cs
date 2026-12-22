#nullable enable
namespace Avalonia.Media.Imaging
{
    public partial class Bitmap
    {
        private ulong _shown;

        /// <summary>The object that shows the bitmap (<c>members_bitmaps.rs</c>), 0 for one that is disposed.</summary>
        internal ulong Shown => FerroHandle == 0 ? 0 : _shown != 0 ? _shown : _shown = FerroImports.BitmapShown(FerroHandle);

        internal static byte[] ReadAll(Stream stream)
        {
            using var bytes = new MemoryStream();
            FerroBound.NotNull(stream).CopyTo(bytes);
            return bytes.ToArray();
        }
    }
}
