#nullable enable
using Avalonia.Media;

namespace Avalonia.Controls.Shapes
{
    /// <summary>FerroUI has the geometry of a shape and draws it; it asks one an application defines for its geometry.</summary>
    public abstract partial class Shape
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | (IsOfApplication((Func<Geometry?>)CreateDefiningGeometry) ? FerroHooks.Template : 0);

        internal override ulong ElementBuildTemplate(object? template, long scope) => template is null ? CreateDefiningGeometry()?.FerroHandle ?? 0 : base.ElementBuildTemplate(template, scope);
    }
}
