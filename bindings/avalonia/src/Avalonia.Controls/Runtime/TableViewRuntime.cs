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

namespace Avalonia.Controls
{
    [global::FerroUI.Avalonia.Interop.FerroHears("CanUserResizeColumns")]
    public partial class TableView
    {
        private AvaloniaList<TableViewColumn>? _columns;
        private bool _columnsSubscribed;

        [global::Avalonia.Data.AssignBinding]
        [global::Avalonia.Metadata.InheritDataTypeFromItems("ItemsSource")]
        public new BindingBase? DisplayMemberBinding
        {
            get => base.DisplayMemberBinding;
            set => base.DisplayMemberBinding = value;
        }

        [global::Avalonia.Metadata.InheritDataTypeFromItems("ItemsSource")]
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
            foreach (var column in Columns)
                column.ActualWidth = double.NaN;
            RebuildHeaders();
            RebuildCells();
        }

        internal void OnColumnsSizeChanged()
        {
            foreach (var column in Columns)
                column.ActualWidth = double.NaN;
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

    [global::FerroUI.Avalonia.Interop.FerroHears]
    public partial class TableViewColumn
    {
        private TableView? _tableView;
        private double _actualWidth = double.NaN;
        private bool _canUserEffectivelyResize = true;

        public bool? CanUserResize { get => GetValue(CanUserResizeProperty); set => SetValue(CanUserResizeProperty, value); }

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
    }
}
