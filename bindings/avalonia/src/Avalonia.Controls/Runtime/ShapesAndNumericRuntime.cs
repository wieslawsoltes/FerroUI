#nullable enable
using Avalonia.Media;

namespace Avalonia.Controls.Shapes
{
    /// <summary>FerroUI has the geometry of a shape and draws it; it asks one an application defines for its geometry.</summary>
    public abstract partial class Shape
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Func<Geometry?>)CreateDefiningGeometry) ? FerroHooks.Template : 0);

        internal override ulong ElementBuildTemplate(object? template, long scope) => template is null ? CreateDefiningGeometry()?.FerroHandle ?? 0 : base.ElementBuildTemplate(template, scope);

        /// <summary>FerroUI has a copy of the points, which it gets again when one changes.</summary>
        private protected void OnPointsChanged(IList<Point>? before, IList<Point>? now)
        {
            if (before is INotifyCollectionChanged old) old.CollectionChanged -= SendPoints;
            if (now is INotifyCollectionChanged points) points.CollectionChanged += SendPoints;
        }

        private void SendPoints(object? points, NotifyCollectionChangedEventArgs e) => (this is Polygon ? (AvaloniaProperty)Polygon.PointsProperty : Polyline.PointsProperty).SyncTo(this, points);
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class ToggleButton
    {
        static ToggleButton() => IsCheckedChangedEvent.KeepManaged();
    }
}
