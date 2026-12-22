#nullable enable
namespace Avalonia.Controls
{
    /// <summary>A screen as FerroUI has it now.</summary>
    internal sealed class FerroScreen : Screen
    {
        private readonly FerroScreenRow _row;

        public FerroScreen(in FerroScreenRow row)
        {
            _row = row;
            Bounds = new PixelRect(row.X, row.Y, row.Width, row.Height);
            WorkingArea = new PixelRect(row.WorkingX, row.WorkingY, row.WorkingWidth, row.WorkingHeight);
            (Scaling, CurrentOrientation, IsPrimary) = (row.Scaling, (ScreenOrientation)row.Orientation, row.IsPrimary != 0);
        }

        public override bool Equals(Screen? other) => other is FerroScreen { _row: var row } && row.Equals(_row);
        public override int GetHashCode() => _row.GetHashCode();
    }

    /// <summary>The screens of FerroUI, as a platform of .NET has them.</summary>
    internal sealed class FerroScreens : IScreenImpl
    {
        /// <summary>The screens that were read last: one that is as it was is the same object.</summary>
        private static Screen[] s_known = [];

        private readonly TopLevel _owner;

        public FerroScreens(TopLevel owner) => FerroNative.Check(FerroImports.WatchScreens((_owner = owner).FerroHandle));

        public Action? Changed { get; set; }
        public IReadOnlyList<Screen> AllScreens => Read(_owner, out _);
        public int ScreenCount => AllScreens.Count;

        public Task<bool> RequestScreenDetails() => Task.FromResult(true);
        public Screen? ScreenFromRect(PixelRect rect) => ScreenHelper.ScreenFromRect(rect, AllScreens);
        public Screen? ScreenFromPoint(PixelPoint point) => ScreenHelper.ScreenFromPoint(point, AllScreens);
        public Screen? ScreenFromWindow(IWindowBaseImpl window) => ScreenHelper.ScreenFromWindow(window, AllScreens);
        public Screen? ScreenFromTopLevel(ITopLevelImpl topLevel) => topLevel is IWindowBaseImpl window ? ScreenFromWindow(window) : null;
        public Screen? ScreenOf(TopLevel topLevel) => Read(topLevel, out int current) is var all && current >= 0 ? all[current] : null;

        private static unsafe Screen[] Read(TopLevel window, out int current)
        {
            var rows = stackalloc FerroScreenRow[16];
            int at = -1;
            var screens = new Screen[Math.Min(16, FerroImports.Screens(window.FerroHandle, rows, 16, &at))];
            for (int i = 0; i < screens.Length; i++)
            {
                var screen = new FerroScreen(rows[i]);
                screens[i] = Array.Find(s_known, screen.Equals) ?? screen;
            }
            current = screens.Length > 0 ? at : -1;
            return s_known = screens;
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    /// <summary>The window of a popup, which FerroUI opens: the root of the elements in it.</summary>
    public sealed partial class PopupRoot
    {
        internal PopupRoot() { }
    }

    public partial class AdornerLayer
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DefaultFocusAdornerProperty) SetPartTemplate(4, DefaultFocusAdorner, 1);
        }
    }

    public partial class Popup
    {
        private protected override void OnTaken()
        {
            base.OnTaken();
            ChildProperty.ReadBack(this);
        }
    }
}
