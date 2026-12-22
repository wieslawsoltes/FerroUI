#nullable enable
namespace Avalonia.Controls
{
    /// <summary>FerroUI makes the items that are in view.</summary>
    public partial class VirtualizingStackPanel
    {
        protected internal override Control? ScrollIntoView(int index)
        {
            ItemsControl?.ScrollIntoView(index);
            return ContainerFromIndex(index);
        }
    }
}
