#nullable enable
namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the panel and the containers (<c>ItemsPresenter</c> of its items control).</summary>
    public partial class ItemsPresenter
    {
        static ItemsPresenter() => ItemsPanelProperty.OverrideDefaultValue<ItemsPresenter>(new Avalonia.Controls.Templates.FuncTemplate<Panel>(static () => new StackPanel()));

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Template | FerroHooks.Places;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (!FerroObjects.IsTaking) FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
        }

        /// <summary>FerroUI has made the panel.</summary>
        internal override void ElementTemplateApplied()
        {
            (TemplatedParent as ItemsControl)?.AttachPanel();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TemplatedParentProperty)
            {
                if (change.OldValue is ItemsControl before && ReferenceEquals(before.Presenter, this)) before.Presenter = null;
                if (change.NewValue is ItemsControl now) now.Presenter = this;
            }
            else if (change.Property == ItemsPanelProperty) FerroElementBridge.SetPartTemplate(FerroHandle, 1, ItemsPanel);
        }

        public Panel? Panel => (TemplatedParent as ItemsControl)?.ItemsPanelRoot;

        public sealed override void ApplyTemplate() => FerroElementBridge.ApplyTemplate(FerroHandle);
    }
}

