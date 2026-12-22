#nullable enable
namespace Avalonia.Controls.Primitives
{
    public abstract partial class FlyoutBase
    {
        // Of these values the runtime has the code; for others every start would compile it.
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<System.Type, object> s_classes = new();

        /// <summary>FerroUI shows a flyout, and asks an own one of an application for what is in it, and for the members its class has of its own.</summary>
        protected override void OnNativeHandleCreated(ulong handle)
            => FerroElementBridge.Attach(handle, Weak, (FerroHooks)s_classes.GetOrAdd(GetType(), static (_, first) => (object)(FerroHooks.Template | first.OverriddenMembers()), this));
    }

    public abstract partial class PopupFlyoutBase
    {
        internal override ulong ElementBuildTemplate(object? template, long scope) => (Popup.Child = CreatePresenter()).FerroHandle;
    }
}
