#nullable enable
namespace Avalonia
{
    public sealed partial class UnsetValueType { internal static readonly UnsetValueType Instance = new(); }
}

namespace Avalonia.Input
{
    public partial class Cursor : IFerroOwned
    {
        private readonly StandardCursorType _type;
        private readonly Func<ulong>? _picture;
        private FerroOwned? _made;

        public Cursor(StandardCursorType cursorType) => _type = cursorType;
        public Cursor(Media.Imaging.Bitmap cursor, PixelPoint hotSpot) => _picture = () => FerroImports.CursorOf(cursor.FerroHandle, hotSpot.X, hotSpot.Y);

        /// <summary>The cursor of FerroUI for a picture; a standard one goes by its name.</summary>
        ulong IFerroOwned.FerroHandle => _picture is null ? 0 : (_made ??= new(_picture())).Handle;

        public void Dispose() { }
        public static Cursor Parse(string s) => Enum.TryParse<StandardCursorType>(s, true, out var type) ? new Cursor(type) : throw new ArgumentException($"Unrecognized cursor type '{s}'.");
        public override string ToString() => _picture != null ? "BitmapCursor" : _type.ToString();
    }
}
