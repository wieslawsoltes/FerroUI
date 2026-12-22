#nullable enable
namespace Avalonia.Controls.Presenters
{
    /// <summary>FerroUI scrolls. What the template does not bind shows the content of the scroll viewer, also in the tree here.</summary>
    public partial class ScrollContentPresenter
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Trees;

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            if (TemplatedParent is ScrollViewer owner && !IsSet(ContentProperty)) Bind(ContentProperty, owner.GetObservable(ContentProperty), BindingPriority.Template);
        }
    }
}
