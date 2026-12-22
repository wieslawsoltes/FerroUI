#nullable enable
namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the panel and the containers (<c>ItemsPresenter</c> of its items control).</summary>
    public partial class ItemsPresenter
    {
        static ItemsPresenter() => ItemsPanelProperty.OverrideDefaultValue<ItemsPresenter>(new Avalonia.Controls.Templates.FuncTemplate<Panel>(static () => new StackPanel()));

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Places;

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
    public abstract partial class VirtualizingPanel
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Items;

        /// <summary>The presenter gives the panel to its control, or takes it away.</summary>
        internal override void ElementPanelHosted(nint control)
        {
            if (ItemsControl != null) Detach();
            if (control != 0 && At(control) is ItemsControl host) Attach(host);
        }
    }
}
