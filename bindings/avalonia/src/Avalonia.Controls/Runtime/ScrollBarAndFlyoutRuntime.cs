#nullable enable
namespace Avalonia.Controls.Primitives
{
    /// <summary>FerroUI shows a flyout, and asks an own one of an application for what is in it.</summary>
    public abstract partial class FlyoutBase
    {
        private protected override void OnNativeObjectCreated(ulong handle) => FerroElementBridge.Attach(handle, Weak, FerroHooks.Template);

        internal override bool ElementPopupEvent(int what)
        {
            TargetProperty.ReadBack(this);
            if (what == 1) OnOpened();
            else if (what == 3) OnClosed();
            return false;
        }
    }

    public abstract partial class PopupFlyoutBase
    {
        private Popup? _popup;

        /// <summary>The popup FerroUI opens for the flyout.</summary>
        public Popup Popup => _popup ??= FerroObjects.Take<Popup>(FerroImports.FlyoutPopup(FerroHandle))!;

        internal override ulong ElementBuildTemplate(object? template, long scope) => (Popup.Child = CreatePresenter()).FerroHandle;

        internal override bool ElementPopupEvent(int what) => what switch { 0 => CancelOpening(), 2 => CancelClosing(), _ => base.ElementPopupEvent(what) };

        protected virtual bool ShowAtCore(Control placementTarget, bool showAtPointer = false)
        {
            ArgumentNullException.ThrowIfNull(placementTarget);
            bool isShown = IsOpen && ReferenceEquals(Target, placementTarget);
            FerroElementBridge.ShowFlyout(FerroHandle, placementTarget.FerroHandle, showAtPointer);
            return !isShown && IsOpen;
        }

        protected virtual bool HideCore(bool canCancel = true)
        {
            if (!IsOpen) return false;
            FerroElementBridge.HideFlyout(FerroHandle, canCancel);
            return !IsOpen;
        }
    }
}
