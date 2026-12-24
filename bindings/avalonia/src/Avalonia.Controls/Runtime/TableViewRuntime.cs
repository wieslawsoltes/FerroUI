#nullable enable
using System;
using System.Collections.Specialized;
using System.ComponentModel;
using Avalonia.Automation.Peers;
using Avalonia.Collections;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Input;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Styling;
using static Avalonia.Controls.Presenters.TableViewLayoutHelper;

namespace Avalonia.Controls
{
    public partial class TableView
    {
        public static readonly DirectProperty<TableView, AvaloniaList<TableViewColumn>> ColumnsProperty =
            AvaloniaProperty.RegisterDirect<TableView, AvaloniaList<TableViewColumn>>(
                nameof(Columns),
                o => o.Columns,
                (o, v) => o.Columns = v);

        public static readonly StyledProperty<bool> CanUserResizeColumnsProperty =
            AvaloniaProperty.Register<TableView, bool>(nameof(CanUserResizeColumns), true);

        private AvaloniaList<TableViewColumn>? _columns;
        private bool _columnsSubscribed;

        public new BindingBase? DisplayMemberBinding
        {
            get => base.DisplayMemberBinding;
            set => base.DisplayMemberBinding = value;
        }

        public new IDataTemplate? ItemTemplate
        {
            get => base.ItemTemplate;
            set => base.ItemTemplate = value;
        }

        public AvaloniaList<TableViewColumn> Columns
        {
            get
            {
                if (_columns is null)
                {
                    _columns = new AvaloniaList<TableViewColumn> { ResetBehavior = ResetBehavior.Remove };
                    if (IsInitialized)
                        SubscribeToColumns(_columns);
                }
                return _columns;
            }
            set
            {
                var oldValue = _columns;
                if (ReferenceEquals(oldValue, value))
                    return;

                UnsubscribeFromColumns();
                if (value is not null)
                    value.ResetBehavior = ResetBehavior.Remove;
                SetAndRaise(ColumnsProperty, ref _columns!, value!);

                if (IsInitialized)
                {
                    if (value is not null)
                        SubscribeToColumns(value);
                    RebuildHeaders();
                    RebuildCells();
                }
            }
        }

        public bool CanUserResizeColumns
        {
            get => GetValue(CanUserResizeColumnsProperty);
            set => SetValue(CanUserResizeColumnsProperty, value);
        }

        internal TableViewColumnHeadersPresenter? HeadersPresenter { get; set; }

        private void SubscribeToColumns(AvaloniaList<TableViewColumn> columns)
        {
            if (_columnsSubscribed) return;
            _columnsSubscribed = true;
            for (int i = 0; i < columns.Count; i++)
                AttachColumn(columns[i]);
            columns.CollectionChanged += OnColumnsCollectionChanged;
        }

        private void UnsubscribeFromColumns()
        {
            if (!_columnsSubscribed || _columns is null) return;
            _columnsSubscribed = false;
            _columns.CollectionChanged -= OnColumnsCollectionChanged;
            foreach (var col in _columns)
                DetachColumn(col);
        }

        private void OnColumnsCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.OldItems != null)
            {
                foreach (var obj in e.OldItems)
                    if (obj is TableViewColumn col)
                        DetachColumn(col);
            }
            if (e.NewItems != null)
            {
                foreach (var obj in e.NewItems)
                    if (obj is TableViewColumn col)
                        AttachColumn(col);
            }
            OnColumnsChanged();
        }

        private void AttachColumn(TableViewColumn column)
        {
            if (column.TableView is not null && !ReferenceEquals(column.TableView, this))
                throw new InvalidOperationException($"The column is already attached to a {nameof(TableView)}.");

            ((ISetLogicalParent)column).SetParent(this);
            column.TableView = this;
        }

        private void DetachColumn(TableViewColumn column)
        {
            column.TableView = null;
            ((ISetLogicalParent)column).SetParent(null);
            column.ActualWidth = double.NaN;
        }

        protected internal override Control CreateContainerForItemOverride(object? item, int index, object? recycleKey)
            => new TableViewRow();

        protected internal override void PrepareContainerForItemOverride(Control container, object? item, int index)
        {
            base.PrepareContainerForItemOverride(container, item, index);
            if (container is TableViewRow row)
            {
                if (!ReferenceEquals(row, item))
                    row.DataContext = item;
                row.Columns = Columns;
                row.RebuildCells();
            }
        }

        protected internal override bool NeedsContainerOverride(object? item, int index, out object? recycleKey)
        {
            recycleKey = DefaultRecycleKey;
            return item is not TableViewRow;
        }

        protected internal override void ClearContainerForItemOverride(Control element)
        {
            base.ClearContainerForItemOverride(element);
            if (element is TableViewRow row)
            {
                row.Columns = null;
                row.ClearCells();
                row.ClearValue(DataContextProperty);
            }
        }

        private void OnColumnsChanged()
        {
            ResetActualWidths(Columns);
            RebuildHeaders();
            RebuildCells();
        }

        internal void OnColumnsSizeChanged()
        {
            ResetActualWidths(Columns);
            InvalidateHeadersMeasure();
            InvalidateCellsMeasure();
        }

        protected override void OnInitialized()
        {
            base.OnInitialized();
            if (_columns is not null)
                SubscribeToColumns(_columns);
        }

        private void RebuildHeaders() => HeadersPresenter?.RebuildHeaders();

        private void RebuildCells()
        {
            var columns = Columns;
            foreach (var row in GetRealizedContainers())
            {
                if (row is TableViewRow tableViewRow)
                {
                    tableViewRow.Columns = columns;
                    tableViewRow.RebuildCells();
                }
                else
                {
                    row.InvalidateMeasure();
                }
            }
        }

        internal void InvalidateHeadersMeasure() => HeadersPresenter?.InvalidateMeasure();

        internal void InvalidateCellsMeasure()
        {
            foreach (var row in GetRealizedContainers())
            {
                if (row is TableViewRow tableViewRow)
                    tableViewRow.InvalidateCellsMeasure();
                else
                    row.InvalidateMeasure();
            }
        }

        internal void RefreshColumnHeaders(TableViewColumn column)
        {
            var columnIndex = Columns.IndexOf(column);
            if (columnIndex >= 0)
                HeadersPresenter?.RefreshHeader(columnIndex);
        }

        internal void RefreshColumnCells(TableViewColumn column)
        {
            var columnIndex = Columns.IndexOf(column);
            if (columnIndex < 0) return;
            foreach (var row in GetRealizedContainers())
            {
                if (row is TableViewRow tableViewRow)
                    tableViewRow.RefreshCell(columnIndex);
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == CanUserResizeColumnsProperty && _columns is not null)
            {
                foreach (var column in _columns)
                    column.UpdateCanUserEffectivelyResize();
            }
        }
    }

    public partial class TableViewColumn
    {
        public static readonly StyledProperty<bool> IsVisibleProperty =
            Visual.IsVisibleProperty.AddOwner<TableViewColumn>();

        public static readonly StyledProperty<ControlTheme?> HeaderThemeProperty =
            AvaloniaProperty.Register<TableViewColumn, ControlTheme?>(nameof(HeaderTheme));

        public static readonly StyledProperty<IDataTemplate?> HeaderTemplateProperty =
            HeaderedContentControl.HeaderTemplateProperty.AddOwner<TableViewColumn>();

        public static readonly StyledProperty<object?> HeaderProperty =
            HeaderedContentControl.HeaderProperty.AddOwner<TableViewColumn>();

        public static readonly StyledProperty<GridLength> WidthProperty =
            AvaloniaProperty.Register<TableViewColumn, GridLength>(nameof(Width), new GridLength(1, GridUnitType.Star));

        public static readonly StyledProperty<double> MinWidthProperty =
            Layoutable.MinWidthProperty.AddOwner<TableViewColumn>();

        public static readonly StyledProperty<double> MaxWidthProperty =
            Layoutable.MaxWidthProperty.AddOwner<TableViewColumn>();

        public static readonly StyledProperty<ControlTheme?> CellThemeProperty =
            AvaloniaProperty.Register<TableViewColumn, ControlTheme?>(nameof(CellTheme));

        public static readonly StyledProperty<IDataTemplate?> CellTemplateProperty =
            AvaloniaProperty.Register<TableViewColumn, IDataTemplate?>(nameof(CellTemplate));

        public static readonly StyledProperty<BindingBase?> BindingProperty =
            AvaloniaProperty.Register<TableViewColumn, BindingBase?>(nameof(Binding));

        public static readonly StyledProperty<bool?> CanUserResizeProperty =
            AvaloniaProperty.Register<TableViewColumn, bool?>(nameof(CanUserResize));

        public static readonly StyledProperty<HorizontalAlignment> HorizontalContentAlignmentProperty =
            ContentControl.HorizontalContentAlignmentProperty.AddOwner<TableViewColumn>(
                new StyledPropertyMetadata<HorizontalAlignment>(defaultValue: HorizontalAlignment.Left));

        public static readonly DirectProperty<TableViewColumn, TableView?> TableViewProperty =
            AvaloniaProperty.RegisterDirect<TableViewColumn, TableView?>(nameof(TableView), o => o.TableView);

        public static readonly DirectProperty<TableViewColumn, double> ActualWidthProperty =
            AvaloniaProperty.RegisterDirect<TableViewColumn, double>(nameof(ActualWidth), o => o.ActualWidth);

        public static readonly DirectProperty<TableViewColumn, bool> CanUserEffectivelyResizeProperty =
            AvaloniaProperty.RegisterDirect<TableViewColumn, bool>(nameof(CanUserEffectivelyResize), o => o.CanUserEffectivelyResize);

        private TableView? _tableView;
        private double _actualWidth = double.NaN;
        private bool _canUserEffectivelyResize = true;

        public bool IsVisible { get => GetValue(IsVisibleProperty); set => SetValue(IsVisibleProperty, value); }
        public ControlTheme? HeaderTheme { get => GetValue(HeaderThemeProperty); set => SetValue(HeaderThemeProperty, value); }
        public IDataTemplate? HeaderTemplate { get => GetValue(HeaderTemplateProperty); set => SetValue(HeaderTemplateProperty, value); }
        public object? Header { get => GetValue(HeaderProperty); set => SetValue(HeaderProperty, value); }
        public GridLength Width { get => GetValue(WidthProperty); set => SetValue(WidthProperty, value); }
        public double MinWidth { get => GetValue(MinWidthProperty); set => SetValue(MinWidthProperty, value); }
        public double MaxWidth { get => GetValue(MaxWidthProperty); set => SetValue(MaxWidthProperty, value); }
        public ControlTheme? CellTheme { get => GetValue(CellThemeProperty); set => SetValue(CellThemeProperty, value); }
        public IDataTemplate? CellTemplate { get => GetValue(CellTemplateProperty); set => SetValue(CellTemplateProperty, value); }
        public BindingBase? Binding { get => GetValue(BindingProperty); set => SetValue(BindingProperty, value); }
        public bool? CanUserResize { get => GetValue(CanUserResizeProperty); set => SetValue(CanUserResizeProperty, value); }
        public HorizontalAlignment HorizontalContentAlignment { get => GetValue(HorizontalContentAlignmentProperty); set => SetValue(HorizontalContentAlignmentProperty, value); }

        public TableView? TableView
        {
            get => _tableView;
            internal set
            {
                if (SetAndRaise(TableViewProperty, ref _tableView, value))
                    UpdateCanUserEffectivelyResize();
            }
        }

        public double ActualWidth
        {
            get => _actualWidth;
            internal set => SetAndRaise(ActualWidthProperty, ref _actualWidth, value);
        }

        public bool CanUserEffectivelyResize
        {
            get => _canUserEffectivelyResize;
            internal set => SetAndRaise(CanUserEffectivelyResizeProperty, ref _canUserEffectivelyResize, value);
        }

        internal double ClampWidth(double width) => Math.Max(MinWidth, Math.Min(MaxWidth, width));

        private static bool IsCellProperty(AvaloniaProperty property)
            => property == CellThemeProperty ||
               property == CellTemplateProperty ||
               property == BindingProperty ||
               property == HorizontalContentAlignmentProperty ||
               property == IsVisibleProperty;

        private static bool IsHeaderProperty(AvaloniaProperty property)
            => property == HeaderThemeProperty ||
               property == HeaderTemplateProperty ||
               property == HeaderProperty ||
               property == HorizontalContentAlignmentProperty ||
               property == IsVisibleProperty;

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);

            if (change.Property == WidthProperty || change.Property == IsVisibleProperty ||
                change.Property == MinWidthProperty || change.Property == MaxWidthProperty)
                TableView?.OnColumnsSizeChanged();

            if (change.Property == CanUserResizeProperty)
                UpdateCanUserEffectivelyResize();
            else
            {
                if (IsHeaderProperty(change.Property))
                    TableView?.RefreshColumnHeaders(this);
                if (IsCellProperty(change.Property))
                    TableView?.RefreshColumnCells(this);
            }
        }

        internal void UpdateCanUserEffectivelyResize()
            => CanUserEffectivelyResize = CanUserResize ?? TableView?.CanUserResizeColumns ?? true;
    }

    public partial class TableViewCell
    {
        private static readonly BindingBase s_rowBinding = new ReflectionBinding(".");

        public static readonly DirectProperty<TableViewCell, TableViewColumn?> ColumnProperty =
            AvaloniaProperty.RegisterDirect<TableViewCell, TableViewColumn?>(nameof(Column), o => o.Column);

        private TableViewColumn? _column;
        private IDisposable? _contentBinding;

        public TableViewColumn? Column
        {
            get => _column;
            internal set
            {
                var oldValue = _column;
                if (!SetAndRaise(ColumnProperty, ref _column, value))
                    return;

                if (oldValue is not null)
                    ClearProperties();

                if (value is not null)
                    SetProperties(value);
            }
        }

        private void ClearProperties()
        {
            _contentBinding?.Dispose();
            _contentBinding = null;
            ClearValue(IsVisibleProperty);
            ClearValue(ThemeProperty);
            ClearValue(HorizontalContentAlignmentProperty);
            ClearValue(ContentTemplateProperty);
            ClearValue(ContentProperty);
        }

        private void SetProperties(TableViewColumn column)
        {
            _contentBinding?.Dispose();
            _contentBinding = null;

            SetValue(IsVisibleProperty, column.IsVisible);
            SetValue(ThemeProperty, column.CellTheme);
            SetValue(HorizontalContentAlignmentProperty, column.HorizontalContentAlignment);

            if (column.CellTemplate is { } cellTemplate)
            {
                SetValue(ContentTemplateProperty, cellTemplate);
                _contentBinding = Bind(ContentProperty, s_rowBinding);
            }
            else
            {
                SetValue(ContentTemplateProperty, null);
                _contentBinding = Bind(ContentProperty, column.Binding ?? s_rowBinding);
            }
        }

        internal void Refresh()
        {
            if (Column is not null)
                SetProperties(Column);
        }
    }

    public partial class TableViewColumnHeader
    {
        private const string PartResizer = "PART_Resizer";

        public static readonly DirectProperty<TableViewColumnHeader, TableViewColumn?> ColumnProperty =
            AvaloniaProperty.RegisterDirect<TableViewColumnHeader, TableViewColumn?>(nameof(Column), o => o.Column);

        private Thumb? _resizer;
        private TableViewColumn? _column;

        public TableViewColumn? Column
        {
            get => _column;
            internal set
            {
                var oldValue = _column;
                if (!SetAndRaise(ColumnProperty, ref _column, value))
                    return;

                if (oldValue is not null)
                    ClearProperties();

                if (value is not null)
                    SetProperties(value);
            }
        }

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);
            if (_resizer != null)
                _resizer.DragDelta -= OnResizerDragDelta;
            _resizer = e.NameScope.Find<Thumb>(PartResizer);
            if (_resizer != null)
                _resizer.DragDelta += OnResizerDragDelta;
        }

        private void OnResizerDragDelta(object? sender, VectorEventArgs e)
        {
            if (Column is not { CanUserEffectivelyResize: true } column)
                return;

            var actualWidth = column.ActualWidth;
            if (double.IsNaN(actualWidth))
                return;

            var minWidth = _resizer?.Bounds.Width ?? 0;
            var newWidth = column.ClampWidth(Math.Max(minWidth, actualWidth + e.Vector.X));
            column.Width = new GridLength(newWidth, GridUnitType.Pixel);
        }

        private void ClearProperties()
        {
            ClearValue(IsVisibleProperty);
            ClearValue(ThemeProperty);
            ClearValue(HorizontalContentAlignmentProperty);
            ClearValue(ContentTemplateProperty);
            ClearValue(ContentProperty);
        }

        private void SetProperties(TableViewColumn column)
        {
            SetValue(IsVisibleProperty, column.IsVisible);
            SetOrClearValue(ThemeProperty, column.HeaderTheme);
            SetValue(HorizontalContentAlignmentProperty, column.HorizontalContentAlignment);
            SetOrClearValue(ContentTemplateProperty, column.HeaderTemplate);
            SetOrClearValue(ContentProperty, column.Header);

            void SetOrClearValue<T>(StyledProperty<T?> property, T? value) where T : class
            {
                if (value is not null) SetValue(property, value);
                else ClearValue(property);
            }
        }

        internal void Refresh()
        {
            if (Column is not null)
                SetProperties(Column);
        }
    }

    public partial class TableViewRow
    {
        private const string PartCellsPresenter = "PART_CellsPresenter";
        private TableViewCellsPresenter? _cellsPresenter;

        internal AvaloniaList<TableViewColumn>? Columns { get; set; }
        internal TableViewCellsPresenter? CellsPresenter => _cellsPresenter;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            base.OnApplyTemplate(e);

            if (_cellsPresenter is not null)
            {
                _cellsPresenter.RemoveCells();
                _cellsPresenter.Row = null;
            }

            _cellsPresenter = e.NameScope.Find<TableViewCellsPresenter>(PartCellsPresenter);

            if (_cellsPresenter is not null)
            {
                _cellsPresenter.Row = this;
                _cellsPresenter.RebuildCells();
            }
        }

        internal void ClearCells() => _cellsPresenter?.ClearCells();
        internal void InvalidateCellsMeasure() => _cellsPresenter?.InvalidateMeasure();
        internal void RebuildCells() => _cellsPresenter?.RebuildCells();
        internal void RefreshCell(int columnIndex) => _cellsPresenter?.RefreshCell(columnIndex);

        protected override AutomationPeer OnCreateAutomationPeer()
            => new TableViewRowAutomationPeer(this);
    }
}

namespace Avalonia.Controls.Presenters
{
    public partial class TableViewCellsPresenter
    {
        internal TableViewRow? Row { get; set; }

        internal void ClearCells()
        {
            foreach (var child in Children)
                if (child is TableViewCell cell)
                    cell.Column = null;
        }

        internal void RemoveCells()
        {
            ClearCells();
            Children.Clear();
            Row?.LogicalChildren.Clear();
        }

        internal void RebuildCells()
        {
            if (Row?.Columns is not { } columns)
            {
                RemoveCells();
                return;
            }

            if (columns.Count != Children.Count)
            {
                RemoveCells();
                foreach (var column in columns)
                    Children.Add(new TableViewCell { Column = column });
                foreach (var child in Children)
                    Row.LogicalChildren.Add(child);
            }
            else
            {
                for (var i = 0; i < columns.Count; i++)
                    ((TableViewCell)Children[i]).Column = columns[i];
            }

            InvalidateMeasure();
        }

        internal void RefreshCell(int columnIndex)
        {
            if (columnIndex >= 0 && columnIndex < Children.Count && Children[columnIndex] is TableViewCell cell)
                cell.Refresh();
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            if (Row?.Columns is not { } columns)
                return default;

            if (NeedsActualWidths(columns))
                UpdateActualWidths(columns, availableSize.Width, UseLayoutRounding, LayoutHelper.GetLayoutScale(this));

            return MeasureRow(columns, Children, availableSize);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (Row?.Columns is not { } columns)
                return finalSize;

            if (NeedsActualWidths(columns))
                UpdateActualWidths(columns, finalSize.Width, UseLayoutRounding, LayoutHelper.GetLayoutScale(this));

            return ArrangeRow(columns, Children, finalSize, 0);
        }
    }

    public partial class TableViewColumnHeadersPresenter
    {
        internal TableView? TableView { get; set; }

        internal void RebuildHeaders()
        {
            Children.Clear();
            if (TableView is null) return;

            foreach (var column in TableView.Columns)
                Children.Add(new TableViewColumnHeader { Column = column });

            InvalidateMeasure();
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            TableView = this.FindLogicalAncestorOfType<TableView>();
            RebuildHeaders();

            if (TableView is not null)
            {
                TableView.HeadersPresenter = this;
                if (TableView.Scroll is INotifyPropertyChanged npc)
                    npc.PropertyChanged += OnScrollPropertyChanged;
            }
        }

        protected override void OnDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            if (TableView is not null)
            {
                TableView.HeadersPresenter = null;
                if (TableView.Scroll is INotifyPropertyChanged npc)
                    npc.PropertyChanged -= OnScrollPropertyChanged;
                TableView = null;
                RebuildHeaders();
            }
            base.OnDetachedFromLogicalTree(e);
        }

        private void OnScrollPropertyChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (e.PropertyName == nameof(IScrollable.Offset))
                InvalidateArrange();
        }

        internal void RefreshHeader(int columnIndex)
        {
            if (columnIndex >= 0 && columnIndex < Children.Count && Children[columnIndex] is TableViewColumnHeader header)
                header.Refresh();
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            if (TableView is null) return default;
            if (UpdateActualWidths(TableView.Columns, availableSize.Width, UseLayoutRounding, LayoutHelper.GetLayoutScale(this)))
                TableView.InvalidateCellsMeasure();
            return MeasureRow(TableView.Columns, Children, availableSize);
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (TableView is null) return finalSize;
            var columns = TableView.Columns;
            if (UpdateActualWidths(columns, finalSize.Width, UseLayoutRounding, LayoutHelper.GetLayoutScale(this)))
                TableView.InvalidateCellsMeasure();
            var offset = TableView.Scroll?.Offset.X ?? 0;
            return ArrangeRow(columns, Children, finalSize, -offset);
        }
    }

    internal static class TableViewLayoutHelper
    {
        public static bool UpdateActualWidths(
            AvaloniaList<TableViewColumn> columns,
            double availableWidth,
            bool useLayoutRounding,
            double layoutScale)
        {
            if (columns.Count == 0) return false;

            var fixedTotal = 0.0;
            var starTotal = 0.0;
            var modified = false;
            var hasStarLimits = false;

            for (var i = 0; i < columns.Count; i++)
            {
                if (!columns[i].IsVisible)
                {
                    if (columns[i].ActualWidth != 0)
                    {
                        columns[i].ActualWidth = 0;
                        modified = true;
                    }
                    continue;
                }

                var width = columns[i].Width;
                if (width.IsAbsolute)
                {
                    var actualWidth = columns[i].ClampWidth(width.Value);
                    if (useLayoutRounding)
                        actualWidth = LayoutHelper.RoundLayoutValue(actualWidth, layoutScale);
                    if (columns[i].ActualWidth != actualWidth)
                    {
                        columns[i].ActualWidth = actualWidth;
                        modified = true;
                    }
                    fixedTotal += actualWidth;
                }
                else
                {
                    starTotal += width.IsStar ? width.Value : 1.0;
                    hasStarLimits |= columns[i].MinWidth > 0 || !double.IsPositiveInfinity(columns[i].MaxWidth);
                }
            }

            double starBudget = double.IsPositiveInfinity(availableWidth)
                ? 1000
                : Math.Max(0.0, availableWidth - fixedTotal);

            Span<double> starWidths = hasStarLimits
                ? (columns.Count <= 64 ? stackalloc double[columns.Count] : new double[columns.Count])
                : Span<double>.Empty;
            if (hasStarLimits)
                ResolveStarWidths(columns, starBudget, starWidths);

            var unroundedEdge = 0.0;
            var roundedEdge = 0.0;

            for (var i = 0; i < columns.Count; i++)
            {
                if (!columns[i].IsVisible) continue;
                var width = columns[i].Width;
                if (!width.IsAbsolute)
                {
                    var share = width.IsStar ? width.Value : 1.0;
                    unroundedEdge += hasStarLimits
                        ? starWidths[i]
                        : (starTotal > 0 ? share / starTotal * starBudget : 0);

                    var actualWidth = unroundedEdge - roundedEdge;
                    if (useLayoutRounding)
                    {
                        var nextRoundedEdge = LayoutHelper.RoundLayoutValue(unroundedEdge, layoutScale);
                        actualWidth = nextRoundedEdge - roundedEdge;
                        roundedEdge = nextRoundedEdge;
                    }
                    else
                    {
                        roundedEdge = unroundedEdge;
                    }

                    if (columns[i].ActualWidth != actualWidth)
                    {
                        columns[i].ActualWidth = actualWidth;
                        modified = true;
                    }
                }
            }

            return modified;
        }

        private static void ResolveStarWidths(AvaloniaList<TableViewColumn> columns, double budget, Span<double> widths)
        {
            widths.Fill(double.NaN);
            var originalBudget = budget;

            while (true)
            {
                var maxWeight = 0.0;
                for (var i = 0; i < columns.Count; ++i)
                    if (columns[i].IsVisible && !columns[i].Width.IsAbsolute && double.IsNaN(widths[i]))
                        maxWeight = Math.Max(maxWeight, columns[i].Width.IsStar ? columns[i].Width.Value : 1);

                var totalWeight = 0.0;
                for (var i = 0; i < columns.Count; ++i)
                    if (columns[i].IsVisible && !columns[i].Width.IsAbsolute && double.IsNaN(widths[i]))
                        totalWeight += Weight(columns[i]);

                var clampedTotal = 0.0;
                for (var i = 0; i < columns.Count; ++i)
                    if (columns[i].IsVisible && !columns[i].Width.IsAbsolute && double.IsNaN(widths[i]))
                        clampedTotal += columns[i].ClampWidth(Share(columns[i]));

                var resolved = false;
                for (var i = 0; i < columns.Count; ++i)
                {
                    var column = columns[i];
                    if (!column.IsVisible || column.Width.IsAbsolute || !double.IsNaN(widths[i]))
                        continue;

                    var share = Share(column);
                    if ((clampedTotal > budget && share < column.MinWidth) ||
                        (clampedTotal < budget && share > Math.Max(column.MinWidth, column.MaxWidth)))
                    {
                        widths[i] = column.ClampWidth(share);
                        resolved = true;
                    }
                }

                if (!resolved)
                {
                    for (var i = 0; i < columns.Count; ++i)
                        if (columns[i].IsVisible && !columns[i].Width.IsAbsolute && double.IsNaN(widths[i]))
                            widths[i] = columns[i].ClampWidth(Share(columns[i]));
                    return;
                }

                budget = 0;
                for (var i = 0; i < columns.Count; ++i)
                    if (!double.IsNaN(widths[i]))
                        budget += widths[i];
                budget = Math.Max(0, originalBudget - budget);

                double Share(TableViewColumn column) => totalWeight > 0 ? Weight(column) / totalWeight * budget : 0;
                double Weight(TableViewColumn column) => maxWeight > 0 ? (column.Width.IsStar ? column.Width.Value : 1) / maxWeight : 0;
            }
        }

        public static bool NeedsActualWidths(AvaloniaList<TableViewColumn> columns)
            => columns.Count > 0 && double.IsNaN(columns[0].ActualWidth);

        public static void ResetActualWidths(AvaloniaList<TableViewColumn> columns)
        {
            foreach (var column in columns)
                column.ActualWidth = double.NaN;
        }

        public static Size MeasureRow(AvaloniaList<TableViewColumn> columns, Controls cells, Size availableSize)
        {
            if (cells.Count != columns.Count) return default;
            var totalWidth = 0.0;
            var totalHeight = 0.0;
            for (var i = 0; i < cells.Count; i++)
            {
                if (!columns[i].IsVisible) continue;
                var child = cells[i];
                var columnWidth = columns[i].ActualWidth;
                child.Measure(new Size(columnWidth, availableSize.Height));
                totalWidth += columnWidth;
                totalHeight = Math.Max(totalHeight, child.DesiredSize.Height);
            }
            return new Size(totalWidth, totalHeight);
        }

        public static Size ArrangeRow(AvaloniaList<TableViewColumn> columns, Controls cells, Size finalSize, double offset)
        {
            if (cells.Count != columns.Count) return finalSize;
            var x = offset;
            for (var i = 0; i < cells.Count; i++)
            {
                if (!columns[i].IsVisible) continue;
                var width = columns[i].ActualWidth;
                cells[i].Arrange(new Rect(x, 0, width, finalSize.Height));
                x += width;
            }
            return finalSize;
        }
    }
}
