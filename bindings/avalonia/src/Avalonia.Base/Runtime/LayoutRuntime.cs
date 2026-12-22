#nullable enable
using Avalonia.VisualTree;

namespace Avalonia.Layout
{
    /// <summary>
    /// The layout is the one of FerroUI: this class asks it to measure and to arrange, and reads what it found.
    /// A class that overrides <see cref="MeasureOverride"/> or <see cref="ArrangeOverride"/> is called by it
    /// (<see cref="FerroHooks"/>), and the base implementations run the members of the FerroUI class.
    /// </summary>
    public partial class Layoutable
    {
        private static Size SizeOf(FerroSize size) => new(size.Width, size.Height);
        private static Size SizeOfPair((double Width, double Height) size) => new(size.Width, size.Height);

        public Size DesiredSize => SizeOf(FerroLayout.DesiredSize(Address));
        internal Size? PreviousMeasure => FerroLayout.PreviousMeasure(Address) is var measured && double.IsNaN(measured.Width) ? null : SizeOf(measured);
        internal Rect? PreviousArrange => FerroLayout.PreviousArrange(Address) is var arranged && double.IsNaN(arranged.Width) ? null : RectOf(arranged);
        public bool IsMeasureValid => FerroLayout.IsMeasureValid(Address);
        public bool IsArrangeValid => FerroLayout.IsArrangeValid(Address);

        internal override void ElementLayoutUpdated() => _extra?.LayoutUpdated?.Invoke(this, EventArgs.Empty);
        internal override void ElementEffectiveViewportChanged(in FerroRect viewport) => _extra?.EffectiveViewportChanged?.Invoke(this, new EffectiveViewportChangedEventArgs(RectOf(viewport)));

        internal ILayoutRoot? GetLayoutRoot() => VisualRoot as ILayoutRoot ?? this.FindAncestorOfType<ILayoutRoot>(includeSelf: true);

        public void UpdateLayout()
        {
            if (GetLayoutRoot() is { } root) root.LayoutManager.ExecuteLayoutPass();
            else FerroElementBridge.UpdateLayout(FerroHandle);
        }

        protected static void AffectsMeasure<T>(params AvaloniaProperty[] properties) where T : Layoutable => AvaloniaProperty.Affects<T>(properties, 1);
        protected static void AffectsArrange<T>(params AvaloniaProperty[] properties) where T : Layoutable => AvaloniaProperty.Affects<T>(properties, 2);
        public void InvalidateMeasure() => FerroNative.Invalidate(FerroHandle, 1);
        public void InvalidateArrange() => FerroNative.Invalidate(FerroHandle, 2);
        internal override void ElementMeasureInvalidated() => OnMeasureInvalidated();

        protected sealed override void OnVisualParentChanged(Visual? oldParent, Visual? newParent) => base.OnVisualParentChanged(oldParent, newParent);

        public void Measure(Size availableSize)
        {
            if (double.IsNaN(availableSize.Width) || double.IsNaN(availableSize.Height))
                throw new InvalidOperationException("Cannot call Measure using a size with NaN values.");
            FerroElementBridge.Measure(FerroHandle, availableSize.Width, availableSize.Height);
        }

        public void Arrange(Rect rect)
        {
            if (!double.IsFinite(rect.X + rect.Y + rect.Width + rect.Height))
                throw new InvalidOperationException("Cannot call Arrange using a rect with NaN or Infinity values.");
            FerroElementBridge.Arrange(FerroHandle, rect.X, rect.Y, rect.Width, rect.Height);
        }

        protected virtual Size MeasureCore(Size availableSize)
        {
            Measure(availableSize);
            return DesiredSize;
        }

        protected virtual void ArrangeCore(Rect finalRect) => Arrange(finalRect);

        protected virtual Size MeasureOverride(Size availableSize) => SizeOfPair(FerroElementBridge.BaseMeasure(FerroHandle, availableSize.Width, availableSize.Height));
        protected virtual Size ArrangeOverride(Size finalSize) => SizeOfPair(FerroElementBridge.BaseArrange(FerroHandle, finalSize.Width, finalSize.Height));
        internal override void ElementMeasure(double width, double height, out double measuredWidth, out double measuredHeight) => (measuredWidth, measuredHeight) = MeasureOverride(new Size(width, height));
        internal override void ElementArrange(double width, double height, out double arrangedWidth, out double arrangedHeight) => (arrangedWidth, arrangedHeight) = ArrangeOverride(new Size(width, height));
    }

    /// <summary>The layout manager of a root as .NET sees it: that of the FerroUI window the root is.</summary>
    internal sealed class FerroLayoutManager(Layoutable root, Func<Size>? size = null) : ILayoutManager
    {
        private EventHandler? _layoutUpdated;

        public event EventHandler? LayoutUpdated
        {
            add
            {
                if (_layoutUpdated is null) root.LayoutUpdated += Raise;
                _layoutUpdated += value;
            }
            remove
            {
                _layoutUpdated -= value;
                if (_layoutUpdated is null) root.LayoutUpdated -= Raise;
            }
        }

        private void Raise(object? sender, EventArgs e) => _layoutUpdated?.Invoke(this, e);

        public void ExecuteInitialLayoutPass()
        {
            var constraint = size?.Invoke() ?? Size.Infinity;
            root.Measure(constraint);
            root.Arrange(new Rect(
                0, 0,
                double.IsInfinity(constraint.Width) ? root.DesiredSize.Width : constraint.Width,
                double.IsInfinity(constraint.Height) ? root.DesiredSize.Height : constraint.Height));
            ExecuteLayoutPass();
        }

        public void ExecuteLayoutPass() => FerroElementBridge.UpdateLayout(root.FerroHandle);
        public void InvalidateMeasure(Layoutable control) => control?.InvalidateMeasure();
        public void InvalidateArrange(Layoutable control) => control?.InvalidateArrange();

        /// <summary>FerroUI knows the listeners of an element by the handlers of its event.</summary>
        public void RegisterEffectiveViewportListener(Layoutable control) { }
        public void UnregisterEffectiveViewportListener(Layoutable control) { }
        public void Dispose() { }
    }
}
