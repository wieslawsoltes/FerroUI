#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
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

        protected override void OnNativeHandleCreated(ulong handle)
        {
            base.OnNativeHandleCreated(handle);
            RequestHooks(handle, FerroHooks.Template);
            FerroElementBridge.SetPartTemplate(handle, 1, ItemsPanelProperty.GetDefaultValue(GetType()));
        }

        /// <summary>FerroUI has made the panel.</summary>
        internal override void OnElementTemplateApplied()
        {
            using (new AdoptionScope())
            {
                if (VisualChildren.Count > 0) VisualChildren.Clear();
                if (Panel is not { } panel) return;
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
        protected Control? GetContainerFromEventSource(object? eventSource)
        {
            for (Visual? cur = eventSource as Visual; cur != null; cur = cur.VisualParent)
            {
                if (ReferenceEquals(cur, this)) return null;
                if (cur is Control c && IndexFromContainer(c) >= 0)
                    return c;
            }
            return null;
        }

        public virtual bool UpdateSelectionFromEvent(Control container, RoutedEventArgs eventArgs)
        {
            if (container == null || eventArgs == null) return false;
            int idx = IndexFromContainer(container);
            if (idx < 0) return false;

            if (eventArgs is PointerEventArgs pe)
            {
                var mods = pe.KeyModifiers;
                bool range = mods.HasFlag(KeyModifiers.Shift);
                bool toggle = mods.HasFlag(KeyModifiers.Control);
                bool right = pe.GetCurrentPoint(container).Properties.IsRightButtonPressed;
                UpdateSelection(idx, true, range, toggle, right, false);
                eventArgs.Handled = true;
                return true;
            }
            if (eventArgs is KeyEventArgs ke)
            {
                var mods = ke.KeyModifiers;
                bool range = mods.HasFlag(KeyModifiers.Shift);
                bool toggle = mods.HasFlag(KeyModifiers.Control);
                UpdateSelection(idx, true, range, toggle, false, false);
                eventArgs.Handled = true;
                return true;
            }
            return false;
        }
    }
}
