#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;

namespace Avalonia.Media
{
    public partial class PolylineGeometry
    {
        public static readonly StyledProperty<bool> IsFilledProperty =
            AvaloniaProperty.Register<PolylineGeometry, bool>(nameof(IsFilled));

        public static readonly DirectProperty<PolylineGeometry, IList<Point>> PointsProperty =
            AvaloniaProperty.RegisterDirect<PolylineGeometry, IList<Point>>(
                nameof(Points),
                o => o.Points,
                (o, v) => o.Points = v);

        private IList<Point> _points = new Points();
        private FillRule _fillRule = FillRule.EvenOdd;

        public PolylineGeometry()
        {
            AttachPointsCollection(_points);
        }

        public PolylineGeometry(IEnumerable<Point> points, bool isFilled)
            : this(points, isFilled, FillRule.EvenOdd)
        {
        }

        public PolylineGeometry(IEnumerable<Point> points, bool isFilled, FillRule fillRule)
        {
            _fillRule = fillRule;
            IsFilled = isFilled;
            _points = points != null ? new Points(points) : new Points();
            AttachPointsCollection(_points);
        }

        public FillRule FillRule => _fillRule;

        public bool IsFilled
        {
            get => GetValue(IsFilledProperty);
            set => SetValue(IsFilledProperty, value);
        }

        public IList<Point> Points
        {
            get => _points;
            set
            {
                if (ReferenceEquals(_points, value)) return;
                DetachPointsCollection(_points);
                var old = _points;
                _points = value ?? new Points();
                AttachPointsCollection(_points);
                RaisePropertyChanged(PointsProperty, old, _points);
                InvalidateGeometry();
            }
        }

        internal override Rect GetLocalBounds()
        {
            if (_points == null || _points.Count == 0)
                return default;
            double minX = double.PositiveInfinity, minY = double.PositiveInfinity;
            double maxX = double.NegativeInfinity, maxY = double.NegativeInfinity;
            for (int i = 0; i < _points.Count; i++)
            {
                var p = _points[i];
                if (p.X < minX) minX = p.X;
                if (p.Y < minY) minY = p.Y;
                if (p.X > maxX) maxX = p.X;
                if (p.Y > maxY) maxY = p.Y;
            }
            return new Rect(minX, minY, Math.Max(0, maxX - minX), Math.Max(0, maxY - minY));
        }

        private void AttachPointsCollection(IList<Point>? list)
        {
            if (list is INotifyCollectionChanged ncc)
                ncc.CollectionChanged += OnPointsCollectionChanged;
        }

        private void DetachPointsCollection(IList<Point>? list)
        {
            if (list is INotifyCollectionChanged ncc)
                ncc.CollectionChanged -= OnPointsCollectionChanged;
        }

        private void OnPointsCollectionChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            InvalidateGeometry();
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsFilledProperty)
                InvalidateGeometry();
        }

        public override Geometry Clone()
            => new PolylineGeometry(Points ?? Array.Empty<Point>(), IsFilled, FillRule) { Transform = Transform };
    }

    public sealed partial class SkewTransform
    {
        public SkewTransform(double angleX, double angleY)
        {
            AngleX = angleX;
            AngleY = angleY;
        }

        public override Matrix Value => Matrix.CreateSkew(Matrix.ToRadians(AngleX), Matrix.ToRadians(AngleY));

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == AngleXProperty || change.Property == AngleYProperty)
                RaiseChanged();
        }
    }
}

namespace Avalonia.Animation
{
    public partial class PageSlide
    {
        public PageSlide(TimeSpan duration, SlideAxis orientation = SlideAxis.Horizontal)
        {
            Duration = duration;
            Orientation = orientation;
        }
    }
}

namespace Avalonia.Data
{
    public partial class IndexerDescriptor
    {
        public string Description => Property?.Name ?? string.Empty;

        public IDisposable Subscribe(IObserver<object> observer)
        {
            if (SourceObservable != null)
                return SourceObservable.Subscribe(observer);
            if (Source != null && Property != null)
                return Source.GetObservable(Property).Subscribe(observer!);
            return new EmptyDisposable();
        }

        private sealed class EmptyDisposable : IDisposable { public void Dispose() { } }

        public IndexerDescriptor WithMode(BindingMode mode)
            => new()
            {
                Mode = mode,
                Priority = Priority,
                Property = Property,
                Source = Source,
                SourceObservable = SourceObservable,
            };

        public IndexerDescriptor WithPriority(BindingPriority priority)
            => new()
            {
                Mode = Mode,
                Priority = priority,
                Property = Property,
                Source = Source,
                SourceObservable = SourceObservable,
            };

        public static IndexerDescriptor operator !(IndexerDescriptor binding)
            => binding.WithMode(BindingMode.TwoWay);

        public static IndexerDescriptor operator ~(IndexerDescriptor binding)
            => binding.WithMode(BindingMode.TwoWay);
    }
}
