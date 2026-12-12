#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Collections.Specialized;
using System.Linq;
using Avalonia.Collections;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using Avalonia.VisualTree;

namespace Avalonia.Controls.Templates
{
    public static partial class TemplateExtensions
    {
        public static IEnumerable<Control> GetTemplateChildren(this TemplatedControl control)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            foreach (var v in GetTemplateDescendants(control))
            {
                if (v is Control c)
                    yield return c;
            }
        }

        public static IEnumerable<Visual> GetTemplateDescendants(this TemplatedControl control)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            var stack = new Stack<Visual>();
            PushChildren(control, stack);
            while (stack.Count > 0)
            {
                var current = stack.Pop();
                if (ReferenceEquals(current.TemplatedParent, control))
                {
                    yield return current;
                    PushChildren(current, stack);
                }
            }
        }

        private static void PushChildren(Visual visual, Stack<Visual> stack)
        {
            var vc = visual.VisualChildren;
            for (int i = vc.Count - 1; i >= 0; i--)
                stack.Push(vc[i]);
        }
    }
}

namespace Avalonia.Controls
{
    public static partial class ControlExtensions
    {
        public static void BringIntoView(this Control control)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            control.BringIntoView(new Rect(control.Bounds.Size));
        }

        public static void BringIntoView(this Control control, Rect rect)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            var args = new RequestBringIntoViewEventArgs
            {
                RoutedEvent = Control.RequestBringIntoViewEvent,
                TargetObject = control,
                TargetRect = rect,
                Source = control,
            };
            control.RaiseEvent(args);
        }
    }

    public partial class ColumnDefinition
    {
        internal double _actualWidth;
        public double ActualWidth => _actualWidth;
    }

    public partial class RowDefinition
    {
        internal double _actualHeight;
        public double ActualHeight => _actualHeight;
    }

    public partial class Grid
    {
        private readonly struct TrackSpec
        {
            public readonly GridLength Length;
            public readonly double Min;
            public readonly double Max;
            public TrackSpec(GridLength length, double min, double max)
            {
                Length = length;
                Min = double.IsNaN(min) || min < 0 ? 0 : min;
                Max = double.IsNaN(max) || max <= 0 ? double.PositiveInfinity : max;
                if (Max < Min) Max = Min;
            }
            public double Clamp(double v) => Math.Max(Min, Math.Min(Max, v));
        }

        private TrackSpec[] GetColSpecs()
        {
            var defs = _colDefs;
            if (defs == null || defs.Count == 0)
                return new[] { new TrackSpec(GridLength.Star, 0, double.PositiveInfinity) };
            var arr = new TrackSpec[defs.Count];
            for (int i = 0; i < defs.Count; i++)
                arr[i] = new TrackSpec(defs[i].Width, defs[i].MinWidth, defs[i].MaxWidth);
            return arr;
        }

        private TrackSpec[] GetRowSpecs()
        {
            var defs = _rowDefs;
            if (defs == null || defs.Count == 0)
                return new[] { new TrackSpec(GridLength.Star, 0, double.PositiveInfinity) };
            var arr = new TrackSpec[defs.Count];
            for (int i = 0; i < defs.Count; i++)
                arr[i] = new TrackSpec(defs[i].Height, defs[i].MinHeight, defs[i].MaxHeight);
            return arr;
        }

        private static double[] InitSizes(TrackSpec[] specs)
        {
            var sizes = new double[specs.Length];
            for (int i = 0; i < specs.Length; i++)
            {
                sizes[i] = specs[i].Length.GridUnitType == GridUnitType.Pixel
                    ? specs[i].Clamp(specs[i].Length.Value)
                    : specs[i].Min;
            }
            return sizes;
        }

        private static void DistributeStars(TrackSpec[] specs, double[] sizes, double totalAvailable, double spacing)
        {
            if (double.IsInfinity(totalAvailable))
                return;

            double totalSpacing = specs.Length > 1 ? spacing * (specs.Length - 1) : 0;
            double fixedUsed = totalSpacing;
            double totalStarWeight = 0;
            for (int i = 0; i < specs.Length; i++)
            {
                if (specs[i].Length.GridUnitType == GridUnitType.Star)
                    totalStarWeight += Math.Max(0, specs[i].Length.Value);
                else
                    fixedUsed += sizes[i];
            }
            if (totalStarWeight <= 0)
                return;

            double remaining = Math.Max(0, totalAvailable - fixedUsed);
            double unit = remaining / totalStarWeight;
            for (int i = 0; i < specs.Length; i++)
            {
                if (specs[i].Length.GridUnitType == GridUnitType.Star)
                    sizes[i] = specs[i].Clamp(unit * specs[i].Length.Value);
            }
        }

        private static bool HasUnit(TrackSpec[] specs, int start, int span, GridUnitType unit)
        {
            int end = Math.Min(specs.Length, start + span);
            for (int i = start; i < end; i++)
                if (specs[i].Length.GridUnitType == unit) return true;
            return false;
        }

        private static double SumSpan(double[] sizes, int start, int span, double spacing)
        {
            int end = Math.Min(sizes.Length, start + span);
            double sum = 0;
            for (int i = start; i < end; i++)
            {
                sum += sizes[i];
                if (i > start) sum += spacing;
            }
            return sum;
        }

        private static void ExpandTracks(TrackSpec[] specs, double[] sizes, int start, int span, double desired, double spacing, GridUnitType preferredUnit)
        {
            int end = Math.Min(specs.Length, start + span);
            double current = SumSpan(sizes, start, span, spacing);
            double deficit = desired - current;
            if (deficit <= 0) return;

            int count = 0;
            for (int i = start; i < end; i++)
                if (specs[i].Length.GridUnitType == preferredUnit) count++;
            if (count == 0)
            {
                for (int i = start; i < end; i++)
                {
                    if (specs[i].Length.GridUnitType != GridUnitType.Pixel)
                    {
                        double next = specs[i].Clamp(sizes[i] + deficit);
                        deficit -= (next - sizes[i]);
                        sizes[i] = next;
                        if (deficit <= 0) break;
                    }
                }
                return;
            }

            double share = deficit / count;
            for (int i = start; i < end; i++)
            {
                if (specs[i].Length.GridUnitType == preferredUnit)
                    sizes[i] = specs[i].Clamp(sizes[i] + share);
            }
        }

        private double[] _measuredColWidths = Array.Empty<double>();
        private double[] _measuredRowHeights = Array.Empty<double>();

        protected override Size MeasureOverride(Size constraint)
        {
            var colSpecs = GetColSpecs();
            var rowSpecs = GetRowSpecs();
            var colW = InitSizes(colSpecs);
            var rowH = InitSizes(rowSpecs);
            double colSpacing = ColumnSpacing;
            double rowSpacing = RowSpacing;
            var children = Children;

            // Pass 1: measure children that don't touch Star tracks (Pixel/Auto cells)
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                int col = Math.Clamp(GetColumn(c), 0, colSpecs.Length - 1);
                int row = Math.Clamp(GetRow(c), 0, rowSpecs.Length - 1);
                int colSpan = Math.Clamp(Math.Max(1, GetColumnSpan(c)), 1, colSpecs.Length - col);
                int rowSpan = Math.Clamp(Math.Max(1, GetRowSpan(c)), 1, rowSpecs.Length - row);

                bool starCol = HasUnit(colSpecs, col, colSpan, GridUnitType.Star);
                bool starRow = HasUnit(rowSpecs, row, rowSpan, GridUnitType.Star);
                if (starCol && starRow) continue;

                double availW = starCol
                    ? (double.IsInfinity(constraint.Width) ? double.PositiveInfinity : Math.Max(0, constraint.Width))
                    : (HasUnit(colSpecs, col, colSpan, GridUnitType.Auto) ? double.PositiveInfinity : SumSpan(colW, col, colSpan, colSpacing));
                double availH = starRow
                    ? (double.IsInfinity(constraint.Height) ? double.PositiveInfinity : Math.Max(0, constraint.Height))
                    : (HasUnit(rowSpecs, row, rowSpan, GridUnitType.Auto) ? double.PositiveInfinity : SumSpan(rowH, row, rowSpan, rowSpacing));

                c.Measure(new Size(availW, availH));
                if (!starCol && HasUnit(colSpecs, col, colSpan, GridUnitType.Auto))
                    ExpandTracks(colSpecs, colW, col, colSpan, c.DesiredSize.Width, colSpacing, GridUnitType.Auto);
                if (!starRow && HasUnit(rowSpecs, row, rowSpan, GridUnitType.Auto))
                    ExpandTracks(rowSpecs, rowH, row, rowSpan, c.DesiredSize.Height, rowSpacing, GridUnitType.Auto);
            }

            // Allocate Star sizes against finite constraint (after Auto sizes are known!)
            DistributeStars(colSpecs, colW, constraint.Width, colSpacing);
            DistributeStars(rowSpecs, rowH, constraint.Height, rowSpacing);

            // Pass 2: measure all children touching Star tracks with resolved Star dimensions
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                int col = Math.Clamp(GetColumn(c), 0, colSpecs.Length - 1);
                int row = Math.Clamp(GetRow(c), 0, rowSpecs.Length - 1);
                int colSpan = Math.Clamp(Math.Max(1, GetColumnSpan(c)), 1, colSpecs.Length - col);
                int rowSpan = Math.Clamp(Math.Max(1, GetRowSpan(c)), 1, rowSpecs.Length - row);

                bool starCol = HasUnit(colSpecs, col, colSpan, GridUnitType.Star);
                bool starRow = HasUnit(rowSpecs, row, rowSpan, GridUnitType.Star);
                if (!starCol && !starRow) continue;

                double availW = (starCol && double.IsInfinity(constraint.Width))
                    ? double.PositiveInfinity
                    : SumSpan(colW, col, colSpan, colSpacing);
                double availH = (starRow && double.IsInfinity(constraint.Height))
                    ? double.PositiveInfinity
                    : SumSpan(rowH, row, rowSpan, rowSpacing);

                c.Measure(new Size(availW, availH));

                if (starCol && double.IsInfinity(constraint.Width))
                    ExpandTracks(colSpecs, colW, col, colSpan, c.DesiredSize.Width, colSpacing, GridUnitType.Star);
                else if (!starCol && HasUnit(colSpecs, col, colSpan, GridUnitType.Auto))
                    ExpandTracks(colSpecs, colW, col, colSpan, c.DesiredSize.Width, colSpacing, GridUnitType.Auto);

                if (starRow && double.IsInfinity(constraint.Height))
                    ExpandTracks(rowSpecs, rowH, row, rowSpan, c.DesiredSize.Height, rowSpacing, GridUnitType.Star);
                else if (!starRow && HasUnit(rowSpecs, row, rowSpan, GridUnitType.Auto))
                    ExpandTracks(rowSpecs, rowH, row, rowSpan, c.DesiredSize.Height, rowSpacing, GridUnitType.Auto);
            }

            // Re-distribute stars in case an Auto track grew during pass 2
            DistributeStars(colSpecs, colW, constraint.Width, colSpacing);
            DistributeStars(rowSpecs, rowH, constraint.Height, rowSpacing);

            _measuredColWidths = colW;
            _measuredRowHeights = rowH;

            double totalW = SumSpan(colW, 0, colW.Length, colSpacing);
            double totalH = SumSpan(rowH, 0, rowH.Length, rowSpacing);
            return new Size(totalW, totalH);
        }

        protected override Size ArrangeOverride(Size arrangeSize)
        {
            var colSpecs = GetColSpecs();
            var rowSpecs = GetRowSpecs();
            var colW = _measuredColWidths.Length == colSpecs.Length ? (double[])_measuredColWidths.Clone() : InitSizes(colSpecs);
            var rowH = _measuredRowHeights.Length == rowSpecs.Length ? (double[])_measuredRowHeights.Clone() : InitSizes(rowSpecs);
            double colSpacing = ColumnSpacing;
            double rowSpacing = RowSpacing;

            DistributeStars(colSpecs, colW, arrangeSize.Width, colSpacing);
            DistributeStars(rowSpecs, rowH, arrangeSize.Height, rowSpacing);

            if (_colDefs != null)
            {
                for (int i = 0; i < _colDefs.Count && i < colW.Length; i++)
                    _colDefs[i]._actualWidth = colW[i];
            }
            if (_rowDefs != null)
            {
                for (int i = 0; i < _rowDefs.Count && i < rowH.Length; i++)
                    _rowDefs[i]._actualHeight = rowH[i];
            }

            var colOffsets = new double[colW.Length];
            for (int i = 1; i < colW.Length; i++)
                colOffsets[i] = colOffsets[i - 1] + colW[i - 1] + colSpacing;

            var rowOffsets = new double[rowH.Length];
            for (int i = 1; i < rowH.Length; i++)
                rowOffsets[i] = rowOffsets[i - 1] + rowH[i - 1] + rowSpacing;

            var children = Children;
            for (int i = 0; i < children.Count; i++)
            {
                var c = children[i];
                if (!c.IsVisible) continue;
                int col = Math.Clamp(GetColumn(c), 0, colW.Length - 1);
                int row = Math.Clamp(GetRow(c), 0, rowH.Length - 1);
                int colSpan = Math.Clamp(Math.Max(1, GetColumnSpan(c)), 1, colW.Length - col);
                int rowSpan = Math.Clamp(Math.Max(1, GetRowSpan(c)), 1, rowH.Length - row);

                double w = SumSpan(colW, col, colSpan, colSpacing);
                double h = SumSpan(rowH, row, rowSpan, rowSpacing);
                c.Arrange(new Rect(colOffsets[col], rowOffsets[row], w, h));
            }

            return arrangeSize;
        }
    }

    public partial class TextBlock
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            var pad = Padding;
            var innerAvail = availableSize.Deflate(pad);
            string? text = Text;
            if (string.IsNullOrEmpty(text) && _inlines != null && _inlines.Count > 0)
            {
                var sb = new System.Text.StringBuilder();
                foreach (var inl in _inlines)
                {
                    if (inl is Documents.Run run && !string.IsNullOrEmpty(run.Text))
                        sb.Append(run.Text);
                }
                text = sb.ToString();
            }

            if (string.IsNullOrEmpty(text))
                return new Size(0, 0).Inflate(pad);

            double fontSize = FontSize;
            if (double.IsNaN(fontSize) || fontSize <= 0) fontSize = 12.0;
            double lineHeight = LineHeight;
            if (double.IsNaN(lineHeight) || lineHeight <= 0) lineHeight = fontSize * 1.25;
            double charW = fontSize * 0.6 + Math.Max(0, LetterSpacing);

            var rawLines = text.Replace("\r\n", "\n").Split('\n');
            bool wrap = TextWrapping != TextWrapping.NoWrap && !double.IsInfinity(innerAvail.Width) && innerAvail.Width > 0;
            int maxLines = MaxLines > 0 ? MaxLines : int.MaxValue;

            double maxW = 0;
            int totalLines = 0;
            foreach (var raw in rawLines)
            {
                if (totalLines >= maxLines) break;
                double lineW = raw.Length * charW;
                if (wrap && lineW > innerAvail.Width && charW > 0)
                {
                    int charsPerLine = Math.Max(1, (int)Math.Floor(innerAvail.Width / charW));
                    int wrappedLines = Math.Max(1, (raw.Length + charsPerLine - 1) / charsPerLine);
                    int take = Math.Min(wrappedLines, maxLines - totalLines);
                    totalLines += take;
                    maxW = Math.Max(maxW, Math.Min(lineW, innerAvail.Width));
                }
                else
                {
                    totalLines++;
                    maxW = Math.Max(maxW, lineW);
                }
            }

            double totalH = Math.Max(1, totalLines) * lineHeight;
            if (totalLines > 1 && LineSpacing > 0 && !double.IsNaN(LineSpacing))
                totalH += (totalLines - 1) * LineSpacing;

            return new Size(maxW, totalH).Inflate(pad);
        }
    }

    public partial class Button
    {
        protected override bool IsEnabledCore => base.IsEnabledCore && (Command == null || Command.CanExecute(CommandParameter));

        private static readonly IControlTemplate s_defaultTemplate =
            new FuncControlTemplate<Button>((parent, scope) =>
            {
                var cp = new ContentPresenter
                {
                    Name = "PART_ContentPresenter",
                    [!ContentPresenter.ContentProperty] = new TemplateBinding(ContentProperty),
                    [!ContentPresenter.ContentTemplateProperty] = new TemplateBinding(ContentTemplateProperty),
                    [!ContentPresenter.CornerRadiusProperty] = new TemplateBinding(CornerRadiusProperty),
                    [!ContentPresenter.PaddingProperty] = new TemplateBinding(PaddingProperty),
                };
                scope.Register("PART_ContentPresenter", cp);
                return cp;
            });

        internal override IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;
    }

    public partial class MenuItem
    {
        protected override bool IsEnabledCore => base.IsEnabledCore && (Command == null || Command.CanExecute(CommandParameter));
    }

    public partial class SplitButton
    {
        protected override bool IsEnabledCore => base.IsEnabledCore && (Command == null || Command.CanExecute(CommandParameter));
    }

    public partial class NumericUpDown
    {
        private static readonly IControlTemplate s_defaultTemplate =
            new FuncControlTemplate<NumericUpDown>((parent, scope) =>
            {
                var textBox = new TextBox
                {
                    Name = "PART_TextBox",
                };
                scope.Register("PART_TextBox", textBox);

                var spinner = new ButtonSpinner
                {
                    Name = "PART_Spinner",
                    Content = textBox,
                    [!ButtonSpinner.ButtonSpinnerLocationProperty] = new TemplateBinding(ButtonSpinnerLocationProperty),
                    [!ButtonSpinner.ShowButtonSpinnerProperty] = new TemplateBinding(ShowButtonSpinnerProperty),
                    [!ButtonSpinner.AllowSpinProperty] = new TemplateBinding(AllowSpinProperty),
                    [!TemplatedControl.CornerRadiusProperty] = new TemplateBinding(CornerRadiusProperty),
                };
                scope.Register("PART_Spinner", spinner);
                return spinner;
            });

        internal override IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;
    }

    public partial class ButtonSpinner
    {
        private RepeatButton? _increaseButton;
        private RepeatButton? _decreaseButton;

        private static readonly IControlTemplate s_defaultTemplate =
            new FuncControlTemplate<ButtonSpinner>((parent, scope) =>
            {
                var grid = new Grid
                {
                    ColumnDefinitions = new ColumnDefinitions("*,Auto"),
                };
                var cp = new ContentPresenter
                {
                    Name = "PART_ContentPresenter",
                    [!ContentPresenter.ContentProperty] = new TemplateBinding(ContentProperty),
                    [!ContentPresenter.ContentTemplateProperty] = new TemplateBinding(ContentTemplateProperty),
                };
                scope.Register("PART_ContentPresenter", cp);

                var inc = new RepeatButton { Name = "PART_IncreaseButton" };
                var dec = new RepeatButton { Name = "PART_DecreaseButton" };
                scope.Register("PART_IncreaseButton", inc);
                scope.Register("PART_DecreaseButton", dec);

                var buttonsPanel = new StackPanel
                {
                    Orientation = Orientation.Horizontal,
                    Children = { inc, dec },
                };
                Grid.SetColumn(buttonsPanel, 1);

                grid.Children.Add(cp);
                grid.Children.Add(buttonsPanel);
                return grid;
            });

        internal override IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _increaseButton = e.NameScope.Find<RepeatButton>("PART_IncreaseButton");
            _decreaseButton = e.NameScope.Find<RepeatButton>("PART_DecreaseButton");
            UpdateButtonCorners();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == CornerRadiusProperty || change.Property == ButtonSpinnerLocationProperty)
                UpdateButtonCorners();
        }

        private void UpdateButtonCorners()
        {
            var cr = CornerRadius;
            if (ButtonSpinnerLocation == Location.Left)
            {
                if (_increaseButton != null)
                    _increaseButton.CornerRadius = new CornerRadius(cr.TopLeft, 0, 0, cr.BottomLeft);
                if (_decreaseButton != null)
                    _decreaseButton.CornerRadius = new CornerRadius(0);
            }
            else
            {
                if (_increaseButton != null)
                    _increaseButton.CornerRadius = new CornerRadius(0);
                if (_decreaseButton != null)
                    _decreaseButton.CornerRadius = new CornerRadius(0, cr.TopRight, cr.BottomRight, 0);
            }
        }
    }

    public partial class CommandBar
    {
        private Popup? _overflowPopup;
        private ItemsControl? _overflowPresenter;
        private ObservableCollection<ICommandBarElement> _overflowSource = new();
        private ObservableCollection<ICommandBarElement> _visiblePrimarySource = new();
        private ReadOnlyObservableCollection<ICommandBarElement>? _overflowReadOnly;
        private ReadOnlyObservableCollection<ICommandBarElement>? _visiblePrimaryReadOnly;

        public CommandBar()
        {
            PrimaryCommands = new AvaloniaList<ICommandBarElement>();
            SecondaryCommands = new AvaloniaList<ICommandBarElement>();
        }

        public ReadOnlyObservableCollection<ICommandBarElement> OverflowItems
            => _overflowReadOnly ??= new ReadOnlyObservableCollection<ICommandBarElement>(_overflowSource);

        public ReadOnlyObservableCollection<ICommandBarElement> VisiblePrimaryCommands
            => _visiblePrimaryReadOnly ??= new ReadOnlyObservableCollection<ICommandBarElement>(_visiblePrimarySource);

        private static readonly IControlTemplate s_defaultTemplate =
            new FuncControlTemplate<CommandBar>((parent, scope) =>
            {
                var root = new Grid
                {
                    ColumnDefinitions = new ColumnDefinitions("*,Auto"),
                };

                var primaryPresenter = new ItemsControl
                {
                    Name = "PART_PrimaryItemsControl",
                };
                scope.Register("PART_PrimaryItemsControl", primaryPresenter);

                var overflowButton = new Button
                {
                    Name = "PART_OverflowButton",
                };
                Grid.SetColumn(overflowButton, 1);
                scope.Register("PART_OverflowButton", overflowButton);

                var overflowPresenter = new CommandBarOverflowItemsControl(parent)
                {
                    Name = "PART_OverflowPresenter",
                };
                scope.Register("PART_OverflowPresenter", overflowPresenter);

                var scrollViewer = new ScrollViewer
                {
                    HorizontalScrollBarVisibility = ScrollBarVisibility.Disabled,
                    VerticalScrollBarVisibility = ScrollBarVisibility.Auto,
                    Content = overflowPresenter,
                };

                var popupBorder = new Border
                {
                    Child = scrollViewer,
                };

                var overflowPopup = new Popup
                {
                    Name = "PART_OverflowPopup",
                    PlacementTarget = parent,
                    Child = popupBorder,
                };
                scope.Register("PART_OverflowPopup", overflowPopup);

                root.Children.Add(primaryPresenter);
                root.Children.Add(overflowButton);
                root.Children.Add(overflowPopup);
                return root;
            });

        internal override IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            _overflowPopup = e.NameScope.Find<Popup>("PART_OverflowPopup");
            _overflowPresenter = e.NameScope.Find<ItemsControl>("PART_OverflowPresenter");
            SyncSecondaryCommands();
            if (_overflowPopup != null && IsOpen)
                _overflowPopup.IsOpen = true;
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsOpenProperty)
            {
                if (_overflowPopup != null)
                {
                    SyncSecondaryCommands();
                    _overflowPopup.IsOpen = IsOpen;
                }
                RaiseEvent(new RoutedEventArgs(IsOpen ? OpenedEvent : ClosedEvent, this));
            }
            else if (change.Property == SecondaryCommandsProperty)
            {
                SyncSecondaryCommands();
            }
        }

        private void SyncSecondaryCommands()
        {
            if (_overflowPresenter == null) return;
            var sec = SecondaryCommands;
            if (sec == null) return;
            if (_overflowPresenter.Items.Count == sec.Count)
            {
                bool same = true;
                for (int i = 0; i < sec.Count; i++)
                {
                    if (!ReferenceEquals(_overflowPresenter.Items[i], sec[i])) { same = false; break; }
                }
                if (same) return;
            }
            _overflowPresenter.Items.Clear();
            foreach (var item in sec)
            {
                item.IsInOverflow = true;
                _overflowPresenter.Items.Add(item);
            }
        }

        private sealed class CommandBarOverflowItemsControl : ItemsControl
        {
            private readonly CommandBar _owner;
            public CommandBarOverflowItemsControl(CommandBar owner) => _owner = owner;

            protected override void OnKeyDown(KeyEventArgs e)
            {
                base.OnKeyDown(e);
                if (e.Handled) return;
                var list = _owner.SecondaryCommands;
                if (list == null || list.Count == 0) return;

                Control? target = null;
                if (e.Key == Key.End)
                {
                    for (int i = list.Count - 1; i >= 0; i--)
                    {
                        if (list[i] is Control c && c.IsEffectivelyVisible && c.IsEffectivelyEnabled)
                        {
                            target = c;
                            break;
                        }
                    }
                }
                else if (e.Key == Key.Home)
                {
                    for (int i = 0; i < list.Count; i++)
                    {
                        if (list[i] is Control c && c.IsEffectivelyVisible && c.IsEffectivelyEnabled)
                        {
                            target = c;
                            break;
                        }
                    }
                }
                else if (e.Key == Key.Down || e.Key == Key.Up)
                {
                    int cur = -1;
                    for (int i = 0; i < list.Count; i++)
                    {
                        if (list[i] is Control c && c.IsFocused) { cur = i; break; }
                    }
                    int next = e.Key == Key.Down
                        ? (cur < 0 ? 0 : Math.Min(list.Count - 1, cur + 1))
                        : (cur < 0 ? list.Count - 1 : Math.Max(0, cur - 1));
                    if (list[next] is Control nc) target = nc;
                }

                if (target != null)
                {
                    target.Focus(NavigationMethod.Directional);
                    target.BringIntoView();
                    e.Handled = true;
                }
            }
        }
    }

    public partial class ItemsControl
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            if (VisualChildren.Count == 0)
                return default;

            double totalW = 0, totalH = 0;
            var childConstraint = new Size(availableSize.Width, double.PositiveInfinity);
            var vc = VisualChildren;
            for (int i = 0; i < vc.Count; i++)
            {
                if (vc[i] is Layoutable child)
                {
                    child.Measure(childConstraint);
                    if (!child.IsVisible) continue;
                    totalW = Math.Max(totalW, child.DesiredSize.Width);
                    totalH += child.DesiredSize.Height;
                }
            }
            return new Size(totalW, totalH);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            double y = 0;
            var vc = VisualChildren;
            for (int i = 0; i < vc.Count; i++)
            {
                if (vc[i] is Layoutable child)
                {
                    if (!child.IsVisible) continue;
                    double h = child.DesiredSize.Height;
                    child.Arrange(new Rect(0, y, Math.Max(finalSize.Width, child.DesiredSize.Width), h));
                    y += h;
                }
            }
            return finalSize;
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class ScrollBar
    {
        protected override Size MeasureOverride(Size availableSize)
        {
            if (!IsVisible)
                return default;

            if (this.TryFindResource("ScrollBarThickness", out var res) && res is double thickness && thickness > 0)
            {
                return Orientation == Orientation.Horizontal
                    ? new Size(0, thickness)
                    : new Size(thickness, 0);
            }
            return base.MeasureOverride(availableSize);
        }
    }
}

namespace Avalonia.Controls.Presenters
{
    public partial class ScrollContentPresenter
    {
        private Size _extent;
        private Size _viewport;
        private bool _syncingFromOwner;

        static ScrollContentPresenter()
        {
            Control.RequestBringIntoViewEvent.AddClassHandler<ScrollContentPresenter>((x, e) => x.OnRequestBringIntoView(e));
        }

        public ScrollContentPresenter()
        {
            ClipToBounds = true;
        }

        public Size Extent => _extent;
        public Size Viewport => _viewport;

        internal void SetExtentAndViewport(Size extent, Size viewport)
        {
            var oldExtent = _extent;
            var oldViewport = _viewport;
            if (oldExtent != extent)
            {
                _extent = extent;
                SetDirectStoreValue(ExtentProperty, extent);
                RaisePropertyChanged(ExtentProperty, oldExtent, extent);
            }
            if (oldViewport != viewport)
            {
                _viewport = viewport;
                SetDirectStoreValue(ViewportProperty, viewport);
                RaisePropertyChanged(ViewportProperty, oldViewport, viewport);
            }
            if (TemplatedParent is ScrollViewer sv)
                sv.SyncFromPresenter(extent, viewport, Offset);
        }

        internal void SetOffsetFromOwner(Vector offset)
        {
            if (_syncingFromOwner) return;
            _syncingFromOwner = true;
            try
            {
                var clamped = ClampOffset(offset);
                if (Offset != clamped)
                {
                    Offset = clamped;
                    InvalidateArrange();
                }
            }
            finally
            {
                _syncingFromOwner = false;
            }
        }

        private Vector ClampOffset(Vector offset)
        {
            double maxX = Math.Max(0, _extent.Width - _viewport.Width);
            double maxY = Math.Max(0, _extent.Height - _viewport.Height);
            double x = double.IsNaN(offset.X) ? 0 : Math.Clamp(offset.X, 0, maxX);
            double y = double.IsNaN(offset.Y) ? 0 : Math.Clamp(offset.Y, 0, maxY);
            return new Vector(x, y);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == OffsetProperty)
            {
                InvalidateArrange();
                if (!_syncingFromOwner && TemplatedParent is ScrollViewer sv)
                    sv.SyncOffsetFromPresenter(Offset);
            }
            else if (change.Property == CanHorizontallyScrollProperty || change.Property == CanVerticallyScrollProperty)
            {
                InvalidateMeasure();
            }
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            UpdateChild();
            var child = PresentedChild;
            if (child == null)
            {
                SetExtentAndViewport(default, new Size(
                    double.IsInfinity(availableSize.Width) ? 0 : availableSize.Width,
                    double.IsInfinity(availableSize.Height) ? 0 : availableSize.Height));
                return default;
            }

            if (TemplatedParent is ScrollViewer sv)
                sv.SyncScrollCapabilitiesToPresenter(this);

            var constraint = new Size(
                CanHorizontallyScroll ? double.PositiveInfinity : availableSize.Width,
                CanVerticallyScroll ? double.PositiveInfinity : availableSize.Height);

            child.Measure(constraint);

            var extent = child.DesiredSize;
            var viewport = new Size(
                double.IsInfinity(availableSize.Width) ? extent.Width : availableSize.Width,
                double.IsInfinity(availableSize.Height) ? extent.Height : availableSize.Height);

            SetExtentAndViewport(extent, viewport);

            return new Size(
                Math.Min(availableSize.Width, extent.Width),
                Math.Min(availableSize.Height, extent.Height));
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            var child = PresentedChild;
            if (child == null)
            {
                SetExtentAndViewport(default, finalSize);
                return finalSize;
            }

            var extent = child.DesiredSize;
            SetExtentAndViewport(extent, finalSize);

            var clamped = ClampOffset(Offset);
            if (clamped != Offset && !_syncingFromOwner)
            {
                _syncingFromOwner = true;
                try { Offset = clamped; }
                finally { _syncingFromOwner = false; }
                if (TemplatedParent is ScrollViewer sv)
                    sv.SyncOffsetFromPresenter(clamped);
            }

            double cw = CanHorizontallyScroll ? Math.Max(finalSize.Width, extent.Width) : finalSize.Width;
            double ch = CanVerticallyScroll ? Math.Max(finalSize.Height, extent.Height) : finalSize.Height;
            child.Arrange(new Rect(-clamped.X, -clamped.Y, cw, ch));
            return finalSize;
        }

        private void OnRequestBringIntoView(RequestBringIntoViewEventArgs e)
        {
            if (e.Handled || e.TargetObject == null) return;
            if (BringDescendantIntoView(e.TargetObject, e.TargetRect))
                e.Handled = true;
        }

        public bool BringDescendantIntoView(Visual target, Rect targetRect)
        {
            if (target == null || PresentedChild == null)
                return false;

            var pt = target.TranslatePoint(targetRect.Position, PresentedChild);
            if (pt == null)
                return false;

            var rectInContent = new Rect(pt.Value, targetRect.Size);
            var offset = Offset;
            double vpW = _viewport.Width > 0 ? _viewport.Width : Bounds.Width;
            double vpH = _viewport.Height > 0 ? _viewport.Height : Bounds.Height;

            double nextX = offset.X;
            double nextY = offset.Y;

            if (CanHorizontallyScroll && vpW > 0)
            {
                if (rectInContent.Right > nextX + vpW)
                    nextX = rectInContent.Right - vpW;
                if (rectInContent.Left < nextX)
                    nextX = rectInContent.Left;
            }

            if (CanVerticallyScroll && vpH > 0)
            {
                if (rectInContent.Bottom > nextY + vpH)
                    nextY = rectInContent.Bottom - vpH;
                if (rectInContent.Top < nextY)
                    nextY = rectInContent.Top;
            }

            var next = ClampOffset(new Vector(nextX, nextY));
            if (next != offset)
            {
                Offset = next;
                InvalidateArrange();
                if (Bounds.Width > 0 && Bounds.Height > 0)
                    ArrangeOverride(Bounds.Size);
                return true;
            }
            return false;
        }
    }
}
