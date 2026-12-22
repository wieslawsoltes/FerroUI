#nullable enable
using Avalonia.Controls.Presenters;

namespace Avalonia.Controls
{
    /// <summary>FerroUI shows the selected tab in its own template. For one of .NET, and for the properties, the original does it.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("ContentTemplate")]
    public partial class TabControl
    {
        static TabControl() => SelectedItemProperty.Changed.AddClassHandler<TabControl>(static (tabs, _) => tabs.UpdateSelectedContent());

        // A transition starts when both contents have their places.
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Arrange;

        internal override bool RegisterPresenter(ContentPresenter presenter) => RegisterContentPresenter(presenter);
    }
}
