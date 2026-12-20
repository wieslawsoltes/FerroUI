#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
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
        internal override void OnElementTemplateApplied()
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
        public static new SelectingItemsControl? ItemsControlFromItemContainer(Control container) => ItemsControl.ItemsControlFromItemContainer(container) as SelectingItemsControl;

        protected void UpdateSelection(Control container, bool select = true, bool rangeModifier = false, bool toggleModifier = false, bool rightButton = false, bool fromFocus = false)
        {
            if (IndexFromContainer(container) is >= 0 and var index) UpdateSelection(index, select, rangeModifier, toggleModifier, rightButton, fromFocus);
        }

        protected bool UpdateSelectionFromEventSource(object? eventSource, bool select = true, bool rangeModifier = false, bool toggleModifier = false, bool rightButton = false, bool fromFocus = false)
        {
            if (GetContainerFromEventSource(eventSource) is not { } container) return false;
            UpdateSelection(container, select, rangeModifier, toggleModifier, rightButton, fromFocus);
            return true;
        }

        protected Control? GetContainerFromEventSource(object? eventSource)
            => (eventSource as Visual)?.GetSelfAndVisualAncestors().TakeWhile(visual => visual != this).OfType<Control>().FirstOrDefault(control => IndexFromContainer(control) >= 0);

        protected virtual bool ShouldTriggerSelection(Visual selectable, PointerEventArgs eventArgs) => ItemSelectionEventTriggers.ShouldTriggerSelection(selectable, eventArgs);
        protected virtual bool ShouldTriggerSelection(Visual selectable, KeyEventArgs eventArgs) => ItemSelectionEventTriggers.ShouldTriggerSelection(selectable, eventArgs);

        public virtual bool UpdateSelectionFromEvent(Control container, RoutedEventArgs eventArgs)
        {
            bool triggers = eventArgs switch
            {
                { Handled: true } => false,
                PointerEventArgs pointer => ShouldTriggerSelection(container, pointer),
                KeyEventArgs key => ShouldTriggerSelection(container, key),
                _ => eventArgs is FocusChangedEventArgs,
            };
            if (!triggers || IndexFromContainer(container) is not (>= 0 and var index)) return false;
            UpdateSelection(index, true, ItemSelectionEventTriggers.HasRangeSelectionModifier(container, eventArgs), ItemSelectionEventTriggers.HasToggleSelectionModifier(container, eventArgs),
                eventArgs is PointerEventArgs { Properties.IsRightButtonPressed: true }, eventArgs is FocusChangedEventArgs);
            return eventArgs.Handled = true;
        }
    }
}

namespace Avalonia.Controls
{
    public partial class ListBoxItem
    {
        protected bool UpdateSelectionFromEvent(RoutedEventArgs e) => SelectingItemsControl.ItemsControlFromItemContainer(this)?.UpdateSelectionFromEvent(this, e) ?? false;
    }

    public partial class TabItem
    {
        protected bool UpdateSelectionFromEvent(RoutedEventArgs e) => SelectingItemsControl.ItemsControlFromItemContainer(this)?.UpdateSelectionFromEvent(this, e) ?? false;
    }
}
