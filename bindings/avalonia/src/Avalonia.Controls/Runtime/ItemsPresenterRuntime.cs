#nullable enable
using System.Linq;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.VisualTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI makes the panel and the containers (<c>ItemsPresenter</c> of its items control).</summary>
    public partial class ItemsPresenter
    {
        static ItemsPresenter() => ItemsPanelProperty.OverrideDefaultValue<ItemsPresenter>(new Avalonia.Controls.Templates.FuncTemplate<Panel>(static () => new StackPanel()));

        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Template;

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            if (!FerroObjects.IsTaking) FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
        }

        /// <summary>FerroUI has made the panel.</summary>
        internal override void ElementTemplateApplied()
        {
            using (new AdoptionScope())
            {
                if (VisualChildren.Count > 0) VisualChildren.Clear();
                if (Panel is not { } panel) return;
                if (panel is VirtualizingPanel virtualizing && TemplatedParent is ItemsControl owner) virtualizing.Attach(owner);
                panel.TemplatedParent = TemplatedParent;
                VisualChildren.Add(panel);
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == TemplatedParentProperty)
            {
                if (change.OldValue is ItemsControl before && ReferenceEquals(before.Presenter, this)) before.Presenter = null;
                if (change.NewValue is ItemsControl now) now.Presenter = this;
            }
            else if (change.Property == ItemsPanelProperty && FerroHandle is not 0 and var h && FerroNative.IsAvailable)
            {
                FerroElementBridge.SetPartTemplate(h, 1, ItemsPanel);
            }
        }

        public Panel? Panel => (TemplatedParent as ItemsControl)?.ItemsPanelRoot;

        public sealed override void ApplyTemplate()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.ApplyTemplate(h);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class SelectingItemsControl
    {
    }
}

namespace Avalonia.Controls
{
    public partial class ListBoxItem
    {
    }

    public partial class TabItem
    {
    }
}
