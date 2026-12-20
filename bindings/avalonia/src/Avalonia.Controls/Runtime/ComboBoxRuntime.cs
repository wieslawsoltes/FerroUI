#nullable enable
using System;
using Avalonia.Controls.Shapes;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Layout;
using Avalonia.Media;

namespace Avalonia.Controls
{
    /// <summary>What the box of a combo box shows of the selected item, for a template of .NET. FerroUI does this for its own.</summary>
    public partial class ComboBox
    {
        public static readonly StyledProperty<IDataTemplate?> SelectionBoxItemTemplateProperty = AvaloniaProperty.Register<ComboBox, IDataTemplate?>(
            nameof(SelectionBoxItemTemplate), defaultBindingMode: BindingMode.TwoWay, coerce: static (box, template) => template ?? (box as ComboBox)?.EffectiveItemTemplate);

        private object? _selectionBoxItem;

        public object? SelectionBoxItem
        {
            get => _selectionBoxItem;
            protected set => SetAndRaise(SelectionBoxItemProperty, ref _selectionBoxItem, value);
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            ShowInBox(SelectedItem);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == SelectedItemProperty) ShowInBox(change.NewValue);
            else if (change.Property == ItemTemplateProperty || change.Property == DisplayMemberBindingProperty) CoerceValue(SelectionBoxItemTemplateProperty);
        }

        private void ShowInBox(object? item)
        {
            if (item is ContentControl container) item = container.Content;
            if (item is Control control)
            {
                // A control is in the list: the box has a picture of it.
                if (VisualRoot is null) return;
                control.Measure(Size.Infinity);
                SelectionBoxItem = new Rectangle
                {
                    Width = control.DesiredSize.Width, Height = control.DesiredSize.Height,
                    Fill = new VisualBrush { Visual = control, Stretch = Stretch.None, AlignmentX = AlignmentX.Left },
                };
                return;
            }
            if (item != null && ItemTemplate is null && SelectionBoxItemTemplate is null && DisplayMemberBinding is { } member)
            {
                var text = new TextBlock { DataContext = item };
                text.Bind(TextBlock.TextProperty, member);
                SelectionBoxItem = text;
                return;
            }
            SelectionBoxItem = item;
        }
    }
}
