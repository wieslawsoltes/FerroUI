#nullable enable
using System;
using System.Collections.Generic;
using System.ComponentModel;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using FerroUI.Avalonia.Interop;
using Avalonia.LogicalTree;
using Avalonia.Interactivity;
using Avalonia.Layout;

namespace Avalonia.Controls.Primitives
{
    public partial class ScrollEventArgs
    {
        public ScrollEventArgs(ScrollEventType eventType, double newValue)
        {
            ScrollEventType = eventType;
            NewValue = newValue;
        }
        protected internal ScrollEventArgs() { }
    }

    /// <summary>FerroUI places the thumb and the two buttons.</summary>
    public partial class Track
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == ThumbProperty || change.Property == DecreaseButtonProperty || change.Property == IncreaseButtonProperty) ChangeChild(change);
        }
    }

    /// <summary>FerroUI shows a flyout; what an application writes of one, it shows through a <see cref="Popup"/>.</summary>
    public abstract partial class FlyoutBase : IFerroElement
    {
        private protected override void OnNativeObjectCreated(ulong handle)
            => FerroElementBridge.Attach(handle, Weak, FerroHooks.None);

        public bool IsOpen
        {
            get => GetValue(IsOpenProperty);
            protected set => SetValue(IsOpenProperty, value);
        }

        public Control? Target { get; protected set; }

        public static void ShowAttachedFlyout(Control flyoutOwner) => GetAttachedFlyout(flyoutOwner)?.ShowAt(flyoutOwner);

        protected virtual void OnOpened() => Opened?.Invoke(this, EventArgs.Empty);
        protected virtual void OnClosed() => Closed?.Invoke(this, EventArgs.Empty);

        private protected virtual bool OnPopupEvent(int what)
        {
            if (what is 1 or 3) using (Adopting(IsOpenProperty)) IsOpen = what == 1;
            if (what == 1) OnOpened();
            else if (what == 3)
            {
                OnClosed();
                Target = null;
                (this as PopupFlyoutBase)?.Popup.SetPopupParent(null);
            }
            return false;
        }

        bool IFerroElement.ElementPopupEvent(int what) => OnPopupEvent(what);
    }

    public abstract partial class PopupFlyoutBase
    {
        private Popup? _popup;

        /// <summary>The popup FerroUI opens for the flyout.</summary>
        public Popup Popup => _popup ??= Popup.Of(FerroImports.FlyoutPopup(FerroHandle));

        /// <summary>The classes and the theme a flyout has for its presenter.</summary>
        private protected void DressPresenter(Classes? classes, Styling.ControlTheme? theme)
        {
            if (Popup.Child is not { } presenter) return;
            if (theme != null) presenter.Theme = theme;
            if (classes is null) return;
            foreach (var name in new List<string>(presenter.Classes))
                if (!name.StartsWith(':') && !classes.Contains(name)) presenter.Classes.Remove(name);
            foreach (var name in classes)
                if (!presenter.Classes.Contains(name)) presenter.Classes.Add(name);
        }

        public sealed override void ShowAt(Control placementTarget) => ShowAt(placementTarget, false);
        public void ShowAt(Control placementTarget, bool showAtPointer) => ShowAtCore(placementTarget, showAtPointer);
        public sealed override void Hide() => HideCore();

        private protected override bool OnPopupEvent(int what)
        {
            var args = new CancelEventArgs();
            if (what == 0)
            {
                OnOpening(args);
                Opening?.Invoke(this, EventArgs.Empty);
            }
            else if (what == 2)
            {
                OnClosing(args);
                Closing?.Invoke(this, args);
            }
            return base.OnPopupEvent(what) || args.Cancel;
        }

        protected virtual bool ShowAtCore(Control placementTarget, bool showAtPointer = false)
        {
            ArgumentNullException.ThrowIfNull(placementTarget);
            if (IsOpen) return false;
            Target = placementTarget;
            if (placementTarget.TemplatedParent is { } parent && this is Flyout { Content: StyledElement { TemplatedParent: null } content }) content.TemplatedParent = parent;
            Popup.SetPopupParent(placementTarget);
            Popup.Child ??= CreatePresenter();
            FerroElementBridge.ShowFlyout(FerroHandle, placementTarget.EnsureElement(), showAtPointer);
            return IsOpen;
        }

        protected virtual bool HideCore(bool canCancel = true)
        {
            if (IsOpen) FerroElementBridge.HideFlyout(FerroHandle, canCancel);
            return !IsOpen;
        }
    }
}

namespace Avalonia.Controls
{
    public partial class Flyout
    {
        private Classes? _flyoutPresenterClasses;
        public Classes FlyoutPresenterClasses => _flyoutPresenterClasses ??= new Classes();

        protected override Control CreatePresenter() => new FlyoutPresenter
        {
            [!ContentControl.ContentProperty] = this[!ContentProperty],
            [!ContentControl.ContentTemplateProperty] = this[!ContentTemplateProperty],
        };

        protected override void OnOpening(CancelEventArgs args)
        {
            DressPresenter(_flyoutPresenterClasses, FlyoutPresenterTheme);
            base.OnOpening(args);
        }
    }
}
