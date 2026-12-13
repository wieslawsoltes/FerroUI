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

namespace Avalonia.Controls
{
    public partial class SpinEventArgs
    {
        public SpinEventArgs(SpinDirection direction)
            : this(Spinner.SpinEvent, direction, false) { }

        public SpinEventArgs(RoutedEvent routedEvent, SpinDirection direction)
            : this(routedEvent, direction, false) { }

        public SpinEventArgs(SpinDirection direction, bool usingMouseWheel)
            : this(Spinner.SpinEvent, direction, usingMouseWheel) { }

        public SpinEventArgs(RoutedEvent routedEvent, SpinDirection direction, bool usingMouseWheel)
            : base(routedEvent)
        {
            Direction = direction;
            UsingMouseWheel = usingMouseWheel;
        }

        protected internal SpinEventArgs() { }

        public SpinDirection Direction { get; }
        public bool UsingMouseWheel { get; }
    }

    public partial class NumericUpDownValueChangedEventArgs
    {
        public NumericUpDownValueChangedEventArgs(RoutedEvent routedEvent, decimal? oldValue, decimal? newValue)
            : base(routedEvent)
        {
            OldValue = oldValue;
            NewValue = newValue;
        }

        protected internal NumericUpDownValueChangedEventArgs() { }

        public decimal? OldValue { get; }
        public decimal? NewValue { get; }
    }

    public partial class NumericUpDown
    {
        private TextBox? _textBox;
        private Spinner? _spinner;
        private bool _isSyncing;

        protected override void OnApplyTemplate(TemplateAppliedEventArgs e)
        {
            if (_spinner != null)
                _spinner.Spin -= OnSpinnerSpin;

            base.OnApplyTemplate(e);

            _textBox = e.NameScope.Find<TextBox>("PART_TextBox");
            _spinner = e.NameScope.Find<Spinner>("PART_Spinner");

            if (_spinner != null)
                _spinner.Spin += OnSpinnerSpin;

            if (_textBox != null)
            {
                _textBox.TabIndex = TabIndex;
                if (Text != null)
                    _textBox.Text = Text;
            }
        }

        private void OnSpinnerSpin(object? sender, SpinEventArgs e)
        {
            if (AllowSpin && !IsReadOnly)
                OnSpin(e);
        }

        protected virtual void OnSpin(SpinEventArgs e)
        {
            if (e == null) throw new ArgumentNullException(nameof(e));
            Spinned?.Invoke(this, e);

            if (e.Handled) return;

            decimal? current = Value;
            decimal next;
            if (!current.HasValue)
            {
                next = Math.Clamp(0m, Minimum, Maximum);
            }
            else
            {
                decimal delta = e.Direction == SpinDirection.Increase ? Increment : -Increment;
                try
                {
                    next = current.Value + delta;
                }
                catch (OverflowException)
                {
                    next = e.Direction == SpinDirection.Increase ? Maximum : Minimum;
                }
                next = Math.Clamp(next, Minimum, Maximum);
            }

            SetCurrentValue(ValueProperty, next);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);

            if (change.Property == ValueProperty)
            {
                var oldVal = change.GetOldValue<decimal?>();
                var newVal = change.GetNewValue<decimal?>();
                OnValueChanged(oldVal, newVal);
                SyncTextFromValue();
                RaiseValueChangedEvent(oldVal, newVal);
            }
            else if (change.Property == FormatStringProperty)
            {
                OnFormatStringChanged(change.GetOldValue<string?>()!, change.GetNewValue<string?>()!);
                SyncTextFromValue();
            }
            else if (change.Property == NumberFormatProperty)
            {
                OnNumberFormatChanged(change.GetOldValue<NumberFormatInfo?>()!, change.GetNewValue<NumberFormatInfo?>()!);
                SyncTextFromValue();
            }
            else if (change.Property == TextConverterProperty)
            {
                OnTextConverterChanged(change.GetOldValue<IValueConverter?>()!, change.GetNewValue<IValueConverter?>()!);
                SyncTextFromValue();
            }
            else if (change.Property == TextProperty)
            {
                var newText = change.GetNewValue<string?>();
                OnTextChanged(change.GetOldValue<string?>()!, newText!);
                if (_textBox != null && _textBox.Text != newText)
                    _textBox.Text = newText!;
            }
            else if (change.Property == MinimumProperty)
            {
                OnMinimumChanged(change.GetOldValue<decimal>(), change.GetNewValue<decimal>());
            }
            else if (change.Property == MaximumProperty)
            {
                OnMaximumChanged(change.GetOldValue<decimal>(), change.GetNewValue<decimal>());
            }
            else if (change.Property == IncrementProperty)
            {
                OnIncrementChanged(change.GetOldValue<decimal>(), change.GetNewValue<decimal>());
            }
            else if (change.Property == IsReadOnlyProperty)
            {
                OnIsReadOnlyChanged(change.GetOldValue<bool>(), change.GetNewValue<bool>());
            }
            else if (change.Property == TabIndexProperty)
            {
                if (_textBox != null)
                    _textBox.TabIndex = TabIndex;
            }
        }

        private void SyncTextFromValue()
        {
            if (_isSyncing) return;
            _isSyncing = true;
            try
            {
                var val = Value;
                string? formatted;
                if (TextConverter != null)
                {
                    formatted = TextConverter.ConvertBack(val, typeof(string), null, CultureInfo.CurrentCulture)?.ToString();
                }
                else if (val.HasValue)
                {
                    var fmt = NumberFormat ?? CultureInfo.CurrentCulture.NumberFormat;
                    formatted = string.IsNullOrEmpty(FormatString)
                        ? val.Value.ToString(fmt)
                        : val.Value.ToString(FormatString, fmt);
                }
                else
                {
                    formatted = null;
                }
                SetCurrentValue(TextProperty, formatted!);
                if (_textBox != null)
                    _textBox.Text = formatted!;
            }
            finally
            {
                _isSyncing = false;
            }
        }

        protected virtual decimal OnCoerceIncrement(decimal baseValue) => baseValue;
        protected virtual decimal OnCoerceMaximum(decimal baseValue) => Math.Max(baseValue, Minimum);
        protected virtual decimal OnCoerceMinimum(decimal baseValue) => baseValue;
        protected virtual decimal? OnCoerceValue(decimal? baseValue) => baseValue;
        protected virtual void OnFormatStringChanged(string oldValue, string newValue) { }
        protected override void OnGotFocus(FocusChangedEventArgs e) { base.OnGotFocus(e); }
        protected virtual void OnIncrementChanged(decimal oldValue, decimal newValue) { }
        protected virtual void OnIsReadOnlyChanged(bool oldValue, bool newValue) { }
        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (!e.Handled && AllowSpin && !IsReadOnly)
            {
                if (e.Key == Key.Up)
                {
                    OnSpin(new SpinEventArgs(Spinner.SpinEvent, SpinDirection.Increase));
                    e.Handled = true;
                }
                else if (e.Key == Key.Down)
                {
                    OnSpin(new SpinEventArgs(Spinner.SpinEvent, SpinDirection.Decrease));
                    e.Handled = true;
                }
            }
        }
        protected override void OnLostFocus(FocusChangedEventArgs e) { base.OnLostFocus(e); }
        protected virtual void OnMaximumChanged(decimal oldValue, decimal newValue) { }
        protected virtual void OnMinimumChanged(decimal oldValue, decimal newValue) { }
        protected virtual void OnNumberFormatChanged(NumberFormatInfo oldValue, NumberFormatInfo newValue) { }
        protected virtual void OnTextChanged(string oldValue, string newValue) { }
        protected virtual void OnTextConverterChanged(IValueConverter oldValue, IValueConverter newValue) { }
        protected virtual void OnValueChanged(decimal? oldValue, decimal? newValue) { }
        protected virtual void RaiseValueChangedEvent(decimal? oldValue, decimal? newValue)
        {
            RaiseEvent(new NumericUpDownValueChangedEventArgs(ValueChangedEvent, oldValue, newValue));
        }
    }
}

namespace Avalonia.Controls.Shapes
{
    public abstract partial class Shape
    {
        private Geometry? _definingGeometry;
        private Geometry? _renderedGeometry;
        private Matrix _transform = Matrix.Identity;

        static Shape()
        {
            AffectsMeasure<Shape>(StretchProperty, StrokeThicknessProperty);
        }

        public Geometry? DefiningGeometry
        {
            get
            {
                if (_definingGeometry == null)
                {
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
                if (_renderedGeometry == null && DefiningGeometry != null)
                {
                    _renderedGeometry = DefiningGeometry.Clone();
                    if (_transform != Matrix.Identity)
                        _renderedGeometry.Transform = new MatrixTransform(_transform);
                }
                return _renderedGeometry;
            }
        }

        protected static void AffectsGeometry<TShape>(params AvaloniaProperty[] properties) where TShape : Shape
        {
            for (int i = 0; i < properties.Length; i++)
            {
                properties[i].Changed.AddClassHandler<TShape>(static (shape, _) => shape.InvalidateGeometry());
            }
        }

        protected void InvalidateGeometry()
        {
            if (_definingGeometry != null)
            {
                _definingGeometry.Changed -= OnGeometryChanged;
                _definingGeometry = null;
            }
            _renderedGeometry = null;
            InvalidateMeasure();
            InvalidateVisual();
        }

        internal static (Size size, Matrix transform) CalculateSizeAndTransform(Size availableSize, Rect shapeBounds, Stretch stretch)
        {
            double shapeW = shapeBounds.Width;
            double shapeH = shapeBounds.Height;
            double minX = shapeBounds.X;
            double minY = shapeBounds.Y;

            if (stretch == Stretch.None)
            {
                return (new Size(Math.Max(0, shapeBounds.Right), Math.Max(0, shapeBounds.Bottom)), Matrix.Identity);
            }

            if (shapeW <= 0 && shapeH <= 0)
                return (default, Matrix.Identity);

            double availW = double.IsInfinity(availableSize.Width) ? shapeW : availableSize.Width;
            double availH = double.IsInfinity(availableSize.Height) ? shapeH : availableSize.Height;

            double scaleX = shapeW > 0 ? availW / shapeW : 1.0;
            double scaleY = shapeH > 0 ? availH / shapeH : 1.0;

            if (double.IsInfinity(availableSize.Width))
                scaleX = double.IsInfinity(availableSize.Height) ? 1.0 : scaleY;
            else if (double.IsInfinity(availableSize.Height))
                scaleY = scaleX;

            switch (stretch)
            {
                case Stretch.Fill:
                    break;
                case Stretch.Uniform:
                    scaleX = scaleY = Math.Min(scaleX, scaleY);
                    break;
                case Stretch.UniformToFill:
                    scaleX = scaleY = Math.Max(scaleX, scaleY);
                    break;
            }

            double desiredW = Math.Min(availableSize.Width, shapeW * scaleX);
            double desiredH = Math.Min(availableSize.Height, shapeH * scaleY);
            if (double.IsInfinity(desiredW)) desiredW = shapeW * scaleX;
            if (double.IsInfinity(desiredH)) desiredH = shapeH * scaleY;

            var translate = (minX != 0 || minY != 0) ? Matrix.CreateTranslation(-minX, -minY) : Matrix.Identity;
            var scale = Matrix.CreateScale(scaleX, scaleY);
            var matrix = translate * scale;

            return (new Size(Math.Max(0, desiredW), Math.Max(0, desiredH)), matrix);
        }

        protected override Size MeasureOverride(Size availableSize)
        {
            if (DefiningGeometry is null)
                return default;

            // Ensure _renderedGeometry exists without mutating its existing Transform on measure
            if (_renderedGeometry == null)
                _renderedGeometry = DefiningGeometry.Clone();

            var bounds = DefiningGeometry.Bounds;
            var stroke = Stroke != null ? StrokeThickness : 0;
            var inflated = new Rect(bounds.X - stroke / 2, bounds.Y - stroke / 2, bounds.Width + stroke, bounds.Height + stroke);
            var (size, _) = CalculateSizeAndTransform(availableSize, inflated, Stretch);
            return size;
        }

        protected override Size ArrangeOverride(Size finalSize)
        {
            if (DefiningGeometry is null)
                return default;

            var bounds = DefiningGeometry.Bounds;
            var stroke = Stroke != null ? StrokeThickness : 0;
            var inflated = new Rect(bounds.X - stroke / 2, bounds.Y - stroke / 2, bounds.Width + stroke, bounds.Height + stroke);
            var (size, transform) = CalculateSizeAndTransform(finalSize, inflated, Stretch);

            _transform = transform;
            if (_renderedGeometry == null)
                _renderedGeometry = DefiningGeometry.Clone();

            if (_transform == Matrix.Identity)
                _renderedGeometry.Transform = null!;
            else
                _renderedGeometry.Transform = new MatrixTransform(_transform);

            return Stretch == Stretch.None ? size : finalSize;
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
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

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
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
        private Size _arrangedSize;

        static Rectangle()
        {
            StretchProperty.OverrideDefaultValue<Rectangle>(Stretch.Fill);
            AffectsGeometry<Rectangle>(RadiusXProperty, RadiusYProperty);
        }

        protected override Geometry CreateDefiningGeometry()
            => new RectangleGeometry(new Rect(_arrangedSize));

        protected override Size MeasureOverride(Size availableSize)
            => default;

        protected override Size ArrangeOverride(Size finalSize)
        {
            _arrangedSize = finalSize;
            InvalidateGeometry();
            return base.ArrangeOverride(finalSize);
        }
    }

    public partial class Ellipse
    {
        private Size _arrangedSize;

        static Ellipse()
        {
            StretchProperty.OverrideDefaultValue<Ellipse>(Stretch.Fill);
        }

        protected override Geometry CreateDefiningGeometry()
            => new EllipseGeometry(new Rect(_arrangedSize));

        protected override Size MeasureOverride(Size availableSize)
            => default;

        protected override Size ArrangeOverride(Size finalSize)
        {
            _arrangedSize = finalSize;
            InvalidateGeometry();
            return base.ArrangeOverride(finalSize);
        }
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
            StrokeThicknessProperty.OverrideDefaultValue<Polyline>(1.0);
            AffectsGeometry<Polyline>(PointsProperty, FillRuleProperty, FillProperty);
        }

        public Polyline()
        {
            SetValue(PointsProperty, new Points(), BindingPriority.Template);
        }

        private void OnPointsCollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
            => InvalidateGeometry();

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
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
            StrokeThicknessProperty.OverrideDefaultValue<Polygon>(1.0);
            AffectsGeometry<Polygon>(PointsProperty, FillRuleProperty);
        }

        public Polygon()
        {
            SetValue(PointsProperty, new Points(), BindingPriority.Template);
        }

        private void OnPointsCollectionChanged(object? sender, System.Collections.Specialized.NotifyCollectionChangedEventArgs e)
            => InvalidateGeometry();

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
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

        public ToggleButton()
        {
            UpdatePseudoClasses(IsChecked);
        }

        internal override bool ShouldBridgeNativeEvent(global::Avalonia.Interactivity.RoutedEvent routedEvent)
            => routedEvent != IsCheckedChangedEvent && base.ShouldBridgeNativeEvent(routedEvent);

        private void UpdatePseudoClasses(bool? isChecked)
        {
            PseudoClasses.Set(":checked", isChecked == true);
            PseudoClasses.Set(":unchecked", isChecked == false);
            PseudoClasses.Set(":indeterminate", isChecked == null);
        }

        protected override void OnClick()
        {
            Toggle();
            base.OnClick();
        }

        protected virtual void Toggle()
        {
            bool? next = IsChecked switch
            {
                true => IsThreeState ? null : false,
                false => true,
                null => false,
            };
            SetCurrentValue(IsCheckedProperty, next);
        }

        protected virtual void OnIsCheckedChanged(global::Avalonia.Interactivity.RoutedEventArgs e)
        {
            RaiseEvent(e);
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsCheckedProperty)
            {
                UpdatePseudoClasses(change.GetNewValue<bool?>());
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
