#nullable enable
namespace Avalonia.Controls
{
    /// <summary>What the box of a combo box shows of the selected item, for a template of .NET. FerroUI does this for its own.</summary>
    public partial class ComboBox
    {
        private protected override FerroHooks OverriddenMembers() => base.OverriddenMembers() | FerroHooks.Trees;

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            UpdateSelectionBoxItem(SelectedItem);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SelectedItemProperty) UpdateSelectionBoxItem(change.NewValue);
            else if (change.Property == ItemTemplateProperty || change.Property == DisplayMemberBindingProperty) CoerceValue(SelectionBoxItemTemplateProperty);
            else if (change.Property == SelectionBoxItemTemplateProperty)
            {
                // In a template of FerroUI too; that of the items it has already.
                FerroNative.Check(FerroImports.BoxTemplated(FerroHandle, SelectionBoxItemTemplate is { } template && template != GetEffectiveItemTemplate()));
                UpdateSelectionBoxItem(SelectedItem);
            }
            else if (change.Property == IsDropDownOpenProperty || change.Property == FlowDirectionProperty) UpdateFlowDirection();
        }

        internal override ulong ElementBuildItem(int index)
            => index >= -1 ? base.ElementBuildItem(index) : BuildItem(SelectionBoxItemTemplate, -2 - index);
    }
}
