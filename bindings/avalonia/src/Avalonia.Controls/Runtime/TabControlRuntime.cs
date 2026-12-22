#nullable enable
using Avalonia.Controls.Presenters;

namespace Avalonia.Controls
{
    /// <summary>FerroUI shows the selected tab in its own template. For one of .NET, and for the properties, the original does it.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("ContentTemplate")]
    public partial class TabControl
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == SelectedItemProperty) UpdateSelectedContent();
        }

        // A transition starts when both contents have their places.
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Arrange | FerroHooks.Presenters;

        // FerroUI shows the content itself in a template of its own.
        internal override unsafe bool ElementRegisterPresenter(nint presenter)
            => (Template is null ? null : At(presenter) as ContentPresenter) is { } part ? RegisterContentPresenter(part) : FerroImports.PresenterRegister((void*)NativeAddress, (void*)presenter);
    }
}
