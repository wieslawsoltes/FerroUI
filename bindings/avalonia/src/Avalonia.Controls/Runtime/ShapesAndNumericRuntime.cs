#nullable enable
using System;
using System.Collections.Generic;
using System.Globalization;
using Avalonia.Controls.Primitives;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Input;
using Avalonia.Interactivity;
using Avalonia.Layout;
using Avalonia.Media;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    /// <summary>FerroUI spins, parses and shows the value; its changes are told here as Avalonia tells them.</summary>
    public partial class NumericUpDown
    {
        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == ValueProperty)
            {
                var (before, after) = (change.GetOldValue<decimal?>(), change.GetNewValue<decimal?>());
                OnValueChanged(before, after);
                RaiseValueChangedEvent(before, after);
            }
            else if (change.Property == TextProperty) OnTextChanged(change.GetOldValue<string?>()!, change.GetNewValue<string?>()!);
            else if (change.Property == FormatStringProperty) OnFormatStringChanged(change.GetOldValue<string?>()!, change.GetNewValue<string?>()!);
            else if (change.Property == NumberFormatProperty) OnNumberFormatChanged(change.GetOldValue<NumberFormatInfo?>()!, change.GetNewValue<NumberFormatInfo?>()!);
            else if (change.Property == TextConverterProperty) OnTextConverterChanged(change.GetOldValue<IValueConverter?>()!, change.GetNewValue<IValueConverter?>()!);
            else if (change.Property == MinimumProperty) OnMinimumChanged(change.GetOldValue<decimal>(), change.GetNewValue<decimal>());
            else if (change.Property == MaximumProperty) OnMaximumChanged(change.GetOldValue<decimal>(), change.GetNewValue<decimal>());
            else if (change.Property == IncrementProperty) OnIncrementChanged(change.GetOldValue<decimal>(), change.GetNewValue<decimal>());
            else if (change.Property == IsReadOnlyProperty) OnIsReadOnlyChanged(change.GetOldValue<bool>(), change.GetNewValue<bool>());
        }

        protected virtual void RaiseValueChangedEvent(decimal? oldValue, decimal? newValue)
            => RaiseEvent(new NumericUpDownValueChangedEventArgs(ValueChangedEvent, oldValue, newValue));
    }
}

namespace Avalonia.Controls.Shapes
{
    public abstract partial class Shape
    {
        private Geometry? _definingGeometry;
        private Size _geometrySize;

        /// <summary>Whether the geometry fills the size the shape was given.</summary>
        private bool HasGeometryOfSize => this is Rectangle or Ellipse;
        public Geometry? DefiningGeometry
        {
            get
            {
                if (_definingGeometry == null || HasGeometryOfSize && _geometrySize != Bounds.Size)
                {
                    if (_definingGeometry != null) _definingGeometry.Changed -= OnGeometryChanged;
                    _geometrySize = Bounds.Size;
                    _definingGeometry = CreateDefiningGeometry();
                    if (_definingGeometry != null)
                        _definingGeometry.Changed += OnGeometryChanged;
                }
                return _definingGeometry;
            }
        }

        public Geometry? RenderedGeometry
        {
            get
            {
                if (DefiningGeometry?.Clone() is not { } rendered) return null;
                Span<double> m = stackalloc double[6];
                if (FerroNative.IsAvailable && FerroElementBridge.ShapeTransform(FerroHandle, m)
                    && new Matrix(m[0], m[1], m[2], m[3], m[4], m[5]) is var transform && transform != Matrix.Identity)
                    rendered.Transform = new MatrixTransform(transform);
                return rendered;
            }
        }

        protected static void AffectsGeometry<TShape>(params AvaloniaProperty[] properties) where TShape : Shape
        {
            for (int i = 0; i < properties.Length; i++)
            {
                properties[i].Changed.AddClassHandler<TShape>(static (shape, _) => shape.InvalidateGeometry());
            }
        }

        /// <summary>A shape an application defines is drawn as a path of its geometry.</summary>
        protected override long FerroTypeId => FerroIds.Types.Path;

        private bool IsOwnShape => this is Path or Rectangle or Ellipse or Line or Polyline or Polygon || OwnAssemblies.Contains(GetType());

        private void SyncDefiningGeometry()
        {
            var h = FerroHandle;
            if (IsOwnShape || h == 0 || VisualRoot == null || !FerroNative.IsAvailable) return;
            Path.DataProperty.SyncTo(this, DefiningGeometry);
        }

        protected void InvalidateGeometry()
        {
            if (_definingGeometry != null)
            {
                _definingGeometry.Changed -= OnGeometryChanged;
                _definingGeometry = null;
            }
            SyncDefiningGeometry();
            InvalidateMeasure();
            InvalidateVisual();
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            SyncDefiningGeometry();
        }

        protected override void OnDetachedFromVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTree(e);
        }

        protected virtual void OnGeometryChanged(object? sender, EventArgs e)
        {
            InvalidateGeometry();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
        }

        public sealed override void Render(DrawingContext context)
        {
            base.Render(context);
        }
    }

    public partial class Path
    {
        static Path()
        {
            AffectsGeometry<Path>(DataProperty);
        }

        protected override Geometry CreateDefiningGeometry() => Data;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == DataProperty)
            {
                if (change.OldValue is Geometry oldG)
                    oldG.Changed -= OnGeometryChanged;
                if (change.NewValue is Geometry newG)
                    newG.Changed += OnGeometryChanged;
                InvalidateGeometry();
            }
        }
    }

    public partial class Rectangle
    {
        static Rectangle()
        {
            AffectsGeometry<Rectangle>(RadiusXProperty, RadiusYProperty);
        }

        protected override Geometry CreateDefiningGeometry()
            => new RectangleGeometry(new Rect(Bounds.Size));
    }

    public partial class Ellipse
    {
        protected override Geometry CreateDefiningGeometry()
            => new EllipseGeometry(new Rect(Bounds.Size));
    }

    public partial class Line
    {
        static Line()
        {
            AffectsGeometry<Line>(StartPointProperty, EndPointProperty);
        }

        protected override Geometry CreateDefiningGeometry()
            => new LineGeometry(StartPoint, EndPoint);
    }

    public partial class Polyline
    {
        static Polyline()
        {
            AffectsGeometry<Polyline>(PointsProperty, FillRuleProperty, FillProperty);
        }

        public Polyline()
        {
            SetValue(PointsProperty, new Points(), BindingPriority.Template);
        }

        private void OnPointsCollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            PointsProperty.SyncTo(this, Points);
            InvalidateGeometry();
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == PointsProperty)
            {
                if (change.OldValue is System.Collections.Specialized.INotifyCollectionChanged oldCol)
                    oldCol.CollectionChanged -= OnPointsCollectionChanged;
                if (change.NewValue is System.Collections.Specialized.INotifyCollectionChanged newCol)
                    newCol.CollectionChanged += OnPointsCollectionChanged;
                InvalidateGeometry();
            }
        }

        protected override Geometry CreateDefiningGeometry()
        {
            var isFilled = Fill != null;
            var pts = Points ?? new Points();
            return new PolylineGeometry(pts, isFilled, FillRule) { Points = pts };
        }
    }

    public partial class Polygon
    {
        static Polygon()
        {
            AffectsGeometry<Polygon>(PointsProperty, FillRuleProperty);
        }

        public Polygon()
        {
            SetValue(PointsProperty, new Points(), BindingPriority.Template);
        }

        private void OnPointsCollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
        {
            PointsProperty.SyncTo(this, Points);
            InvalidateGeometry();
        }

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            if (change.Property == PointsProperty)
            {
                if (change.OldValue is System.Collections.Specialized.INotifyCollectionChanged oldCol)
                    oldCol.CollectionChanged -= OnPointsCollectionChanged;
                if (change.NewValue is System.Collections.Specialized.INotifyCollectionChanged newCol)
                    newCol.CollectionChanged += OnPointsCollectionChanged;
                InvalidateGeometry();
            }
        }

        protected override Geometry CreateDefiningGeometry()
        {
            var pts = Points ?? new Points();
            return new PolylineGeometry(pts, isFilled: true, FillRule) { Points = pts };
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class ToggleButton
    {
        public static readonly StyledProperty<bool?> IsCheckedProperty =
            AvaloniaProperty.Register<ToggleButton, bool?>(
                nameof(IsChecked),
                defaultValue: false,
                defaultBindingMode: BindingMode.TwoWay);

        static ToggleButton() => IsCheckedChangedEvent.KeepManaged();

        protected virtual void OnIsCheckedChanged(global::Avalonia.Interactivity.RoutedEventArgs e)
        {
            RaiseEvent(e);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsCheckedProperty)
            {
                OnIsCheckedChanged(new global::Avalonia.Interactivity.RoutedEventArgs(IsCheckedChangedEvent, this));
            }
        }
    }
}

namespace Avalonia.Controls
{
    public partial class Control
    {
        protected override void UpdateDataValidation(AvaloniaProperty property, BindingValueType state, Exception? error)
        {
            base.UpdateDataValidation(property, state, error);
            if (state == BindingValueType.DataValidationError || state == BindingValueType.DataValidationErrorWithFallback)
                DataValidationErrors.SetError(this, error);
            else if (state == BindingValueType.Value)
                DataValidationErrors.ClearErrors(this);
        }
    }

    public partial class DataValidationErrors
    {
        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            // The control whose template has this one is the one whose errors it shows.
            if (change.Property == TemplatedParentProperty) Owner ??= change.NewValue as Control;
        }

        public static void ClearErrors(Control control)
        {
            if (control == null) return;
            control.SetValue(ErrorsProperty, null!);
            control.SetValue(HasErrorsProperty, false);
            control.Classes.Set(":error", false);
        }

        public static Func<object, object>? GetErrorConverter(Control control)
            => control?.GetValue(ErrorConverterProperty);

        public static void SetErrorConverter(Control control, Func<object, object>? converter)
            => control?.SetValue(ErrorConverterProperty, converter!);

        public static IEnumerable<object>? GetErrors(Control control)
            => control?.GetValue(ErrorsProperty);

        public static bool GetHasErrors(Control control)
            => control != null && control.GetValue(HasErrorsProperty);

        public static void SetErrors(Control control, IEnumerable<object>? errors)
        {
            if (control == null) return;
            var list = errors != null ? new List<object>(errors) : null;
            bool has = list != null && list.Count > 0;
            control.SetValue(ErrorsProperty, has ? list! : null!);
            control.SetValue(HasErrorsProperty, has);
            control.Classes.Set(":error", has);
        }

        public static void SetError(Control control, Exception? error)
        {
            if (control == null) return;
            if (error == null)
            {
                ClearErrors(control);
                return;
            }
            if (error is AggregateException agg)
            {
                var list = new List<object>();
                foreach (var inner in agg.InnerExceptions)
                    list.Add(inner);
                SetErrors(control, list);
                return;
            }
            if (error is DataValidationException dve)
            {
                SetErrors(control, new object[] { dve.ErrorData });
                return;
            }
            SetErrors(control, new object[] { error });
        }
    }
}
