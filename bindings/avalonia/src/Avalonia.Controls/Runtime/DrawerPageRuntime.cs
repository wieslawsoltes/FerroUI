#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using System.Threading.Tasks;
using Avalonia.Controls.Documents;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Threading;

namespace Avalonia.Platform
{
#pragma warning disable CS8714
}

namespace Avalonia.Controls
{
    public partial class DrawerClosingEventArgs
    {
        internal override bool IsCanceled => Cancel;
        protected internal DrawerClosingEventArgs() { }
    }

    /// <summary>FerroUI keeps the page within the safe area and tells it what happens. It hears the button for going back here.</summary>
    public partial class PageNavigationHost
    {
        private TopLevel? _root;

        protected override Type StyleKeyOverride => typeof(ContentControl);

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if ((_root = TopLevel.GetTopLevel(this)) != null) _root.BackRequested += OnBackRequested;
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            if (_root != null) _root.BackRequested -= OnBackRequested;
            _root = null;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property != PageProperty) return;
            SetCurrentValue(ContentProperty, change.NewValue);
        }

        private void OnBackRequested(object? sender, RoutedEventArgs e)
        {
            if (e.Handled || (Presenter?.Child as Page ?? Page) is not { } page) return;
            var forwarded = new RoutedEventArgs(Page.PageNavigationSystemBackButtonPressedEvent);
            page.RaiseEvent(forwarded);
            e.Handled = forwarded.Handled;
        }
    }

    /// <summary>FerroUI shows the two bars, and keeps them and the content within the safe area.</summary>
    public partial class ContentPage
    {
        protected override Type StyleKeyOverride => typeof(ContentPage);

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property != ContentProperty && change.Property != TopCommandBarProperty && change.Property != BottomCommandBarProperty) return;
            if (change.OldValue is ILogical before) LogicalChildren.Remove(before);
            if (change.NewValue is ILogical now) LogicalChildren.Add(now);
        }
    }

    public partial class ToolTip
    {
        public static void SetIsOpen(Control element, bool value)
        {
            if (value && element.TemplatedParent != null && GetTip(element) is StyledElement tipSe && tipSe.TemplatedParent == null)
                tipSe.TemplatedParent = element.TemplatedParent;
            element.SetValue(IsOpenProperty, value);
        }
    }
}

