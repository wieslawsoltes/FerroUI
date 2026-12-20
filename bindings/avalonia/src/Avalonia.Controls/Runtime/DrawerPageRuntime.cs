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

    [global::FerroUI.Avalonia.Interop.FerroHears("Padding", "SafeAreaPadding")]
    public abstract partial class Page
    {
        static Page()
        {
            PageNavigationSystemBackButtonPressedEvent.AddClassHandler<Page>((sender, e) =>
            {
                if (!e.Handled && sender.OnSystemBackButtonPressed())
                    e.Handled = true;
            });
        }

        internal void SendNavigatedTo(NavigatedToEventArgs args)
        {
            OnNavigatedTo(args);
            NavigatedTo?.Invoke(this, args);
        }

        internal void SendNavigatedFrom(NavigatedFromEventArgs args)
        {
            OnNavigatedFrom(args);
            NavigatedFrom?.Invoke(this, args);
        }

        protected virtual bool OnSystemBackButtonPressed() => false;
    }

    /// <summary>FerroUI keeps the page within the safe area. The events of the page are raised here, and it hears the button for going back.</summary>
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
            var (before, now) = (change.OldValue as Page, change.NewValue as Page);
            SetCurrentValue(ContentProperty, now);
            before?.SendNavigatedFrom(new NavigatedFromEventArgs(now, NavigationType.Replace));
            now?.SendNavigatedTo(new NavigatedToEventArgs(before, NavigationType.Replace));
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
    [global::FerroUI.Avalonia.Interop.FerroHears("AutomaticallyApplySafeAreaPadding")]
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

