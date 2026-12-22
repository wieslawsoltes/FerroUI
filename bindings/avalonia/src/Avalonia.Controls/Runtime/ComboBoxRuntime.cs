#nullable enable
namespace Avalonia.Controls
{
    /// <summary>FerroUI has what the box shows. The template of .NET for it is that of the items where nobody gives one.</summary>
    public partial class ComboBox
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == ItemTemplateProperty || change.Property == DisplayMemberBindingProperty) CoerceValue(SelectionBoxItemTemplateProperty);
        }
    }
}
