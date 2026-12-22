#nullable enable
namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the panel and the containers (<c>ItemsPresenter</c> of its items control).</summary>
    public partial class ItemsPresenter
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TemplatedParentProperty) (change.NewValue as ItemsControl)?.OnPresenterChanged();
        }

        public Panel? Panel => (TemplatedParent as ItemsControl)?.ItemsPanelRoot;

        public sealed override void ApplyTemplate() => FerroElementBridge.ApplyTemplate(FerroHandle);
    }
}

namespace Avalonia.Controls
{
    public abstract partial class VirtualizingPanel
    {
        protected ItemsControl? ItemsControl { get; private set; }

        /// <summary>The presenter gives the panel to its control, or takes it away.</summary>
        internal override void ElementPanelHosted(nint control)
        {
            var before = ItemsControl;
            ItemsControl = At(control) as ItemsControl;
            if (ItemsControl != before) OnItemsControlChanged(before);
        }

        private ItemsControl Host => ItemsControl ?? throw new InvalidOperationException("The VirtualizingPanel does not belong to an ItemsControl.");

        /// <summary>The containers an application answers FerroUI with.</summary>
        private static long Give(IEnumerable<Control>? containers)
        {
            if (containers is null) return 0;
            FerroImports.PanelGive([.. containers.Select(static container => container.FerroHandle)]);
            return 1;
        }

        /// <summary>What the panel of FerroUI has for a member (<see cref="ElementPanel"/>).</summary>
        private protected long Own(int member, int value, object? of = null, bool wrap = false)
            => FerroElementBridge.OwnPanel(NativeAddress, member, value, (of as AvaloniaObject)?.NativeAddress ?? 0, wrap);

        private protected IEnumerable<Control> OwnContainers()
            => Array.ConvertAll(FerroImports.PanelContainers<ulong>(NativeAddress), static container => FerroObjects.Take<Control>(container)!);
    }
}
