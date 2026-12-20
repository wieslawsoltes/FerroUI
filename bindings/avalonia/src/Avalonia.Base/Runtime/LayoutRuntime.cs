#nullable enable
using System;
using System.Collections.Generic;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Layout
{
    public partial class EffectiveViewportChangedEventArgs
    {
        public EffectiveViewportChangedEventArgs(Rect effectiveViewport)
        {
            EffectiveViewport = effectiveViewport;
        }

        protected internal EffectiveViewportChangedEventArgs() { }

        public Rect EffectiveViewport { get; }
    }

    public static partial class LayoutInformation
    {
        public static Rect? GetPreviousArrangeBounds(Layoutable control)
            => control?.PreviousArrange;

        public static Size? GetPreviousMeasureConstraint(Layoutable control)
            => control?.PreviousMeasure;
    }

    internal readonly struct MinMax
    {
        public double MinWidth { get; }
        public double MaxWidth { get; }
        public double MinHeight { get; }
        public double MaxHeight { get; }

        public MinMax(Layoutable e)
        {
            MaxHeight = e.MaxHeight;
            MinHeight = e.MinHeight;
            double h = e.Height;

            double height = double.IsNaN(h) ? double.PositiveInfinity : h;
            MaxHeight = Math.Max(Math.Min(height, MaxHeight), MinHeight);

            height = double.IsNaN(h) ? 0.0 : h;
            MinHeight = Math.Max(Math.Min(MaxHeight, height), MinHeight);

            MaxWidth = e.MaxWidth;
            MinWidth = e.MinWidth;
            double w = e.Width;

            double width = double.IsNaN(w) ? double.PositiveInfinity : w;
            MaxWidth = Math.Max(Math.Min(width, MaxWidth), MinWidth);

            width = double.IsNaN(w) ? 0.0 : w;
            MinWidth = Math.Max(Math.Min(MaxWidth, width), MinWidth);
        }
    }

    public static partial class LayoutHelper
    {
        public static double LayoutEpsilon { get; } = 0.00000153;

        public static Size ApplyLayoutConstraints(Layoutable control, Size constraints)
            => ApplyLayoutConstraints(new MinMax(control), constraints);

        internal static Size ApplyLayoutConstraints(MinMax minMax, Size constraints)
            => new(
                Math.Max(minMax.MinWidth, Math.Min(minMax.MaxWidth, constraints.Width)),
                Math.Max(minMax.MinHeight, Math.Min(minMax.MaxHeight, constraints.Height)));

        public static Size MeasureChild(Layoutable? control, Size availableSize, Thickness padding, Thickness borderThickness)
        {
            if (IsParentLayoutRounded(control, out double scale))
            {
                padding = RoundLayoutThickness(padding, scale);
                borderThickness = RoundLayoutThickness(borderThickness, scale);
            }
            var total = padding + borderThickness;
            if (control != null)
            {
                control.Measure(availableSize.Deflate(total));
                return control.DesiredSize.Inflate(total);
            }
            return new Size().Inflate(total);
        }

        public static Size MeasureChild(Layoutable? control, Size availableSize, Thickness padding)
        {
            if (IsParentLayoutRounded(control, out double scale))
                padding = RoundLayoutThickness(padding, scale);
            if (control != null)
            {
                control.Measure(availableSize.Deflate(padding));
                return control.DesiredSize.Inflate(padding);
            }
            return new Size(padding.Left + padding.Right, padding.Bottom + padding.Top);
        }

        public static Size ArrangeChild(Layoutable? child, Size availableSize, Thickness padding, Thickness borderThickness)
        {
            if (IsParentLayoutRounded(child, out double scale))
            {
                padding = RoundLayoutThickness(padding, scale);
                borderThickness = RoundLayoutThickness(borderThickness, scale);
            }
            child?.Arrange(new Rect(availableSize).Deflate(padding + borderThickness));
            return availableSize;
        }

        public static Size ArrangeChild(Layoutable? child, Size availableSize, Thickness padding)
        {
            if (IsParentLayoutRounded(child, out double scale))
                padding = RoundLayoutThickness(padding, scale);
            child?.Arrange(new Rect(availableSize).Deflate(padding));
            return availableSize;
        }

        private static bool IsParentLayoutRounded(Layoutable? child, out double scale)
        {
            var layoutableParent = child?.VisualParent as Layoutable;
            if (layoutableParent == null || !layoutableParent.UseLayoutRounding)
            {
                scale = 1.0;
                return false;
            }
            scale = GetLayoutScale(layoutableParent);
            return true;
        }

        public static void InvalidateSelfAndChildrenMeasure(Layoutable control)
        {
            if (control is null) return;
            InnerInvalidateMeasure(control);
            static void InnerInvalidateMeasure(Visual target)
            {
                if (target is Layoutable l)
                    l.InvalidateMeasure();
                var children = target.VisualChildren;
                for (int i = 0; i < children.Count; i++)
                    InnerInvalidateMeasure(children[i]);
            }
        }

        public static double GetLayoutScale(Layoutable control)
            => control?.GetLayoutRoot()?.LayoutScaling ?? 1.0;

        public static Size RoundLayoutSizeUp(Size size, double dpiScale)
        {
            if (dpiScale == 1.0)
                return new Size(Math.Ceiling(size.Width), Math.Ceiling(size.Height));
            return new Size(
                Math.Ceiling(RoundTo8Digits(size.Width) * dpiScale) / dpiScale,
                Math.Ceiling(RoundTo8Digits(size.Height) * dpiScale) / dpiScale);
        }

        public static Thickness RoundLayoutThickness(Thickness thickness, double dpiScale)
        {
            if (dpiScale == 1.0)
                return new Thickness(
                    Math.Round(thickness.Left),
                    Math.Round(thickness.Top),
                    Math.Round(thickness.Right),
                    Math.Round(thickness.Bottom));
            return new Thickness(
                Math.Round(thickness.Left * dpiScale) / dpiScale,
                Math.Round(thickness.Top * dpiScale) / dpiScale,
                Math.Round(thickness.Right * dpiScale) / dpiScale,
                Math.Round(thickness.Bottom * dpiScale) / dpiScale);
        }

        public static Point RoundLayoutPoint(Point point, double dpiScale)
        {
            if (dpiScale == 1.0)
                return new Point(Math.Round(point.X), Math.Round(point.Y));
            return new Point(
                Math.Round(point.X * dpiScale) / dpiScale,
                Math.Round(point.Y * dpiScale) / dpiScale);
        }

        public static double RoundLayoutValue(double value, double dpiScale)
        {
            if (dpiScale == 1.0)
                return Math.Round(value);
            return Math.Round(value * dpiScale) / dpiScale;
        }

        public static double RoundLayoutValueUp(double value, double dpiScale)
        {
            if (dpiScale == 1.0)
                return Math.Ceiling(value);
            return Math.Ceiling(RoundTo8Digits(value) * dpiScale) / dpiScale;
        }

        private static double RoundTo8Digits(double value)
            => Math.Round(value, 8, MidpointRounding.AwayFromZero);
    }

    /// <summary>
    /// The layout is the one of FerroUI: this class asks it to measure and to arrange, and reads what it found.
    /// A class that overrides <see cref="MeasureOverride"/> or <see cref="ArrangeOverride"/> is called by it
    /// (<see cref="Visual.Hooks"/>), and the base implementations run the members of the FerroUI class.
    /// </summary>
    public partial class Layoutable
    {
        private EventHandler? _layoutUpdated;
        private EventHandler<EffectiveViewportChangedEventArgs>? _effectiveViewportChanged;

        public Layoutable() { }

        private FerroLayoutInfo Info
        {
            get
            {
                var h = FerroHandle;
                return h != 0 && FerroNative.IsAvailable ? FerroElementBridge.LayoutInfo(h) : default;
            }
        }

        internal Size? PreviousMeasure
        {
            get
            {
                var info = Info;
                return double.IsNaN(info.PreviousMeasureWidth) ? null : new Size(info.PreviousMeasureWidth, info.PreviousMeasureHeight);
            }
        }

        internal Rect? PreviousArrange
        {
            get
            {
                var r = Info.PreviousArrange;
                return double.IsNaN(r.X) ? null : new Rect(r.X, r.Y, r.Width, r.Height);
            }
        }

        public Size DesiredSize
        {
            get
            {
                var info = Info;
                return new Size(info.DesiredWidth, info.DesiredHeight);
            }
        }

        public bool IsMeasureValid => Info.IsMeasureValid;
        public bool IsArrangeValid => Info.IsArrangeValid;

        public event EventHandler? LayoutUpdated
        {
            add
            {
                if (_layoutUpdated == null) SetLayoutEvents(FerroElementBridge.SetLayoutUpdatedEvents, true);
                _layoutUpdated += value;
            }
            remove
            {
                _layoutUpdated -= value;
                if (_layoutUpdated == null) SetLayoutEvents(FerroElementBridge.SetLayoutUpdatedEvents, false);
            }
        }

        public event EventHandler<EffectiveViewportChangedEventArgs>? EffectiveViewportChanged
        {
            add
            {
                if (_effectiveViewportChanged == null) SetLayoutEvents(FerroElementBridge.SetEffectiveViewportEvents, true);
                _effectiveViewportChanged += value;
            }
            remove
            {
                _effectiveViewportChanged -= value;
                if (_effectiveViewportChanged == null) SetLayoutEvents(FerroElementBridge.SetEffectiveViewportEvents, false);
            }
        }

        private void SetLayoutEvents(Action<ulong, bool> set, bool on)
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            EnsureElement(h);
            set(h, on);
        }

        private protected override void OnElementLayoutUpdated() => _layoutUpdated?.Invoke(this, EventArgs.Empty);

        private protected override void OnElementEffectiveViewportChanged(Rect viewport)
            => _effectiveViewportChanged?.Invoke(this, new EffectiveViewportChangedEventArgs(viewport));

        internal ILayoutRoot? GetLayoutRoot()
        {
            if (VisualRoot is ILayoutRoot vr) return vr;
            for (Visual? cur = this; cur != null; cur = cur.VisualParent)
                if (cur is ILayoutRoot lr) return lr;
            return null;
        }

        protected static void AffectsMeasure<T>(params AvaloniaProperty[] properties) where T : Layoutable
        {
            for (int i = 0; i < properties.Length; i++)
                properties[i].Changed.AddClassHandler<T>(static (control, _) => control.InvalidateMeasure());
        }

        protected static void AffectsArrange<T>(params AvaloniaProperty[] properties) where T : Layoutable
        {
            for (int i = 0; i < properties.Length; i++)
                properties[i].Changed.AddClassHandler<T>(static (control, _) => control.InvalidateArrange());
        }

        public virtual void ApplyTemplate() { }

        public void UpdateLayout()
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            if (GetLayoutRoot() is { } root) root.LayoutManager.ExecuteLayoutPass();
            else FerroElementBridge.UpdateLayout(h);
        }

        public void InvalidateMeasure()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateMeasure(h);
        }

        public void InvalidateArrange()
        {
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateArrange(h);
        }

        protected virtual void OnMeasureInvalidated() { }

        private protected override void OnElementMeasureInvalidated() => OnMeasureInvalidated();

        protected override void OnAttachedToVisualTreeCore(VisualTreeAttachmentEventArgs e) => base.OnAttachedToVisualTreeCore(e);
        protected override void OnDetachedFromVisualTreeCore(VisualTreeAttachmentEventArgs e) => base.OnDetachedFromVisualTreeCore(e);
        protected sealed override void OnVisualParentChanged(Visual oldParent, Visual newParent) => base.OnVisualParentChanged(oldParent, newParent);

        public void Measure(Size availableSize)
        {
            if (double.IsNaN(availableSize.Width) || double.IsNaN(availableSize.Height))
                throw new InvalidOperationException("Cannot call Measure using a size with NaN values.");
            EnsureStylingUpToDate();
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.Measure(h, availableSize.Width, availableSize.Height);
        }

        public void Arrange(Rect rect)
        {
            if (!IsFinite(rect.X) || !IsFinite(rect.Y) || !IsFinite(rect.Width) || !IsFinite(rect.Height))
                throw new InvalidOperationException("Cannot call Arrange using a rect with NaN or Infinity values.");
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.Arrange(h, rect.X, rect.Y, rect.Width, rect.Height);

            static bool IsFinite(double value) => double.IsFinite(value);
        }

        protected virtual Size MeasureCore(Size availableSize)
        {
            Measure(availableSize);
            return DesiredSize;
        }

        protected virtual void ArrangeCore(Rect finalRect) => Arrange(finalRect);

        protected virtual Size MeasureOverride(Size availableSize)
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return default;
            var (width, height) = FerroElementBridge.BaseMeasure(h, availableSize.Width, availableSize.Height);
            return new Size(width, height);
        }

        protected virtual Size ArrangeOverride(Size finalSize)
        {
            var h = FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return finalSize;
            var (width, height) = FerroElementBridge.BaseArrange(h, finalSize.Width, finalSize.Height);
            return new Size(width, height);
        }

        private protected override Size MeasureElement(Size availableSize) => MeasureOverride(availableSize);
        private protected override Size ArrangeElement(Size finalSize) => ArrangeOverride(finalSize);
    }

    internal interface ILayoutRoot
    {
        double LayoutScaling { get; }
        ILayoutManager LayoutManager { get; }
        Layoutable? RootVisual { get; }
    }

    /// <summary>The layout manager of a root as .NET sees it: that of the FerroUI window the root is.</summary>
    internal sealed class FerroLayoutManager(Layoutable root, Func<Size>? size = null) : ILayoutManager
    {
        private int _handlers;
        private EventHandler? _layoutUpdated;

        public event EventHandler? LayoutUpdated
        {
            add
            {
                _layoutUpdated += value;
                if (_handlers++ == 0) root.LayoutUpdated += Raise;
            }
            remove
            {
                _layoutUpdated -= value;
                if (--_handlers == 0) root.LayoutUpdated -= Raise;
            }
        }

        private void Raise(object? sender, EventArgs e) => _layoutUpdated?.Invoke(this, e);

        public void ExecuteInitialLayoutPass()
        {
            var h = root.FerroHandle;
            if (h == 0 || !FerroNative.IsAvailable) return;
            var constraint = size?.Invoke() ?? Size.Infinity;
            root.Measure(constraint);
            var arranged = new Size(
                double.IsInfinity(constraint.Width) ? root.DesiredSize.Width : constraint.Width,
                double.IsInfinity(constraint.Height) ? root.DesiredSize.Height : constraint.Height);
            root.Arrange(new Rect(arranged));
            FerroElementBridge.UpdateLayout(h);
        }

        public void ExecuteLayoutPass()
        {
            var h = root.FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroElementBridge.UpdateLayout(h);
        }

        public void InvalidateMeasure(Layoutable control) => control?.InvalidateMeasure();
        public void InvalidateArrange(Layoutable control) => control?.InvalidateArrange();

        /// <summary>FerroUI knows the listeners of an element by the handlers of its event.</summary>
        public void RegisterEffectiveViewportListener(Layoutable control) { }
        public void UnregisterEffectiveViewportListener(Layoutable control) { }

        public void Dispose() => _layoutUpdated = null;
    }
}
