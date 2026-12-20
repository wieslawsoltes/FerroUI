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

        internal async Task<bool> SendNavigatingFromAsync(NavigatingFromEventArgs args)
        {
            OnNavigatingFrom(args);
            if (args.Cancel) return false;
            var handler = Navigating;
            if (handler != null)
            {
                foreach (Func<NavigatingFromEventArgs, Task> sub in handler.GetInvocationList())
                {
                    await sub(args);
                    if (args.Cancel) return false;
                }
            }
            return true;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SafeAreaPaddingProperty || change.Property == PaddingProperty)
                UpdateContentSafeAreaPadding();
        }

        protected virtual bool OnSystemBackButtonPressed() => false;
    }

    public partial class PageNavigationHost
    {
        private TopLevel? _topLevel;
        private Platform.IInsetsManager? _insetManager;
        private ContentPresenter? _contentPresenter;

        protected override Type StyleKeyOverride => typeof(ContentControl);

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            CleanUpSubscriptions();
            _topLevel = TopLevel.GetTopLevel(this);
            _insetManager = _topLevel?.InsetsManager;
            if (_insetManager != null)
            {
                _insetManager.SafeAreaChanged += InsetManager_SafeAreaChanged;
                _insetManager.DisplayEdgeToEdgePreference = true;
            }
            if (_topLevel != null)
                _topLevel.BackRequested += TopLevel_BackRequested;
            AttachContentPresenter();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
            CleanUpSubscriptions();
            if (_contentPresenter != null)
                _contentPresenter.PropertyChanged -= ContentPresenter_PropertyChanged;
        }

        private void CleanUpSubscriptions()
        {
            if (_insetManager != null)
            {
                _insetManager.SafeAreaChanged -= InsetManager_SafeAreaChanged;
                _insetManager = null;
            }
            if (_topLevel != null)
            {
                _topLevel.BackRequested -= TopLevel_BackRequested;
                _topLevel = null;
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (_contentPresenter != null)
                _contentPresenter.PropertyChanged -= ContentPresenter_PropertyChanged;
            _contentPresenter = e.NameScope.Find<ContentPresenter>("PART_ContentPresenter");
            AttachContentPresenter();
        }

        private void AttachContentPresenter()
        {
            if (_contentPresenter == null) return;
            if (_insetManager != null && _contentPresenter.Child is Page page)
                page.SafeAreaPadding = _insetManager.SafeAreaPadding;
            if (VisualRoot != null)
                _contentPresenter.PropertyChanged += ContentPresenter_PropertyChanged;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == PageProperty)
            {
                var oldPage = change.OldValue as Page;
                var newPage = change.NewValue as Page;
                SetCurrentValue(ContentProperty, newPage);
                if (_insetManager != null && newPage != null)
                    newPage.SafeAreaPadding = _insetManager.SafeAreaPadding;
                oldPage?.SendNavigatedFrom(new NavigatedFromEventArgs(newPage, NavigationType.Replace));
                newPage?.SendNavigatedTo(new NavigatedToEventArgs(oldPage, NavigationType.Replace));
            }
        }

        private void ContentPresenter_PropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (e.Property != ContentPresenter.ChildProperty) return;
            if (e.OldValue is Page oldPage) oldPage.SafeAreaPadding = default;
            if (e.NewValue is Page newPage && _insetManager != null) newPage.SafeAreaPadding = _insetManager.SafeAreaPadding;
        }

        private void InsetManager_SafeAreaChanged(object? sender, Platform.SafeAreaChangedArgs e)
        {
            if (_contentPresenter?.Child is Page page)
                page.SafeAreaPadding = e.SafeAreaPadding;
            else if (Page != null)
                Page.SafeAreaPadding = e.SafeAreaPadding;
        }

        private void TopLevel_BackRequested(object? sender, RoutedEventArgs e)
        {
            if (e.Handled) return;
            if ((Presenter?.Child as Page ?? Page) is Page page)
            {
                var forwarded = new RoutedEventArgs(Page.PageNavigationSystemBackButtonPressedEvent);
                page.RaiseEvent(forwarded);
                if (forwarded.Handled) e.Handled = true;
            }
        }
    }

    [global::FerroUI.Avalonia.Interop.FerroHears("AutomaticallyApplySafeAreaPadding")]
    public partial class ContentPage
    {
        private ContentPresenter? _contentPresenter;
        private ContentPresenter? _topCommandBarPresenter;
        private ContentPresenter? _bottomCommandBarPresenter;

        protected override Type StyleKeyOverride => typeof(ContentPage);

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _contentPresenter = e.NameScope.Find<ContentPresenter>("PART_ContentPresenter");
            _topCommandBarPresenter = e.NameScope.Find<ContentPresenter>("PART_TopCommandBar");
            _bottomCommandBarPresenter = e.NameScope.Find<ContentPresenter>("PART_BottomCommandBar");
            UpdateCommandBars();
            UpdateContentSafeAreaPadding();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ContentProperty)
            {
                if (change.OldValue is ILogical oldChild) LogicalChildren.Remove(oldChild);
                if (change.NewValue is ILogical newChild) LogicalChildren.Add(newChild);
                UpdateContentSafeAreaPadding();
            }
            else if (change.Property == AutomaticallyApplySafeAreaPaddingProperty)
            {
                UpdateContentSafeAreaPadding();
            }
            else if (change.Property == TopCommandBarProperty || change.Property == BottomCommandBarProperty)
            {
                if (change.OldValue is ILogical oldBar) LogicalChildren.Remove(oldBar);
                if (change.NewValue is ILogical newBar) LogicalChildren.Add(newBar);
                UpdateCommandBars();
                UpdateContentSafeAreaPadding();
            }
        }

        private void UpdateCommandBars()
        {
            if (_topCommandBarPresenter != null)
            {
                _topCommandBarPresenter.Content = TopCommandBar;
                _topCommandBarPresenter.IsVisible = TopCommandBar != null;
            }
            if (_bottomCommandBarPresenter != null)
            {
                _bottomCommandBarPresenter.Content = BottomCommandBar;
                _bottomCommandBarPresenter.IsVisible = BottomCommandBar != null;
            }
        }

        protected override void UpdateContentSafeAreaPadding()
        {
            var safeArea = AutomaticallyApplySafeAreaPadding ? SafeAreaPadding : default;
            var topAbsorbed = TopCommandBar is not null && _topCommandBarPresenter is not null;
            var bottomAbsorbed = BottomCommandBar is not null && _bottomCommandBarPresenter is not null;

            if (_topCommandBarPresenter != null)
                _topCommandBarPresenter.Padding = topAbsorbed ? new Thickness(safeArea.Left, safeArea.Top, safeArea.Right, 0) : default;
            if (_bottomCommandBarPresenter != null)
                _bottomCommandBarPresenter.Padding = bottomAbsorbed ? new Thickness(safeArea.Left, 0, safeArea.Right, safeArea.Bottom) : default;

            if (_contentPresenter != null)
            {
                var contentSafeArea = new Thickness(
                    safeArea.Left,
                    topAbsorbed ? 0 : safeArea.Top,
                    safeArea.Right,
                    bottomAbsorbed ? 0 : safeArea.Bottom);

                var p = Padding;
                _contentPresenter.Padding = AutomaticallyApplySafeAreaPadding
                    ? new Thickness(
                        Math.Max(p.Left, contentSafeArea.Left),
                        Math.Max(p.Top, contentSafeArea.Top),
                        Math.Max(p.Right, contentSafeArea.Right),
                        Math.Max(p.Bottom, contentSafeArea.Bottom))
                    : p;
                _contentPresenter.InvalidateMeasure();
            }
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

