#nullable enable
namespace Avalonia.Media.Imaging
{
    public partial class Bitmap
    {
        private protected ulong _shown;

        /// <summary>The object that shows the bitmap (<c>members_bitmaps.rs</c>), 0 for one that is disposed.</summary>
        internal ulong Shown => FerroHandle == 0 ? 0 : _shown != 0 ? _shown : _shown = FerroImports.BitmapShown(FerroHandle);

        internal static byte[] ReadAll(Stream stream)
        {
            using var bytes = new MemoryStream();
            FerroBound.NotNull(stream).CopyTo(bytes);
            return bytes.ToArray();
        }
    }

    public unsafe partial class WriteableBitmap
    {
        [ThreadStatic] private static uint t_thread;
        private PixelPlace* _place;

        private static uint Thread => t_thread != 0 ? t_thread : t_thread = FerroImports.ThreadNumber();

        /// <summary>Gives out the memory of the bitmap itself. One thread has it at a time, which may lock it again: the others and the renderer wait until it is given back.</summary>
        public ILockedFramebuffer Lock()
        {
            var place = _place;
            if (!FerroPixels.Take(place, FerroHandle, Thread)) FerroNative.Check(FerroImports.BitmapLock(FerroHandle, &place));
            return new Held(this, _place = place);
        }

        private sealed class Held(WriteableBitmap bitmap, PixelPlace* place) : ILockedFramebuffer
        {
            public nint Address => place->Address;
            public PixelSize Size => new(place->Width, place->Height);
            public int RowBytes => place->RowBytes;
            public Vector Dpi => new(place->DpiX, place->DpiY);
            public PixelFormat Format => *(PixelFormat*)&place->Format;
            public AlphaFormat AlphaFormat => (AlphaFormat)place->AlphaFormat;

            public void Dispose()
            {
                if (!FerroPixels.Give(place, Thread)) throw new SynchronizationLockException();
                place = null;
                if (bitmap._shown != 0) FerroImports.BitmapChanged(bitmap.FerroHandle);
            }
        }
    }
}
