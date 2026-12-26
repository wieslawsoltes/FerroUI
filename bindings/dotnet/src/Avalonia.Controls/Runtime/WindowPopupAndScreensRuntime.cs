#nullable enable
namespace Avalonia.Controls
{
    /// <summary>The screens a window of FerroUI may be on, as a platform in .NET has them: one that is as it was is the same object.</summary>
    internal sealed class FerroScreens : ScreensBase<FerroScreenRow, FerroScreens.One>
    {
        private readonly TopLevel _owner;

        public FerroScreens(TopLevel owner) => FerroNative.Check(FerroImports.WatchScreens((_owner = owner).FerroHandle));

        protected override IReadOnlyList<FerroScreenRow> GetAllScreenKeys() => FerroImports.Screens<FerroScreenRow>(_owner.FerroHandle);
        protected override One CreateScreenFromKey(FerroScreenRow key) => new(key);
        public Screen? ScreenOf(TopLevel topLevel) => AllScreens.ElementAtOrDefault(FerroImports.ScreenOf(topLevel.FerroHandle));

        internal sealed class One : PlatformScreen
        {
            private readonly FerroScreenRow _row;

            public One(in FerroScreenRow row) : base(null!)
            {
                _row = row;
                (Bounds, WorkingArea) = (new(row.X, row.Y, row.Width, row.Height), new(row.WorkingX, row.WorkingY, row.WorkingWidth, row.WorkingHeight));
                (Scaling, CurrentOrientation, IsPrimary) = (row.Scaling, (ScreenOrientation)row.Orientation, row.IsPrimary != 0);
            }

            public override bool Equals(Screen? other) => other is One { _row: var row } && row.Equals(_row);
            public override int GetHashCode() => _row.GetHashCode();
        }
    }
}
