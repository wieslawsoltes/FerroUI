#nullable enable
using System;
using System.Collections.Specialized;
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
    [global::FerroUI.Avalonia.Interop.FerroHears]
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
    /// <summary>FerroUI has the geometry of its shapes, and draws them. One an application defines is drawn as a path of its geometry.</summary>
    public abstract partial class Shape
    {
        protected override long FerroTypeId => FerroIds.Types.Path;

        private bool IsOwnShape => OwnAssemblies.Contains(GetType()) || this is Path or Rectangle or Ellipse or Line or Polyline or Polygon;

        protected static void AffectsGeometry<TShape>(params AvaloniaProperty[] properties) where TShape : Shape
        {
            foreach (var property in properties) property.Changed.AddClassHandler<TShape>(static (shape, _) => shape.InvalidateGeometry());
        }

        protected void InvalidateGeometry()
        {
            if (IsOwnShape) InvalidateMeasure();
            else if (FerroHandle != 0 && VisualRoot != null && FerroNative.IsAvailable) Path.DataProperty.SyncTo(this, CreateDefiningGeometry());
        }

        protected override void OnAttachedToVisualTree(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTree(e);
            if (!IsOwnShape) InvalidateGeometry();
        }

        /// <summary>FerroUI has a copy of the points, which it gets again when one changes.</summary>
        private protected void FollowPoints(AvaloniaPropertyChangedEventArgs change, AvaloniaProperty points)
        {
            if (change.Property != points) return;
            if (change.OldValue is INotifyCollectionChanged before) before.CollectionChanged -= OnPointsChanged;
            if (change.NewValue is INotifyCollectionChanged now) now.CollectionChanged += OnPointsChanged;
        }

        private void OnPointsChanged(object? sender, NotifyCollectionChangedEventArgs e) => (this is Polygon ? (AvaloniaProperty)Polygon.PointsProperty : Polyline.PointsProperty).SyncTo(this, sender);
    }

    public partial class Path
    {
        protected override Geometry CreateDefiningGeometry() => Data;
    }

    public partial class Rectangle
    {
        protected override Geometry CreateDefiningGeometry() => DefiningGeometry!;
    }

    public partial class Ellipse
    {
        protected override Geometry CreateDefiningGeometry() => DefiningGeometry!;
    }

    public partial class Line
    {
        protected override Geometry CreateDefiningGeometry() => DefiningGeometry!;
    }

    public partial class Polyline
    {
        public Polyline() => SetValue(PointsProperty, new Points(), BindingPriority.Template);
        protected override Geometry CreateDefiningGeometry() => DefiningGeometry!;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            FollowPoints(change, PointsProperty);
        }
    }

    public partial class Polygon
    {
        public Polygon() => SetValue(PointsProperty, new Points(), BindingPriority.Template);
        protected override Geometry CreateDefiningGeometry() => DefiningGeometry!;

        private protected override void OnOwnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnOwnPropertyChanged(change);
            FollowPoints(change, PointsProperty);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    [global::FerroUI.Avalonia.Interop.FerroHears("IsChecked")]
    public partial class ToggleButton
    {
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
