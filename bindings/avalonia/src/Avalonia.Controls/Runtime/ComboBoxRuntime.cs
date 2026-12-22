#nullable enable
namespace Avalonia.Controls
{
    /// <summary>What the box of a combo box shows of the selected item, for a template of .NET. FerroUI does this for its own.</summary>
    public partial class ComboBox
    {

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            UpdateSelectionBoxItem(SelectedItem);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            var text = change.Property == ItemsSourceProperty ? Text : null;
            base.OnPropertyChanged(change);
            // Other items deselect the item, which resets the text: that finds its item among them.
            if (change.Property == ItemsSourceProperty) SetCurrentValue(TextProperty, text);
            else if (change.Property == SelectedItemProperty) UpdateSelectionBoxItem(change.NewValue);
            else if (change.Property == ItemTemplateProperty || change.Property == DisplayMemberBindingProperty) CoerceValue(SelectionBoxItemTemplateProperty);
            else if (change.Property == SelectionBoxItemTemplateProperty) UpdateSelectionBoxItem(SelectedItem);
            else if (change.Property == IsDropDownOpenProperty || change.Property == FlowDirectionProperty) UpdateFlowDirection();
        }
    }
}
