#nullable enable
// What no application sees but the libraries that the official assemblies name as friends do: the data grid above all.
// The check `--check-references` of the generator lists what such a library asks for.

namespace Avalonia.Media
{
    public abstract partial class GradientBrush : IMutableBrush { }
    public sealed partial class ImageBrush : IMutableBrush { }
    public sealed partial class SolidColorBrush : IMutableBrush { }
}
