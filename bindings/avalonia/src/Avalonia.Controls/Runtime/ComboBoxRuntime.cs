#nullable enable
using System;
using Avalonia.Controls.Shapes;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.VisualTree;

namespace Avalonia.Controls
{
    /// <summary>What the box of a combo box shows of the selected item, for a template of .NET. FerroUI does this for its own.</summary>
    [global::FerroUI.Avalonia.Interop.FerroHears("IsDropDownOpen")]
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
            else if (change.Property == SelectionBoxItemTemplateProperty) ShowInBox(SelectedItem);
            else if (change.Property == IsDropDownOpenProperty) FollowDirection();
        }

        protected internal override void InvalidateMirrorTransform()
        {
            base.InvalidateMirrorTransform();
            FollowDirection();
        }

        /// <summary>The picture of a control has the direction of where the control is.</summary>
        private void FollowDirection()
        {
            if (_selectionBoxItem is Rectangle { Fill: VisualBrush { Visual: { } shown } } box) box.FlowDirection = shown.GetVisualParent()?.FlowDirection ?? FlowDirection.LeftToRight;
        }

        private void ShowInBox(object? item)
        {
            if (item is IContentControl container) item = container.Content;
            if (SelectionBoxItemTemplate is null && item is Control control)
            {
                // A control is in the list: the box has a picture of it.
                if (VisualRoot is null) return;
                control.Measure(Size.Infinity);
                SelectionBoxItem = new Rectangle
                {
                    Width = control.DesiredSize.Width, Height = control.DesiredSize.Height,
                    Fill = new VisualBrush { Visual = control, Stretch = Stretch.None, AlignmentX = AlignmentX.Left },
                };
                FollowDirection();
                return;
            }
            SelectionBoxItem = item;
        }
    }
}
