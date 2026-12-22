#nullable enable
namespace Avalonia.Controls.Primitives
{
    public abstract partial class RangeBase
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ValueProperty) RaiseEvent(new RangeBaseValueChangedEventArgs(change.GetOldValue<double>(), change.GetNewValue<double>(), ValueChangedEvent, this));
        }
    }
}

namespace Avalonia.Controls
{
    /// <summary>FerroUI makes, places and moves the items of a carousel.</summary>
    public partial class VirtualizingCarouselPanel
    {
        protected internal override Control? ContainerFromIndex(int index) => ItemsControl?.ContainerFromIndex(index);
        protected internal override IEnumerable<Control>? GetRealizedContainers() => ItemsControl?.GetRealizedContainers();
        protected internal override int IndexFromContainer(Control container) => ItemsControl?.IndexFromContainer(container) ?? -1;
        protected internal override Control? ScrollIntoView(int index) => null;
    }

    /// <summary>FerroUI makes the items that are in view.</summary>
    public partial class VirtualizingStackPanel
    {
        protected internal override Control? ContainerFromIndex(int index) => ItemsControl?.ContainerFromIndex(index);
        protected internal override IEnumerable<Control>? GetRealizedContainers() => ItemsControl?.GetRealizedContainers();
        protected internal override int IndexFromContainer(Control container) => ItemsControl?.IndexFromContainer(container) ?? -1;

        protected internal override Control? ScrollIntoView(int index)
        {
            ItemsControl?.ScrollIntoView(index);
            return ContainerFromIndex(index);
        }
    }
}
