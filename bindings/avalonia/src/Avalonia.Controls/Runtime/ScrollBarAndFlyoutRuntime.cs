#nullable enable
namespace Avalonia.Controls.Primitives
{
    public abstract partial class FlyoutBase
    {
        /// <summary>FerroUI shows a flyout, and asks an own one of an application for what is in it.</summary>
        private protected override void OnNativeObjectCreated(ulong handle) => FerroElementBridge.Attach(handle, Weak, FerroHooks.Template);
    }

    public abstract partial class PopupFlyoutBase
    {
        internal override ulong ElementBuildTemplate(object? template, long scope) => (Popup.Child = CreatePresenter()).FerroHandle;
    }
}
