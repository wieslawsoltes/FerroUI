#nullable enable
using Avalonia.Data.Core;
using Avalonia.Data.Core.Plugins;

// What no application sees but the libraries that the official assemblies name as friends do: the data grid above all.
// The check `--check-references` of the generator lists what such a library asks for.

namespace Avalonia
{
    public partial class Visual
    {
        internal bool IsAttachedToVisualTree => VisualRoot != null;
    }
}

namespace Avalonia.Media
{
    internal interface IMutableBrush : IBrush
    {
        internal IImmutableBrush ToImmutable();
    }

    public abstract partial class Brush : IMutableBrush
    {
        IImmutableBrush IMutableBrush.ToImmutable() => this switch
        {
            GradientBrush gradient => gradient.ToImmutable(),
            ImageBrush image => image.ToImmutable(),
            ISolidColorBrush solid => new Immutable.ImmutableSolidColorBrush(solid),
            _ => throw new NotSupportedException($"A {GetType().Name} has no form that does not change."),
        };
    }
}

namespace Avalonia.Input
{
    public partial interface IInputRoot
    {
        internal IInputElement? PointerOverElement { get => Hovered(FocusRoot); set { } }

        private static IInputElement? Hovered(InputElement? at)
        {
            if (at is not { IsPointerOver: true }) return null;
            for (int i = 0; i < at.VisualCount; i++)
                if (at.VisualAt(i) is InputElement { IsPointerOver: true } inner) return Hovered(inner);
            return at;
        }
    }
}
