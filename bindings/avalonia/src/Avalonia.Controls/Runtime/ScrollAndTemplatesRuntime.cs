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
                }
                PushChildren(current, stack);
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
            BringIntoViewCore(control, null);
        }

        public static void BringIntoView(this Control control, Rect rect)
        {
            if (control is null) throw new ArgumentNullException(nameof(control));
            BringIntoViewCore(control, rect);
        }

        private static ILayoutRoot? FindLayoutRoot(Control control)
        {
            if (control.VisualRoot is ILayoutRoot vr) return vr;
            for (Visual? cur = control; cur != null; cur = cur.VisualParent)
                if (cur is ILayoutRoot lr) return lr;
            for (StyledElement? cur = control; cur != null; cur = cur.Parent)
                if (cur is ILayoutRoot lr) return lr;
            return null;
        }

        private static void BringIntoViewCore(Control control, Rect? rect)
        {
            if (!control.IsEffectivelyVisible)
                return;

            var layoutRoot = FindLayoutRoot(control);
            if (layoutRoot != null && (!control.IsMeasureValid || !control.IsArrangeValid))
            {
                EventHandler? handler = null;
                handler = (_, _) =>
                {
                    layoutRoot.LayoutManager.LayoutUpdated -= handler;
                    if (!control.IsEffectivelyVisible)
                        return;
                    RaiseBringIntoView(control, rect ?? new Rect(control.Bounds.Size));
                };
                layoutRoot.LayoutManager.LayoutUpdated += handler;
                return;
            }

            RaiseBringIntoView(control, rect ?? new Rect(control.Bounds.Size));
        }

        private static void RaiseBringIntoView(Control control, Rect rect)
        {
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
                Max = double.IsNaN(max) || max < 0 ? double.PositiveInfinity : max;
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
            var locked = new bool[specs.Length];
            int openStars = 0;
            for (int i = 0; i < specs.Length; i++)
            {
                if (specs[i].Length.GridUnitType == GridUnitType.Star)
                {
                    if (specs[i].Length.Value <= 0)
                    {
                        sizes[i] = specs[i].Clamp(0);
                        fixedUsed += sizes[i];
                        locked[i] = true;
                    }
                    else
                    {
                        openStars++;
                    }
                }
                else
                {
                    fixedUsed += sizes[i];
                    locked[i] = true;
                }
            }
            if (openStars == 0)
                return;

            // Iterative redistribution: clamp any star track hitting Min/Max, lock it, and redistribute remaining space.
            while (openStars > 0)
            {
                double totalStarWeight = 0;
                for (int i = 0; i < specs.Length; i++)
                    if (!locked[i]) totalStarWeight += specs[i].Length.Value;
                if (totalStarWeight <= 0) break;

                double remaining = Math.Max(0, totalAvailable - fixedUsed);
                double unit = remaining / totalStarWeight;
                bool anyClamped = false;
                for (int i = 0; i < specs.Length; i++)
                {
                    if (locked[i]) continue;
                    double ideal = unit * specs[i].Length.Value;
                    double clamped = specs[i].Clamp(ideal);
                    if (clamped != ideal)
                    {
                        sizes[i] = clamped;
                        fixedUsed += clamped;
                        locked[i] = true;
                        openStars--;
                        anyClamped = true;
                    }
                }
                if (!anyClamped)
                {
                    for (int i = 0; i < specs.Length; i++)
                        if (!locked[i]) sizes[i] = specs[i].Clamp(unit * specs[i].Length.Value);
                    break;
                }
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
        public static readonly StyledProperty<IList<ICommandBarElement>> PrimaryCommandsProperty =
            AvaloniaProperty.Register<CommandBar, IList<ICommandBarElement>>(nameof(PrimaryCommands));

        public static readonly StyledProperty<IList<ICommandBarElement>> SecondaryCommandsProperty =
            AvaloniaProperty.Register<CommandBar, IList<ICommandBarElement>>(nameof(SecondaryCommands));

        public static readonly StyledProperty<object?> ContentProperty =
            ContentControl.ContentProperty.AddOwner<CommandBar>();

        public static readonly StyledProperty<CommandBarDefaultLabelPosition> DefaultLabelPositionProperty =
            AvaloniaProperty.Register<CommandBar, CommandBarDefaultLabelPosition>(
                nameof(DefaultLabelPosition),
                CommandBarDefaultLabelPosition.Bottom);

        public static readonly StyledProperty<bool> IsDynamicOverflowEnabledProperty =
            AvaloniaProperty.Register<CommandBar, bool>(nameof(IsDynamicOverflowEnabled));

        public static readonly StyledProperty<CommandBarOverflowButtonVisibility> OverflowButtonVisibilityProperty =
            AvaloniaProperty.Register<CommandBar, CommandBarOverflowButtonVisibility>(
                nameof(OverflowButtonVisibility),
                CommandBarOverflowButtonVisibility.Auto);

        public static readonly StyledProperty<bool> IsOpenProperty =
            AvaloniaProperty.Register<CommandBar, bool>(nameof(IsOpen));

        public static readonly StyledProperty<bool> IsStickyProperty =
            AvaloniaProperty.Register<CommandBar, bool>(nameof(IsSticky));

        public static readonly StyledProperty<double> ItemWidthBottomProperty =
            AvaloniaProperty.Register<CommandBar, double>(nameof(ItemWidthBottom), defaultValue: 70d);

        public static readonly StyledProperty<double> ItemWidthRightProperty =
            AvaloniaProperty.Register<CommandBar, double>(nameof(ItemWidthRight), defaultValue: 102d);

        public static readonly StyledProperty<double> ItemWidthCollapsedProperty =
            AvaloniaProperty.Register<CommandBar, double>(nameof(ItemWidthCollapsed), defaultValue: 42d);

        private bool _hasSecondaryCommands;
        public static readonly DirectProperty<CommandBar, bool> HasSecondaryCommandsProperty =
            AvaloniaProperty.RegisterDirect<CommandBar, bool>(
                nameof(HasSecondaryCommands),
                o => o._hasSecondaryCommands);

        private bool _isOverflowButtonVisible;
        public static readonly DirectProperty<CommandBar, bool> IsOverflowButtonVisibleProperty =
            AvaloniaProperty.RegisterDirect<CommandBar, bool>(
                nameof(IsOverflowButtonVisible),
                o => o._isOverflowButtonVisible);

        public static readonly RoutedEvent<RoutedEventArgs> OpeningEvent =
            RoutedEvent.Register<CommandBar, RoutedEventArgs>(nameof(Opening), RoutingStrategies.Bubble);

        public static readonly RoutedEvent<RoutedEventArgs> OpenedEvent =
            RoutedEvent.Register<CommandBar, RoutedEventArgs>(nameof(Opened), RoutingStrategies.Bubble);

        public static readonly RoutedEvent<RoutedEventArgs> ClosingEvent =
            RoutedEvent.Register<CommandBar, RoutedEventArgs>(nameof(Closing), RoutingStrategies.Bubble);

        public static readonly RoutedEvent<RoutedEventArgs> ClosedEvent =
            RoutedEvent.Register<CommandBar, RoutedEventArgs>(nameof(Closed), RoutingStrategies.Bubble);

        private Button? _overflowButton;
        private Popup? _overflowPopup;
        private ItemsControl? _overflowPresenter;
        private Control? _contentPresenter;

        private readonly ObservableCollection<ICommandBarElement> _visiblePrimaryCommands = new();
        private readonly ObservableCollection<ICommandBarElement> _overflowItems = new();
        private readonly CommandBarSeparator _overflowPrimarySecondarySeparator = new();
        private readonly List<IDisposable> _primaryCommandVisibilitySubscriptions = new();
        private readonly List<IDisposable> _secondaryCommandVisibilitySubscriptions = new();
        private bool _isDynamicUpdateInProgress;
        private bool _isOpeningOverflowPopup;
        private bool _hasDeferredDynamicOverflowUpdate;
        private double _constraintWidth = double.PositiveInfinity;
        private bool _openedViaKeyboard;

        public CommandBar()
        {
            VisiblePrimaryCommands = new ReadOnlyObservableCollection<ICommandBarElement>(_visiblePrimaryCommands);
            OverflowItems = new ReadOnlyObservableCollection<ICommandBarElement>(_overflowItems);

            var primaryCommands = new ObservableCollection<ICommandBarElement>();
            SetCurrentValue(PrimaryCommandsProperty, (IList<ICommandBarElement>)primaryCommands);

            var secondaryCommands = new ObservableCollection<ICommandBarElement>();
            SetCurrentValue(SecondaryCommandsProperty, (IList<ICommandBarElement>)secondaryCommands);

            RebuildCommandVisibilitySubscriptions(PrimaryCommands, _primaryCommandVisibilitySubscriptions);
            RebuildCommandVisibilitySubscriptions(SecondaryCommands, _secondaryCommandVisibilitySubscriptions);
            SizeChanged += CommandBar_SizeChanged;
        }

        public ReadOnlyObservableCollection<ICommandBarElement> VisiblePrimaryCommands { get; }
        public ReadOnlyObservableCollection<ICommandBarElement> OverflowItems { get; }

        [Avalonia.Metadata.Content]
        public IList<ICommandBarElement> PrimaryCommands
        {
            get
            {
                var value = GetValue(PrimaryCommandsProperty);
                if (value is null)
                {
                    var list = new ObservableCollection<ICommandBarElement>();
                    SetCurrentValue(PrimaryCommandsProperty, (IList<ICommandBarElement>)list);
                    return list;
                }
                return value;
            }
            set => SetValue(PrimaryCommandsProperty, value);
        }

        public IList<ICommandBarElement> SecondaryCommands
        {
            get
            {
                var value = GetValue(SecondaryCommandsProperty);
                if (value is null)
                {
                    var list = new ObservableCollection<ICommandBarElement>();
                    SetCurrentValue(SecondaryCommandsProperty, (IList<ICommandBarElement>)list);
                    return list;
                }
                return value;
            }
            set => SetValue(SecondaryCommandsProperty, value);
        }

        public object? Content
        {
            get => GetValue(ContentProperty);
            set => SetValue(ContentProperty, value);
        }

        public CommandBarDefaultLabelPosition DefaultLabelPosition
        {
            get => GetValue(DefaultLabelPositionProperty);
            set => SetValue(DefaultLabelPositionProperty, value);
        }

        public bool IsDynamicOverflowEnabled
        {
            get => GetValue(IsDynamicOverflowEnabledProperty);
            set => SetValue(IsDynamicOverflowEnabledProperty, value);
        }

        public CommandBarOverflowButtonVisibility OverflowButtonVisibility
        {
            get => GetValue(OverflowButtonVisibilityProperty);
            set => SetValue(OverflowButtonVisibilityProperty, value);
        }

        public bool IsOpen
        {
            get => GetValue(IsOpenProperty);
            set => SetValue(IsOpenProperty, value);
        }

        public bool IsSticky
        {
            get => GetValue(IsStickyProperty);
            set => SetValue(IsStickyProperty, value);
        }

        public double ItemWidthBottom
        {
            get => GetValue(ItemWidthBottomProperty);
            set => SetValue(ItemWidthBottomProperty, value);
        }

        public double ItemWidthRight
        {
            get => GetValue(ItemWidthRightProperty);
            set => SetValue(ItemWidthRightProperty, value);
        }

        public double ItemWidthCollapsed
        {
            get => GetValue(ItemWidthCollapsedProperty);
            set => SetValue(ItemWidthCollapsedProperty, value);
        }

        public bool HasSecondaryCommands
        {
            get => _hasSecondaryCommands;
            private set => SetAndRaise(HasSecondaryCommandsProperty, ref _hasSecondaryCommands, value);
        }

        public bool IsOverflowButtonVisible
        {
            get => _isOverflowButtonVisible;
            private set => SetAndRaise(IsOverflowButtonVisibleProperty, ref _isOverflowButtonVisible, value);
        }

        public event EventHandler<RoutedEventArgs>? Opening
        {
            add => AddHandler(OpeningEvent, value);
            remove => RemoveHandler(OpeningEvent, value);
        }

        public event EventHandler<RoutedEventArgs>? Opened
        {
            add => AddHandler(OpenedEvent, value);
            remove => RemoveHandler(OpenedEvent, value);
        }

        public event EventHandler<RoutedEventArgs>? Closing
        {
            add => AddHandler(ClosingEvent, value);
            remove => RemoveHandler(ClosingEvent, value);
        }

        public event EventHandler<RoutedEventArgs>? Closed
        {
            add => AddHandler(ClosedEvent, value);
            remove => RemoveHandler(ClosedEvent, value);
        }

        internal override bool ShouldBridgeNativeEvent(RoutedEvent routedEvent)
            => routedEvent != OpeningEvent
                && routedEvent != OpenedEvent
                && routedEvent != ClosingEvent
                && routedEvent != ClosedEvent;

        private static readonly IControlTemplate s_defaultTemplate =
            new FuncControlTemplate<CommandBar>((parent, scope) =>
            {
                var root = new Grid
                {
                    ColumnDefinitions = new ColumnDefinitions("Auto,*,Auto"),
                };

                var contentPresenter = new ContentPresenter
                {
                    Name = "PART_ContentPresenter",
                };
                contentPresenter[!ContentPresenter.ContentProperty] = parent[!ContentProperty];
                Grid.SetColumn(contentPresenter, 0);
                scope.Register("PART_ContentPresenter", contentPresenter);

                var primaryPresenter = new ItemsControl
                {
                    Name = "PART_PrimaryItemsControl",
                    ItemsSource = parent.VisiblePrimaryCommands,
                    ItemsPanel = new FuncTemplate<Panel?>(() => new StackPanel { Orientation = Orientation.Horizontal }),
                };
                Grid.SetColumn(primaryPresenter, 1);
                scope.Register("PART_PrimaryItemsControl", primaryPresenter);

                var overflowButton = new Button
                {
                    Name = "PART_OverflowButton",
                };
                overflowButton[!IsVisibleProperty] = parent[!IsOverflowButtonVisibleProperty];
                Grid.SetColumn(overflowButton, 2);
                scope.Register("PART_OverflowButton", overflowButton);

                var overflowPresenter = new ItemsControl
                {
                    Name = "PART_OverflowPresenter",
                    ItemsSource = parent.OverflowItems,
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

                root.Children.Add(contentPresenter);
                root.Children.Add(primaryPresenter);
                root.Children.Add(overflowButton);
                root.Children.Add(overflowPopup);
                return root;
            });

        internal override IControlTemplate? GetDefaultControlTemplate() => s_defaultTemplate;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);

            if (_overflowButton != null)
            {
                _overflowButton.Click -= OnOverflowButtonClick;
                _overflowButton.GotFocus -= OnOverflowButtonGotFocus;
                _overflowButton.RemoveHandler(InputElement.KeyDownEvent, OnOverflowButtonKeyDown);
                _overflowButton.RemoveHandler(InputElement.PointerPressedEvent, OnOverflowButtonPointerPressed);
            }
            if (_overflowPresenter != null)
                _overflowPresenter.KeyDown -= OnOverflowPresenterKeyDown;
            if (_overflowPopup != null)
                _overflowPopup.Opened -= OnOverflowPopupOpened;

            _overflowButton = e.NameScope.Find<Button>("PART_OverflowButton");
            _overflowPopup = e.NameScope.Find<Popup>("PART_OverflowPopup");
            _overflowPresenter = e.NameScope.Find<ItemsControl>("PART_OverflowPresenter");
            _contentPresenter = e.NameScope.Find<Control>("PART_ContentPresenter");

            if (_overflowButton != null)
            {
                _overflowButton.Click += OnOverflowButtonClick;
                _overflowButton.GotFocus += OnOverflowButtonGotFocus;
                _overflowButton.AddHandler(InputElement.KeyDownEvent, OnOverflowButtonKeyDown, handledEventsToo: true);
                _overflowButton.AddHandler(InputElement.PointerPressedEvent, OnOverflowButtonPointerPressed, handledEventsToo: true);
            }
            if (_overflowPresenter != null)
                _overflowPresenter.KeyDown += OnOverflowPresenterKeyDown;
            if (_overflowPopup != null)
                _overflowPopup.Opened += OnOverflowPopupOpened;

            ApplyLabelPositionToChildren();
            UpdateOverflowButtonVisibility();
            UpdateStickyBehavior();
            RequestDynamicOverflowUpdate();

            if (_overflowPopup != null && IsOpen)
                _overflowPopup.IsOpen = true;
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            RebuildCommandVisibilitySubscriptions(PrimaryCommands, _primaryCommandVisibilitySubscriptions);
            RebuildCommandVisibilitySubscriptions(SecondaryCommands, _secondaryCommandVisibilitySubscriptions);
            RequestDynamicOverflowUpdate();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            ClearDisposables(_primaryCommandVisibilitySubscriptions);
            ClearDisposables(_secondaryCommandVisibilitySubscriptions);
            base.OnDetachedFromVisualTree(e);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);

            if (change.Property == IsOpenProperty)
            {
                var isOpen = change.GetNewValue<bool>();
                if (isOpen)
                {
                    RaiseEvent(new RoutedEventArgs(OpeningEvent));
                    if (_overflowPopup != null)
                    {
                        try
                        {
                            _isOpeningOverflowPopup = true;
                            _overflowPopup.IsOpen = true;
                        }
                        finally
                        {
                            _isOpeningOverflowPopup = false;
                        }
                        ApplyDeferredDynamicOverflowUpdate();
                    }
                    RaiseEvent(new RoutedEventArgs(OpenedEvent));
                }
                else
                {
                    RaiseEvent(new RoutedEventArgs(ClosingEvent));
                    if (_overflowPopup != null)
                        _overflowPopup.IsOpen = false;
                    RaiseEvent(new RoutedEventArgs(ClosedEvent));
                }
            }
            else if (change.Property == DefaultLabelPositionProperty)
            {
                ApplyLabelPositionToChildren();
                if (IsDynamicOverflowEnabled)
                    RequestDynamicOverflowUpdate();
            }
            else if (change.Property == OverflowButtonVisibilityProperty)
            {
                UpdateOverflowButtonVisibility();
            }
            else if (change.Property == IsStickyProperty)
            {
                UpdateStickyBehavior();
            }
            else if (change.Property == IsDynamicOverflowEnabledProperty ||
                     change.Property == ItemWidthBottomProperty ||
                     change.Property == ItemWidthRightProperty ||
                     change.Property == ItemWidthCollapsedProperty ||
                     change.Property == PaddingProperty)
            {
                RequestDynamicOverflowUpdate();
            }
            else if (change.Property == PrimaryCommandsProperty)
            {
                if (change.OldValue is INotifyCollectionChanged oldPrimary)
                    oldPrimary.CollectionChanged -= OnPrimaryCommandsChanged;
                if (change.NewValue is INotifyCollectionChanged newPrimary)
                    newPrimary.CollectionChanged += OnPrimaryCommandsChanged;
                RebuildCommandVisibilitySubscriptions(PrimaryCommands, _primaryCommandVisibilitySubscriptions);
                ApplyLabelPositionToChildren();
                RequestDynamicOverflowUpdate();
            }
            else if (change.Property == SecondaryCommandsProperty)
            {
                if (change.OldValue is INotifyCollectionChanged oldSecondary)
                    oldSecondary.CollectionChanged -= OnSecondaryCommandsChanged;
                if (change.NewValue is INotifyCollectionChanged newSecondary)
                    newSecondary.CollectionChanged += OnSecondaryCommandsChanged;
                RebuildCommandVisibilitySubscriptions(SecondaryCommands, _secondaryCommandVisibilitySubscriptions);
                RequestDynamicOverflowUpdate();
            }
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            var newConstraint = double.IsFinite(availableSize.Width)
                ? availableSize.Width
                : double.PositiveInfinity;

            if (newConstraint != _constraintWidth)
            {
                _constraintWidth = newConstraint;
                RequestDynamicOverflowUpdate();
            }

            return base.MeasureOverride(availableSize);
        }

        private void CommandBar_SizeChanged(object? sender, SizeChangedEventArgs e)
            => RequestDynamicOverflowUpdate();

        private void OnOverflowButtonClick(object? sender, RoutedEventArgs e)
            => SetCurrentValue(IsOpenProperty, !IsOpen);

        private void OnOverflowButtonGotFocus(object? sender, FocusChangedEventArgs e)
        {
            _openedViaKeyboard = e.NavigationMethod is NavigationMethod.Directional or NavigationMethod.Tab;
        }

        private void OnOverflowButtonKeyDown(object? sender, KeyEventArgs e)
        {
            if (e.Key is Key.Enter or Key.Space)
                _openedViaKeyboard = true;
        }

        private void OnOverflowButtonPointerPressed(object? sender, PointerPressedEventArgs e)
        {
            _openedViaKeyboard = false;
        }

        private void OnOverflowPresenterKeyDown(object? sender, KeyEventArgs e)
        {
            switch (e.Key)
            {
                case Key.Up:
                    NavigateOverflow(forward: false);
                    e.Handled = true;
                    break;
                case Key.Down:
                    NavigateOverflow(forward: true);
                    e.Handled = true;
                    break;
                case Key.Home:
                    FocusOverflowItem(first: true);
                    e.Handled = true;
                    break;
                case Key.End:
                    FocusOverflowItem(first: false);
                    e.Handled = true;
                    break;
                case Key.Escape:
                    SetCurrentValue(IsOpenProperty, false);
                    _overflowButton?.Focus(NavigationMethod.Unspecified);
                    e.Handled = true;
                    break;
            }
        }

        private void OnOverflowPopupOpened(object? sender, EventArgs e)
        {
            var method = _openedViaKeyboard
                ? NavigationMethod.Directional
                : NavigationMethod.Pointer;

            Threading.Dispatcher.UIThread.Post(() =>
            {
                if (IsOpen)
                    FocusOverflowItem(first: true, method);
            }, Threading.DispatcherPriority.Loaded);
        }

        private void NavigateOverflow(bool forward)
        {
            var items = GetFocusableOverflowItems();
            if (items.Count == 0)
                return;

            int current = -1;
            for (int i = 0; i < items.Count; i++)
            {
                if (items[i].IsFocused || items[i].IsKeyboardFocusWithin)
                {
                    current = i;
                    break;
                }
            }

            int next = current < 0
                ? (forward ? 0 : items.Count - 1)
                : (forward ? (current + 1) % items.Count : (current - 1 + items.Count) % items.Count);

            items[next].Focus(NavigationMethod.Directional);
            items[next].BringIntoView();
        }

        private void FocusOverflowItem(bool first, NavigationMethod method = NavigationMethod.Directional)
        {
            var items = GetFocusableOverflowItems();
            if (items.Count > 0)
            {
                var target = items[first ? 0 : items.Count - 1];
                target.Focus(method);
                target.BringIntoView();
            }
        }

        private List<Control> GetFocusableOverflowItems()
        {
            var result = new List<Control>();
            foreach (var item in _overflowItems)
            {
                if (item is Control { IsEnabled: true, IsVisible: true, Focusable: true } control && item is not CommandBarSeparator)
                    result.Add(control);
            }
            return result;
        }

        private void OnPrimaryCommandsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.NewItems != null)
            {
                foreach (var item in e.NewItems)
                {
                    if (item is ICommandBarElement element)
                        ApplyLabelPositionToElement(element);
                }
            }
            RebuildCommandVisibilitySubscriptions(PrimaryCommands, _primaryCommandVisibilitySubscriptions);
            RequestDynamicOverflowUpdate();
        }

        private void OnSecondaryCommandsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            RebuildCommandVisibilitySubscriptions(SecondaryCommands, _secondaryCommandVisibilitySubscriptions);
            RequestDynamicOverflowUpdate();
        }

        private void RequestDynamicOverflowUpdate()
        {
            _hasDeferredDynamicOverflowUpdate = true;
            ApplyDeferredDynamicOverflowUpdate();
        }

        private void ApplyDeferredDynamicOverflowUpdate()
        {
            if (_isOpeningOverflowPopup || _isDynamicUpdateInProgress)
                return;

            const int maxPasses = 3;
            for (var pass = 0; pass < maxPasses && _hasDeferredDynamicOverflowUpdate; pass++)
            {
                _hasDeferredDynamicOverflowUpdate = false;
                UpdateDynamicOverflow();
            }

            _hasDeferredDynamicOverflowUpdate = false;
        }

        private void UpdateDynamicOverflow()
        {
            if (PrimaryCommands == null || SecondaryCommands == null)
                return;
            _isDynamicUpdateInProgress = true;

            try
            {
                var visiblePrimaryCommands = new List<ICommandBarElement>(PrimaryCommands.Count);
                var overflowedPrimaryCommands = new List<ICommandBarElement>();
                var overflowItems = new List<ICommandBarElement>(PrimaryCommands.Count + SecondaryCommands.Count + 1);

                var availableWidth = double.IsFinite(_constraintWidth) ? _constraintWidth : Bounds.Width;

                if (!IsDynamicOverflowEnabled || availableWidth <= 0)
                {
                    foreach (var item in PrimaryCommands)
                    {
                        SetOverflowMode(item, false);
                        visiblePrimaryCommands.Add(item);
                    }
                }
                else
                {
                    var contentWidth = _contentPresenter?.DesiredSize.Width ?? 0;

                    if (availableWidth < 50)
                    {
                        foreach (var item in PrimaryCommands)
                        {
                            SetOverflowMode(item, false);
                            visiblePrimaryCommands.Add(item);
                        }
                    }
                    else
                    {
                        var itemWidth = DefaultLabelPosition switch
                        {
                            CommandBarDefaultLabelPosition.Right => ItemWidthRight,
                            CommandBarDefaultLabelPosition.Collapsed => ItemWidthCollapsed,
                            _ => ItemWidthBottom
                        };

                        int primaryNonSepCount = 0;
                        foreach (var item in PrimaryCommands)
                            if (item is not CommandBarSeparator && IsCommandVisible(item))
                                primaryNonSepCount++;

                        const double overflowButtonWidth = 48;
                        var paddingH = Padding.Left + Padding.Right;
                        var baseAvailable = availableWidth - contentWidth - paddingH;
                        bool allFitWithoutButton = SecondaryCommands.Count == 0
                            && baseAvailable + 2 >= primaryNonSepCount * itemWidth;

                        int maxItems;
                        if (allFitWithoutButton)
                        {
                            maxItems = primaryNonSepCount;
                        }
                        else
                        {
                            var availableForItems = baseAvailable - overflowButtonWidth;
                            maxItems = itemWidth > 0 ? Math.Max(0, (int)(availableForItems / itemWidth)) : primaryNonSepCount;
                            if (maxItems == 0 && PrimaryCommands.Count > 0 && availableForItems > 32)
                                maxItems = 1;
                        }

                        var prioritized = new List<(int Index, int Order)>(PrimaryCommands.Count);
                        for (var i = 0; i < PrimaryCommands.Count; i++)
                        {
                            if (IsCommandVisible(PrimaryCommands[i]))
                                prioritized.Add((i, GetDynamicOverflowOrder(PrimaryCommands[i])));
                        }

                        prioritized.Sort((a, b) => a.Order != b.Order
                            ? a.Order.CompareTo(b.Order)
                            : a.Index.CompareTo(b.Index));

                        var visibleIndices = new HashSet<int>();
                        int nonSeparatorCount = 0;
                        for (var i = 0; i < prioritized.Count; i++)
                        {
                            var idx = prioritized[i].Index;
                            if (PrimaryCommands[idx] is CommandBarSeparator)
                                visibleIndices.Add(idx);
                            else if (nonSeparatorCount < maxItems)
                            {
                                visibleIndices.Add(idx);
                                nonSeparatorCount++;
                            }
                        }

                        if (nonSeparatorCount == 0)
                            visibleIndices.Clear();

                        TrimOrphanedSeparatorsFromVisibleCommands(PrimaryCommands, visibleIndices);

                        for (var i = 0; i < PrimaryCommands.Count; i++)
                        {
                            if (!IsCommandVisible(PrimaryCommands[i]))
                            {
                                visiblePrimaryCommands.Add(PrimaryCommands[i]);
                            }
                            else if (visibleIndices.Contains(i))
                            {
                                SetOverflowMode(PrimaryCommands[i], false);
                                visiblePrimaryCommands.Add(PrimaryCommands[i]);
                            }
                            else if (PrimaryCommands[i] is CommandBarSeparator)
                            {
                                SetOverflowMode(PrimaryCommands[i], false);
                            }
                            else
                            {
                                SetOverflowMode(PrimaryCommands[i], true);
                                overflowedPrimaryCommands.Add(PrimaryCommands[i]);
                            }
                        }
                    }
                }

                BuildOverflowItems(overflowedPrimaryCommands, overflowItems);
                ApplyCommandCollections(visiblePrimaryCommands, overflowItems);
                HasSecondaryCommands = overflowItems.Count > 0;
                UpdateOverflowButtonVisibility();
            }
            finally
            {
                _isDynamicUpdateInProgress = false;
            }
        }

        private void SetOverflowMode(ICommandBarElement element, bool inOverflow)
        {
            element.IsInOverflow = inOverflow;
            ApplyLabelPositionToElement(element);
        }

        private static int GetDynamicOverflowOrder(ICommandBarElement element) => element switch
        {
            CommandBarButton b => b.DynamicOverflowOrder,
            CommandBarToggleButton t => t.DynamicOverflowOrder,
            _ => 0
        };

        private void ApplyLabelPositionToChildren()
        {
            if (PrimaryCommands != null)
                foreach (var cmd in PrimaryCommands)
                    ApplyLabelPositionToElement(cmd);
            if (SecondaryCommands != null)
                foreach (var cmd in SecondaryCommands)
                    ApplyLabelPositionToElement(cmd);

            ApplyLabelPositionToElement(_overflowPrimarySecondarySeparator);
        }

        private void ApplyLabelPositionToElement(ICommandBarElement element)
        {
            var labelPosition = element.IsInOverflow
                ? CommandBarDefaultLabelPosition.Right
                : DefaultLabelPosition;

            element.IsCompact = labelPosition == CommandBarDefaultLabelPosition.Collapsed;

            if (element is CommandBarButton abb)
                abb.LabelPosition = labelPosition;
            else if (element is CommandBarToggleButton atb)
                atb.LabelPosition = labelPosition;
        }

        private void UpdateStickyBehavior()
        {
            if (_overflowPopup != null)
                _overflowPopup.IsLightDismissEnabled = !IsSticky;
        }

        private void UpdateOverflowButtonVisibility()
        {
            IsOverflowButtonVisible = OverflowButtonVisibility switch
            {
                CommandBarOverflowButtonVisibility.Visible => true,
                CommandBarOverflowButtonVisibility.Collapsed => false,
                _ => HasSecondaryCommands
            };
        }

        private void BuildOverflowItems(IReadOnlyList<ICommandBarElement> overflowedPrimaryCommands, ICollection<ICommandBarElement> overflowItems)
        {
            for (var i = 0; i < overflowedPrimaryCommands.Count; i++)
                overflowItems.Add(overflowedPrimaryCommands[i]);

            if (overflowedPrimaryCommands.Count > 0 && HasVisibleElements(SecondaryCommands))
            {
                SetOverflowMode(_overflowPrimarySecondarySeparator, true);
                overflowItems.Add(_overflowPrimarySecondarySeparator);
            }
            else
            {
                SetOverflowMode(_overflowPrimarySecondarySeparator, false);
            }

            foreach (var item in SecondaryCommands)
            {
                SetOverflowMode(item, true);
                overflowItems.Add(item);
            }
        }

        private void ApplyCommandCollections(IReadOnlyList<ICommandBarElement> visiblePrimaryCommands, IReadOnlyList<ICommandBarElement> overflowItems)
        {
            RemoveMissingCommands(_visiblePrimaryCommands, visiblePrimaryCommands);
            RemoveMissingCommands(_overflowItems, overflowItems);
            ArrangeCommands(_visiblePrimaryCommands, visiblePrimaryCommands);
            ArrangeCommands(_overflowItems, overflowItems);
        }

        private static void RemoveMissingCommands(ObservableCollection<ICommandBarElement> commands, IReadOnlyList<ICommandBarElement> target)
        {
            for (var i = commands.Count - 1; i >= 0; i--)
            {
                if (IndexOfCommand(target, commands[i], 0) < 0)
                    commands.RemoveAt(i);
            }
        }

        private static void ArrangeCommands(ObservableCollection<ICommandBarElement> commands, IReadOnlyList<ICommandBarElement> target)
        {
            for (var i = 0; i < target.Count; i++)
            {
                if (i < commands.Count && ReferenceEquals(commands[i], target[i]))
                    continue;

                var index = IndexOfCommand(commands, target[i], i + 1);
                if (index >= 0)
                    commands.Move(index, i);
                else
                    commands.Insert(i, target[i]);
            }
        }

        private static int IndexOfCommand(IReadOnlyList<ICommandBarElement> commands, ICommandBarElement command, int startIndex)
        {
            for (var i = startIndex; i < commands.Count; i++)
            {
                if (ReferenceEquals(commands[i], command))
                    return i;
            }
            return -1;
        }

        private static void ClearDisposables(List<IDisposable> subscriptions)
        {
            for (int i = 0; i < subscriptions.Count; i++)
                subscriptions[i].Dispose();
            subscriptions.Clear();
        }

        private void RebuildCommandVisibilitySubscriptions(IList<ICommandBarElement>? commands, List<IDisposable> subscriptions)
        {
            ClearDisposables(subscriptions);

            if (commands is null)
                return;

            for (var i = 0; i < commands.Count; i++)
            {
                if (commands[i] is Visual visual)
                {
                    bool isInitialValue = true;
                    subscriptions.Add(visual.GetObservable(Visual.IsVisibleProperty)
                        .Subscribe(new SimpleObserver<bool>(_ =>
                        {
                            if (isInitialValue)
                            {
                                isInitialValue = false;
                                return;
                            }
                            RequestDynamicOverflowUpdate();
                        })));
                }
            }
        }

        private sealed class SimpleObserver<T> : IObserver<T>
        {
            private readonly Action<T> _onNext;
            public SimpleObserver(Action<T> onNext) => _onNext = onNext;
            public void OnCompleted() { }
            public void OnError(Exception error) { }
            public void OnNext(T value) => _onNext(value);
        }

        private static bool IsCommandVisible(ICommandBarElement command) => command is not Visual visual || visual.IsVisible;

        private static bool HasVisibleElements(IList<ICommandBarElement> commands)
        {
            for (var i = 0; i < commands.Count; i++)
            {
                if (commands[i] is Visual visual && visual.IsVisible)
                    return true;
            }
            return false;
        }

        private static void TrimOrphanedSeparatorsFromVisibleCommands(
            IList<ICommandBarElement> commands, HashSet<int> visibleIndices)
        {
            var toRemove = new List<int>();
            for (var i = 0; i < commands.Count; i++)
            {
                if (!visibleIndices.Contains(i) || commands[i] is not CommandBarSeparator)
                    continue;

                bool hasNonSeparatorBefore = FindNonSeparatorInVisibleCommands(
                    commands, visibleIndices, forward: false, startIndex: i - 1, out _);
                bool hasNonSeparatorAfter = FindNonSeparatorInVisibleCommands(
                    commands, visibleIndices, forward: true, startIndex: i + 1, out _);

                if (!hasNonSeparatorBefore || !hasNonSeparatorAfter)
                    toRemove.Add(i);
            }

            foreach (var idx in toRemove)
                visibleIndices.Remove(idx);

            bool previousWasSeparator = false;
            for (var i = 0; i < commands.Count; i++)
            {
                if (!visibleIndices.Contains(i))
                    continue;

                if (commands[i] is CommandBarSeparator)
                {
                    if (previousWasSeparator)
                        visibleIndices.Remove(i);
                    else
                        previousWasSeparator = true;
                }
                else
                {
                    previousWasSeparator = false;
                }
            }
        }

        private static bool FindNonSeparatorInVisibleCommands(
            IList<ICommandBarElement> commands, HashSet<int> visibleIndices,
            bool forward, int startIndex, out int foundIndex)
        {
            foundIndex = -1;
            var i = startIndex;
            while (forward ? i < commands.Count : i >= 0)
            {
                if (visibleIndices.Contains(i) && commands[i] is not CommandBarSeparator)
                {
                    foundIndex = i;
                    return true;
                }
                i += forward ? 1 : -1;
            }
            return false;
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
        private bool _syncingLogical;
        private ILogicalScrollable? _logicalScrollable;
        private bool _wasLogicalScrollEnabled;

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

        private bool IsLogicalScrollActive => _logicalScrollable is { IsLogicalScrollEnabled: true };

        private void AttachLogicalScrollable(Control? child)
        {
            var next = child as ILogicalScrollable;
            if (ReferenceEquals(_logicalScrollable, next))
                return;

            if (_logicalScrollable != null)
            {
                _logicalScrollable.ScrollInvalidated -= OnLogicalScrollInvalidated;
                _logicalScrollable = null;
            }

            if (next != null)
            {
                _logicalScrollable = next;
                _logicalScrollable.ScrollInvalidated += OnLogicalScrollInvalidated;
                _logicalScrollable.CanHorizontallyScroll = CanHorizontallyScroll;
                _logicalScrollable.CanVerticallyScroll = CanVerticallyScroll;
                _wasLogicalScrollEnabled = _logicalScrollable.IsLogicalScrollEnabled;
                if (_wasLogicalScrollEnabled)
                {
                    SyncFromLogicalScrollable(_logicalScrollable);
                }
                else
                {
                    ResetOffsetSilently();
                }
            }
            else
            {
                if (_wasLogicalScrollEnabled)
                {
                    _wasLogicalScrollEnabled = false;
                    ResetOffsetSilently();
                }
            }
        }

        private void ResetOffsetSilently()
        {
            if (Offset != default)
            {
                _syncingLogical = true;
                try { Offset = default; }
                finally { _syncingLogical = false; }
                if (TemplatedParent is ScrollViewer sv)
                    sv.SyncOffsetFromPresenter(default);
            }
        }

        private void OnLogicalScrollInvalidated(object? sender, EventArgs e)
        {
            var ls = _logicalScrollable;
            if (ls == null) return;
            bool enabled = ls.IsLogicalScrollEnabled;
            if (enabled)
            {
                _wasLogicalScrollEnabled = true;
                SyncFromLogicalScrollable(ls);
            }
            else if (_wasLogicalScrollEnabled)
            {
                _wasLogicalScrollEnabled = false;
                ResetOffsetSilently();
            }
            InvalidateMeasure();
            InvalidateArrange();
        }

        private void SyncFromLogicalScrollable(ILogicalScrollable ls)
        {
            _syncingLogical = true;
            try
            {
                var ext = ls.Extent;
                var vp = ls.Viewport;
                var off = ls.Offset;
                if (Offset != off)
                    Offset = off;
                SetExtentAndViewport(ext, vp);
                if (TemplatedParent is ScrollViewer sv)
                    sv.SyncOffsetFromPresenter(off);
            }
            finally
            {
                _syncingLogical = false;
            }
        }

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
                var clamped = IsLogicalScrollActive ? offset : ClampOffset(offset);
                if (Offset != clamped)
                {
                    Offset = clamped;
                    if (_logicalScrollable is { IsLogicalScrollEnabled: true } ls && !_syncingLogical)
                        ls.Offset = clamped;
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
            if (change.Property == ChildProperty)
            {
                AttachLogicalScrollable(change.NewValue as Control);
            }
            else if (change.Property == ContentProperty && change.NewValue == null && _logicalScrollable != null)
            {
                AttachLogicalScrollable(null);
            }
            else if (change.Property == OffsetProperty)
            {
                if (_logicalScrollable is { IsLogicalScrollEnabled: true } ls && !_syncingLogical)
                {
                    _syncingLogical = true;
                    try { ls.Offset = Offset; }
                    finally { _syncingLogical = false; }
                }
                InvalidateArrange();
                if (!_syncingFromOwner && TemplatedParent is ScrollViewer sv)
                    sv.SyncOffsetFromPresenter(Offset);
            }
            else if (change.Property == CanHorizontallyScrollProperty)
            {
                if (_logicalScrollable != null)
                    _logicalScrollable.CanHorizontallyScroll = CanHorizontallyScroll;
                InvalidateMeasure();
            }
            else if (change.Property == CanVerticallyScrollProperty)
            {
                if (_logicalScrollable != null)
                    _logicalScrollable.CanVerticallyScroll = CanVerticallyScroll;
                InvalidateMeasure();
            }
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            UpdateChild();
            var child = PresentedChild;
            AttachLogicalScrollable(child);
            if (child == null)
            {
                SetExtentAndViewport(default, new Size(
                    double.IsInfinity(availableSize.Width) ? 0 : availableSize.Width,
                    double.IsInfinity(availableSize.Height) ? 0 : availableSize.Height));
                return default;
            }

            if (TemplatedParent is ScrollViewer sv)
                sv.SyncScrollCapabilitiesToPresenter(this);

            if (_logicalScrollable is { IsLogicalScrollEnabled: true } ls)
            {
                child.Measure(availableSize);
                SyncFromLogicalScrollable(ls);
                return child.DesiredSize;
            }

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

            if (_logicalScrollable is { IsLogicalScrollEnabled: true })
            {
                child.Arrange(new Rect(finalSize));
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
