#nullable enable
using System;
using System.Collections.Generic;
using Avalonia.Controls;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Utilities;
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

    public partial class Layoutable
    {
        private Size _desiredSize;
        private bool _hasManagedDesiredSize;
        private bool _isMeasureValid;
        private bool _isArrangeValid;
        private Size? _previousMeasure;
        private Rect? _previousArrange;
        private EventHandler? _layoutUpdated;
        private ILayoutManager? _subscribedLayoutManager;
        private EventHandler<EffectiveViewportChangedEventArgs>? _effectiveViewportChanged;
        private ILayoutManager? _registeredViewportLayoutManager;

        static Layoutable()
        {
            AffectsMeasure<Layoutable>(
                WidthProperty,
                HeightProperty,
                MinWidthProperty,
                MinHeightProperty,
                MaxWidthProperty,
                MaxHeightProperty,
                MarginProperty,
                HorizontalAlignmentProperty,
                VerticalAlignmentProperty,
                UseLayoutRoundingProperty);
        }

        public Layoutable() { }

        internal Size? PreviousMeasure => _previousMeasure;
        internal Rect? PreviousArrange => _previousArrange;

        public Size DesiredSize
        {
            get
            {
                if (_hasManagedDesiredSize)
                    return _desiredSize;
                var h = FerroHandle;
                if (h != 0 && FerroNative.IsAvailable)
                {
                    var (w, hgt) = FerroBackendHost.GetElementDesiredSize(h);
                    if (w > 0 || hgt > 0)
                        return new Size(w, hgt);
                }
                return _desiredSize;
            }
            private set
            {
                _hasManagedDesiredSize = true;
                var old = _desiredSize;
                _desiredSize = value;
                SetDirectStoreValue(DesiredSizeProperty, value);
                if (old != value)
                    RaisePropertyChanged(DesiredSizeProperty, old, value);
            }
        }

        public bool IsMeasureValid => _isMeasureValid;
        public bool IsArrangeValid => _isArrangeValid;

        public event EventHandler? LayoutUpdated
        {
            add
            {
                bool wasNull = _layoutUpdated == null;
                _layoutUpdated += value;
                if (wasNull && _layoutUpdated != null)
                    SubscribeLayoutUpdatedIfAttached();
            }
            remove
            {
                _layoutUpdated -= value;
                if (_layoutUpdated == null)
                    UnsubscribeLayoutUpdated();
            }
        }

        public event EventHandler<EffectiveViewportChangedEventArgs>? EffectiveViewportChanged
        {
            add
            {
                bool wasNull = _effectiveViewportChanged == null;
                _effectiveViewportChanged += value;
                if (wasNull && _effectiveViewportChanged != null)
                    RegisterEffectiveViewportIfAttached();
            }
            remove
            {
                _effectiveViewportChanged -= value;
                if (_effectiveViewportChanged == null)
                    UnregisterEffectiveViewport();
            }
        }

        internal void RaiseEffectiveViewportChanged(EffectiveViewportChangedEventArgs e)
            => _effectiveViewportChanged?.Invoke(this, e);

        internal ILayoutRoot? GetLayoutRoot()
        {
            if (VisualRoot is ILayoutRoot vr) return vr;
            for (Visual? cur = this; cur != null; cur = cur.VisualParent)
                if (cur is ILayoutRoot lr) return lr;
            return null;
        }

        private ILayoutManager? GetLayoutManager() => GetLayoutRoot()?.LayoutManager;

        private void SubscribeLayoutUpdatedIfAttached()
        {
            if (_subscribedLayoutManager != null || _layoutUpdated == null) return;
            var lm = GetLayoutManager();
            if (lm != null)
            {
                _subscribedLayoutManager = lm;
                lm.LayoutUpdated += OnLayoutManagerLayoutUpdated;
            }
        }

        private void UnsubscribeLayoutUpdated()
        {
            if (_subscribedLayoutManager != null)
            {
                _subscribedLayoutManager.LayoutUpdated -= OnLayoutManagerLayoutUpdated;
                _subscribedLayoutManager = null;
            }
        }

        private void OnLayoutManagerLayoutUpdated(object? sender, EventArgs e)
            => _layoutUpdated?.Invoke(this, e);

        private void RegisterEffectiveViewportIfAttached()
        {
            if (_registeredViewportLayoutManager != null || _effectiveViewportChanged == null) return;
            var lm = GetLayoutManager();
            if (lm != null)
            {
                _registeredViewportLayoutManager = lm;
                lm.RegisterEffectiveViewportListener(this);
            }
        }

        private void UnregisterEffectiveViewport()
        {
            if (_registeredViewportLayoutManager != null)
            {
                _registeredViewportLayoutManager.UnregisterEffectiveViewportListener(this);
                _registeredViewportLayoutManager = null;
            }
        }

        protected static void AffectsMeasure<T>(params AvaloniaProperty[] properties) where T : Layoutable
        {
            for (int i = 0; i < properties.Length; i++)
            {
                properties[i].Changed.AddClassHandler<T>(static (control, _) => control.InvalidateMeasure());
            }
        }

        protected static void AffectsArrange<T>(params AvaloniaProperty[] properties) where T : Layoutable
        {
            for (int i = 0; i < properties.Length; i++)
            {
                properties[i].Changed.AddClassHandler<T>(static (control, _) => control.InvalidateArrange());
            }
        }

        public virtual void ApplyTemplate() { }

        internal virtual void ApplyTemplateForLayout() => ApplyTemplate();

        public void UpdateLayout() => GetLayoutManager()?.ExecuteLayoutPass();

        public void InvalidateMeasure()
        {
            if (!_isMeasureValid) return;
            _isMeasureValid = false;
            _isArrangeValid = false;
            GetLayoutManager()?.InvalidateMeasure(this);
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateMeasure(h);
            OnMeasureInvalidated();
        }

        public void InvalidateArrange()
        {
            if (!_isArrangeValid) return;
            _isArrangeValid = false;
            GetLayoutManager()?.InvalidateArrange(this);
            var h = FerroHandle;
            if (h != 0 && FerroNative.IsAvailable) FerroNative.InvalidateArrange(h);
        }

        protected virtual void OnMeasureInvalidated() { }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsVisibleProperty)
            {
                bool visible = change.NewValue is bool b && b;
                if (!visible)
                {
                    DesiredSize = default;
                    (VisualParent as Layoutable)?.InvalidateMeasure();
                }
                else
                {
                    InvalidateMeasure();
                    (VisualParent as Layoutable)?.InvalidateMeasure();
                }
            }
        }

        protected override void OnAttachedToVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTreeCore(e);
            SubscribeLayoutUpdatedIfAttached();
            RegisterEffectiveViewportIfAttached();
        }

        protected override void OnDetachedFromVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            UnsubscribeLayoutUpdated();
            UnregisterEffectiveViewport();
            base.OnDetachedFromVisualTreeCore(e);
        }

        protected sealed override void OnVisualParentChanged(Visual oldParent, Visual newParent)
        {
            base.OnVisualParentChanged(oldParent, newParent);
            if (oldParent is Layoutable oldL)
                oldL.InvalidateMeasure();
            if (newParent is Layoutable newL)
            {
                newL.InvalidateMeasure();
            }
            else if (oldParent != null)
            {
                LayoutHelper.InvalidateSelfAndChildrenMeasure(this);
            }
        }

        public void Measure(Size availableSize)
        {
            if (double.IsNaN(availableSize.Width) || double.IsNaN(availableSize.Height))
                throw new InvalidOperationException("Cannot call Measure using a size with NaN values.");

            EnsureStylingUpToDate();

            if (!IsVisible)
            {
                _previousMeasure = availableSize;
                DesiredSize = default;
                _isMeasureValid = true;
                return;
            }

            if (_isMeasureValid && _previousMeasure == availableSize)
                return;

            ApplyTemplateForLayout();
            _previousMeasure = availableSize;

            var desired = MeasureCore(availableSize);

            if (double.IsNaN(desired.Width) || double.IsNaN(desired.Height) ||
                double.IsInfinity(desired.Width) || double.IsInfinity(desired.Height))
            {
                throw new InvalidOperationException($"Invalid DesiredSize returned by MeasureCore: {desired}");
            }

            _isMeasureValid = true;

            if (desired != _desiredSize || !_hasManagedDesiredSize)
            {
                DesiredSize = desired;
                _isArrangeValid = false;
            }
        }

        public void Arrange(Rect rect)
        {
            if (double.IsNaN(rect.X) || double.IsNaN(rect.Y) || double.IsNaN(rect.Width) || double.IsNaN(rect.Height) ||
                double.IsInfinity(rect.X) || double.IsInfinity(rect.Y) || double.IsInfinity(rect.Width) || double.IsInfinity(rect.Height))
            {
                throw new InvalidOperationException("Cannot call Arrange using a rect with NaN or Infinity values.");
            }

            if (!IsVisible)
            {
                _previousArrange = rect;
                return;
            }

            if (!_isMeasureValid)
                Measure(_previousMeasure ?? rect.Size);

            if (_isArrangeValid && _previousArrange == rect)
                return;

            _previousArrange = rect;
            _isArrangeValid = true;
            ArrangeCore(rect);
        }

        protected virtual Size MeasureCore(Size availableSize)
        {
            bool useLayoutRounding = UseLayoutRounding;
            double scale = useLayoutRounding ? LayoutHelper.GetLayoutScale(this) : 1.0;

            var margin = useLayoutRounding ? LayoutHelper.RoundLayoutThickness(Margin, scale) : Margin;
            var constrained = LayoutHelper.ApplyLayoutConstraints(this, availableSize.Deflate(margin));

            var measured = MeasureOverride(constrained);

            double width = measured.Width;
            double height = measured.Height;

            if (!double.IsNaN(Width)) width = Width;
            width = Math.Min(width, MaxWidth);
            width = Math.Max(width, MinWidth);

            if (!double.IsNaN(Height)) height = Height;
            height = Math.Min(height, MaxHeight);
            height = Math.Max(height, MinHeight);

            if (useLayoutRounding)
            {
                var rounded = LayoutHelper.RoundLayoutSizeUp(new Size(width, height), scale);
                width = rounded.Width;
                height = rounded.Height;
            }

            var inflated = new Size(width, height).Inflate(margin);
            double finalW = Math.Max(0, Math.Min(inflated.Width, availableSize.Width));
            double finalH = Math.Max(0, Math.Min(inflated.Height, availableSize.Height));
            return new Size(finalW, finalH);
        }

        protected virtual Size MeasureOverride(Size availableSize)
        {
            double w = 0, h = 0;
            var children = VisualChildren;
            for (int i = 0; i < children.Count; i++)
            {
                if (children[i] is Layoutable child)
                {
                    child.Measure(availableSize);
                    w = Math.Max(w, child.DesiredSize.Width);
                    h = Math.Max(h, child.DesiredSize.Height);
                }
            }
            return new Size(w, h);
        }

        protected virtual void ArrangeCore(Rect finalRect)
        {
            bool useLayoutRounding = UseLayoutRounding;
            double scale = useLayoutRounding ? LayoutHelper.GetLayoutScale(this) : 1.0;

            var margin = useLayoutRounding ? LayoutHelper.RoundLayoutThickness(Margin, scale) : Margin;
            var originX = finalRect.X + margin.Left;
            var originY = finalRect.Y + margin.Top;
            var availableSizeMinusMargins = new Size(
                Math.Max(0, finalRect.Width - margin.Left - margin.Right),
                Math.Max(0, finalRect.Height - margin.Top - margin.Bottom));

            var size = availableSizeMinusMargins;
            var desiredMinusMargin = new Size(
                Math.Max(0, DesiredSize.Width - margin.Left - margin.Right),
                Math.Max(0, DesiredSize.Height - margin.Top - margin.Bottom));

            if (HorizontalAlignment != HorizontalAlignment.Stretch)
                size = new Size(Math.Min(size.Width, desiredMinusMargin.Width), size.Height);
            if (VerticalAlignment != VerticalAlignment.Stretch)
                size = new Size(size.Width, Math.Min(size.Height, desiredMinusMargin.Height));

            size = LayoutHelper.ApplyLayoutConstraints(this, size);

            if (useLayoutRounding)
                size = LayoutHelper.RoundLayoutSizeUp(size, scale);

            var arranged = ArrangeOverride(size);

            if (useLayoutRounding)
                arranged = LayoutHelper.RoundLayoutSizeUp(arranged, scale);

            switch (HorizontalAlignment)
            {
                case HorizontalAlignment.Center:
                    originX += (availableSizeMinusMargins.Width - arranged.Width) / 2.0;
                    break;
                case HorizontalAlignment.Right:
                    originX += availableSizeMinusMargins.Width - arranged.Width;
                    break;
                case HorizontalAlignment.Stretch:
                    if (arranged.Width < availableSizeMinusMargins.Width)
                        originX += (availableSizeMinusMargins.Width - arranged.Width) / 2.0;
                    break;
            }

            switch (VerticalAlignment)
            {
                case VerticalAlignment.Center:
                    originY += (availableSizeMinusMargins.Height - arranged.Height) / 2.0;
                    break;
                case VerticalAlignment.Bottom:
                    originY += availableSizeMinusMargins.Height - arranged.Height;
                    break;
                case VerticalAlignment.Stretch:
                    if (arranged.Height < availableSizeMinusMargins.Height)
                        originY += (availableSizeMinusMargins.Height - arranged.Height) / 2.0;
                    break;
            }

            if (useLayoutRounding)
            {
                originX = LayoutHelper.RoundLayoutValue(originX, scale);
                originY = LayoutHelper.RoundLayoutValue(originY, scale);
            }

            Bounds = new Rect(originX, originY, arranged.Width, arranged.Height);
        }

        protected virtual Size ArrangeOverride(Size finalSize)
        {
            var rect = new Rect(finalSize);
            var children = VisualChildren;
            for (int i = 0; i < children.Count; i++)
            {
                if (children[i] is Layoutable child)
                    child.Arrange(rect);
            }
            return finalSize;
        }
    }

    internal interface ILayoutRoot
    {
        double LayoutScaling { get; }
        ILayoutManager LayoutManager { get; }
        Layoutable? RootVisual { get; }
    }

    internal sealed class FerroLayoutManager : ILayoutManager
    {
        private readonly Layoutable _root;
        private readonly Func<Size>? _sizeProvider;
        private readonly HashSet<Layoutable> _measureQueue = new();
        private readonly HashSet<Layoutable> _arrangeQueue = new();
        private readonly List<Layoutable> _viewportListeners = new();
        private readonly Dictionary<Layoutable, Rect> _lastViewports = new();
        private bool _inLayoutPass;

        public FerroLayoutManager(Layoutable root, Func<Size>? sizeProvider = null)
        {
            _root = root;
            _sizeProvider = sizeProvider;
        }

        public event EventHandler? LayoutUpdated;

        public void ExecuteInitialLayoutPass()
        {
            _measureQueue.Add(_root);
            _arrangeQueue.Add(_root);
            ExecuteLayoutPass();
        }

        public void ExecuteLayoutPass()
        {
            if (_inLayoutPass) return;
            _inLayoutPass = true;
            try
            {
                for (int pass = 0; pass < 10; pass++)
                {
                    PrepareSubtree(_root, new HashSet<StyledElement>());

                    if (!_root.IsMeasureValid || _measureQueue.Contains(_root))
                    {
                        _measureQueue.Remove(_root);
                        var sz = ResolveRootMeasureSize();
                        _root.Measure(sz);
                        if (!_root.IsArrangeValid)
                            _arrangeQueue.Add(_root);
                    }

                    // Process any remaining invalidated descendants in measure queue
                    int guard = 0;
                    while (_measureQueue.Count > 0 && guard++ < 64)
                    {
                        var batch = new List<Layoutable>(_measureQueue);
                        _measureQueue.Clear();
                        for (int i = 0; i < batch.Count; i++)
                        {
                            var ctrl = batch[i];
                            if (ctrl.IsMeasureValid) continue;
                            var oldDesired = ctrl.DesiredSize;
                            var constraint = ReferenceEquals(ctrl, _root)
                                ? ResolveRootMeasureSize()
                                : (ctrl.PreviousMeasure ?? Size.Infinity);
                            ctrl.Measure(constraint);
                            if (ctrl.DesiredSize != oldDesired && ctrl.VisualParent is Layoutable parent)
                            {
                                parent.InvalidateMeasure();
                                _measureQueue.Add(parent);
                            }
                            else
                            {
                                _arrangeQueue.Add(ctrl);
                            }
                        }
                    }

                    if (!_root.IsArrangeValid || _arrangeQueue.Contains(_root))
                    {
                        _arrangeQueue.Remove(_root);
                        var rootMeasure = ResolveRootMeasureSize();
                        var prevArr = _root.PreviousArrange;
                        double arrW = double.IsInfinity(rootMeasure.Width)
                            ? _root.DesiredSize.Width
                            : (prevArr.HasValue && prevArr.Value.Width > 0 ? prevArr.Value.Width : _root.DesiredSize.Width);
                        double arrH = double.IsInfinity(rootMeasure.Height)
                            ? _root.DesiredSize.Height
                            : (prevArr.HasValue && prevArr.Value.Height > 0 ? prevArr.Value.Height : _root.DesiredSize.Height);
                        var arrangeRect = new Rect(prevArr?.X ?? 0, prevArr?.Y ?? 0, arrW, arrH);
                        _root.Arrange(arrangeRect);
                    }

                    guard = 0;
                    while (_arrangeQueue.Count > 0 && guard++ < 64)
                    {
                        var batch = new List<Layoutable>(_arrangeQueue);
                        _arrangeQueue.Clear();
                        for (int i = 0; i < batch.Count; i++)
                        {
                            var ctrl = batch[i];
                            if (ctrl.IsArrangeValid) continue;
                            if (ctrl.PreviousArrange.HasValue)
                                ctrl.Arrange(ctrl.PreviousArrange.Value);
                            else if (ReferenceEquals(ctrl, _root))
                                ctrl.Arrange(new Rect(_root.DesiredSize));
                        }
                    }

                    // Raise EffectiveViewportChanged notifications before LayoutUpdated;
                    // if a listener invalidates layout, re-run pass before LayoutUpdated!
                    RaiseEffectiveViewportChanged();

                    if (_measureQueue.Count == 0 && _arrangeQueue.Count == 0 && _root.IsMeasureValid && _root.IsArrangeValid)
                        break;
                }
            }
            finally
            {
                _inLayoutPass = false;
            }

            LayoutNative();
            LayoutUpdated?.Invoke(this, EventArgs.Empty);
        }

        /// <summary>Brings the native layout of a root that is shown up to date: the sizes an application reads after
        /// a forced pass are its sizes.</summary>
        private void LayoutNative()
        {
            var handle = _root.FerroHandle;
            if (handle == 0 || !FerroNative.IsAvailable) return;
            var (_, _, width, height) = FerroBackendHost.GetElementBounds(handle);
            if (width > 0 && height > 0) FerroNative.ElementUpdateLayout(handle);
        }

        private Size ResolveRootMeasureSize()
        {
            if (!double.IsNaN(_root.Width) || !double.IsNaN(_root.Height))
            {
                var fallback = _sizeProvider != null ? _sizeProvider() : Size.Infinity;
                return new Size(
                    double.IsNaN(_root.Width) ? fallback.Width : _root.Width,
                    double.IsNaN(_root.Height) ? fallback.Height : _root.Height);
            }
            return _sizeProvider != null ? _sizeProvider() : Size.Infinity;
        }

        private void RaiseEffectiveViewportChanged()
        {
            if (_viewportListeners.Count == 0) return;
            var snapshot = _viewportListeners.ToArray();
            for (int i = 0; i < snapshot.Length; i++)
            {
                var listener = snapshot[i];
                if (!ReferenceEquals(listener.VisualRoot, _root)) continue;
                var vp = ComputeEffectiveViewport(listener);
                if (!_lastViewports.TryGetValue(listener, out var prev) || prev != vp)
                {
                    _lastViewports[listener] = vp;
                    listener.RaiseEffectiveViewportChanged(new EffectiveViewportChangedEventArgs(vp));
                }
            }
        }

        private Rect ComputeEffectiveViewport(Layoutable target)
        {
            // Build chain from root down to target
            var chain = new List<Visual>(8);
            for (Visual? cur = target; cur != null; cur = cur.VisualParent)
            {
                chain.Add(cur);
                if (ReferenceEquals(cur, _root)) break;
            }
            chain.Reverse();

            // Start with root bounds in root's own coordinate space
            var viewport = new Rect(default, _root.Bounds.Size);

            for (int i = 1; i < chain.Count; i++)
            {
                var node = chain[i];
                if (!node.IsVisible)
                    return default;

                if (i == chain.Count - 1)
                {
                    var b = node.Bounds;
                    viewport = new Rect(viewport.X - b.X, viewport.Y - b.Y, viewport.Width, viewport.Height);
                }
                else
                {
                    var localToParent = node.GetVisualMatrixToParent();
                    if (!localToParent.TryInvert(out var parentToLocal))
                        return default;
                    viewport = viewport.TransformToAABB(parentToLocal);
                }

                if (node.ClipToBounds)
                {
                    viewport = viewport.Intersect(new Rect(default, node.Bounds.Size));
                }
            }

            return viewport;
        }

        private static void PrepareSubtree(StyledElement element, HashSet<StyledElement> visited)
        {
            if (!visited.Add(element)) return;
            element.EnsureStylingUpToDate();
            if (element is Layoutable layoutable)
                layoutable.ApplyTemplateForLayout();

            if (element is Visual v)
            {
                var vc = v.VisualChildren;
                for (int i = 0; i < vc.Count; i++)
                    PrepareSubtree(vc[i], visited);
            }
            var lc = ((ILogical)element).LogicalChildren;
            for (int i = 0; i < lc.Count; i++)
            {
                if (lc[i] is StyledElement child)
                    PrepareSubtree(child, visited);
            }
        }

        public void InvalidateMeasure(Layoutable control)
        {
            if (control != null) _measureQueue.Add(control);
        }

        public void InvalidateArrange(Layoutable control)
        {
            if (control != null) _arrangeQueue.Add(control);
        }

        public void RegisterEffectiveViewportListener(Layoutable control)
        {
            if (control != null && !_viewportListeners.Contains(control))
                _viewportListeners.Add(control);
        }

        public void UnregisterEffectiveViewportListener(Layoutable control)
        {
            if (control != null)
            {
                _viewportListeners.Remove(control);
                _lastViewports.Remove(control);
            }
        }

        public void Dispose()
        {
            _measureQueue.Clear();
            _arrangeQueue.Clear();
            _viewportListeners.Clear();
            _lastViewports.Clear();
        }
    }
}
