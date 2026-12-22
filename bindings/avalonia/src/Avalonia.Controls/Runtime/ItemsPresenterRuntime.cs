#nullable enable
namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the panel and the containers (<c>ItemsPresenter</c> of its items control).</summary>
    public partial class ItemsPresenter
    {
        static ItemsPresenter() => ItemsPanelProperty.OverrideDefaultValue<ItemsPresenter>(new Avalonia.Controls.Templates.FuncTemplate<Panel>(static () => new StackPanel()));

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (!FerroObjects.IsTaking) FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TemplatedParentProperty) (change.NewValue as ItemsControl)?.OnPresenterChanged();
            else if (change.Property == ItemsPanelProperty) FerroElementBridge.SetPartTemplate(FerroHandle, 1, ItemsPanel);
        }

        public Panel? Panel => (TemplatedParent as ItemsControl)?.ItemsPanelRoot;

        public sealed override void ApplyTemplate() => FerroElementBridge.ApplyTemplate(FerroHandle);
    }
}

namespace Avalonia.Controls
{
    public abstract unsafe partial class VirtualizingPanel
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
            nint[]? places = containers?.Select(static container => container.NativeAddress).ToArray();
            fixed (nint* first = places) FerroImports.PanelGive((void**)first, places?.Length ?? 0);
            return places is null ? 0 : 1;
        }

        /// <summary>What the panel of FerroUI has for a member (<see cref="ElementPanel"/>).</summary>
        private protected long Own(int member, int value, object? of = null, bool wrap = false)
        {
            FerroSharedRing.FlushIfPending();
            return FerroImports.PanelOwn((void*)NativeAddress, member, value, (void*)((of as AvaloniaObject)?.NativeAddress ?? 0), wrap);
        }

        private protected IEnumerable<Control> OwnContainers()
        {
            var room = new ulong[CountBelow(FerroBelow.Panel)];
            long count;
            fixed (ulong* first = room) count = FerroImports.PanelOwn((void*)NativeAddress, 4, room.Length, first, false);
            return Array.ConvertAll(room[..(int)count], static container => FerroObjects.Take<Control>(container)!);
        }
    }
}
