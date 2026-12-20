#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading;
using Avalonia.Layout;
using Avalonia.LogicalTree;
using Avalonia.Media;
using Avalonia.Platform;
using Avalonia.Rendering;
using Avalonia.Threading;

namespace Avalonia.Threading
{
    public partial class DispatcherTimer
    {
        private readonly Dispatcher _dispatcher;
        private readonly DispatcherPriority _priority;
        private TimeSpan _interval;
        private bool _isEnabled;
        private Timer? _timer;
        private readonly object _lock = new();

        public DispatcherTimer() : this(DispatcherPriority.Background) { }

        public DispatcherTimer(DispatcherPriority priority) : this(priority, Dispatcher.UIThread) { }

        public DispatcherTimer(DispatcherPriority priority, Dispatcher dispatcher)
        {
            _priority = priority;
            _dispatcher = dispatcher ?? Dispatcher.UIThread;
        }

        public DispatcherTimer(TimeSpan interval, DispatcherPriority priority, Dispatcher dispatcher)
            : this(priority, dispatcher)
        {
            Interval = interval;
        }

        public DispatcherTimer(TimeSpan interval, DispatcherPriority priority, EventHandler callback)
            : this(interval, priority, Dispatcher.UIThread, callback) { }

        public DispatcherTimer(TimeSpan interval, DispatcherPriority priority, Dispatcher dispatcher, EventHandler callback)
            : this(interval, priority, dispatcher)
        {
            if (callback != null)
                Tick += callback;
            Start();
        }

        public Dispatcher Dispatcher => _dispatcher;

        public TimeSpan Interval
        {
            get => _interval;
            set
            {
                if (value < TimeSpan.Zero || value.TotalMilliseconds > int.MaxValue)
                    throw new ArgumentOutOfRangeException(nameof(value));
                lock (_lock)
                {
                    _interval = value;
                    if (_isEnabled && _timer != null)
                    {
                        var ms = Math.Max(1, (int)_interval.TotalMilliseconds);
                        _timer.Change(ms, ms);
                    }
                }
            }
        }

        public bool IsEnabled
        {
            get => _isEnabled;
            set
            {
                if (value) Start();
                else Stop();
            }
        }

        public object? Tag { get; set; }

        public event EventHandler? Tick;

        public void Start()
        {
            lock (_lock)
            {
                if (_isEnabled) return;
                _isEnabled = true;
                var ms = Math.Max(1, (int)_interval.TotalMilliseconds);
                _timer = new Timer(OnTimerCallback, null, ms, ms);
            }
        }

        public void Stop()
        {
            lock (_lock)
            {
                if (!_isEnabled) return;
                _isEnabled = false;
                _timer?.Dispose();
                _timer = null;
            }
        }

        private void OnTimerCallback(object? _)
        {
            if (!_isEnabled) return;
            _dispatcher.Post(() =>
            {
                if (!_isEnabled) return;
                Tick?.Invoke(this, EventArgs.Empty);
            }, _priority);
        }

        public static IDisposable Run(Func<bool> action, TimeSpan interval, DispatcherPriority priority = default)
        {
            var timer = new DispatcherTimer(priority) { Interval = interval };
            timer.Tick += (_, _) =>
            {
                if (!action())
                    timer.Stop();
            };
            timer.Start();
            return new TimerDisposable(timer);
        }

        public static IDisposable RunOnce(Action action, TimeSpan interval, DispatcherPriority priority = default)
        {
            var timer = new DispatcherTimer(priority) { Interval = interval };
            timer.Tick += (_, _) =>
            {
                timer.Stop();
                action();
            };
            timer.Start();
            return new TimerDisposable(timer);
        }

        private sealed class TimerDisposable(DispatcherTimer timer) : IDisposable
        {
            public void Dispose() => timer.Stop();
        }
    }
}

namespace Avalonia.LogicalTree
{
    public partial class LogicalTreeAttachmentEventArgs
    {
        public LogicalTreeAttachmentEventArgs(ILogicalRoot root, ILogical source, ILogical? parent)
        {
            Root = root ?? throw new ArgumentNullException(nameof(root));
            Source = source ?? throw new ArgumentNullException(nameof(source));
            Parent = parent;
        }

        protected internal LogicalTreeAttachmentEventArgs() { }

        public ILogical? Parent { get; }
        public ILogicalRoot Root { get; } = null!;
        public ILogical Source { get; } = null!;
    }

    public static partial class LogicalExtensions
    {
        public static T? FindLogicalAncestorOfType<T>(this ILogical? logical, bool includeSelf = false) where T : class
        {
            if (logical is null) return null;
            var cur = includeSelf ? logical : logical.LogicalParent;
            while (cur != null)
            {
                if (cur is T match) return match;
                cur = cur.LogicalParent;
            }
            return null;
        }

        public static T? FindLogicalDescendantOfType<T>(this ILogical? logical, bool includeSelf = false) where T : class
        {
            if (logical is null) return null;
            if (includeSelf && logical is T self) return self;
            foreach (var d in logical.GetLogicalDescendants())
            {
                if (d is T match) return match;
            }
            return null;
        }

        public static IEnumerable<ILogical> GetLogicalAncestors(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            var cur = logical.LogicalParent;
            while (cur != null)
            {
                yield return cur;
                cur = cur.LogicalParent;
            }
        }

        public static IEnumerable<ILogical> GetLogicalChildren(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            return logical.LogicalChildren;
        }

        public static IEnumerable<ILogical> GetLogicalDescendants(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            var children = logical.LogicalChildren;
            for (int i = 0; i < children.Count; i++)
            {
                var child = children[i];
                yield return child;
                foreach (var desc in child.GetLogicalDescendants())
                    yield return desc;
            }
        }

        public static ILogical? GetLogicalParent(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            return logical.LogicalParent;
        }

        public static T? GetLogicalParent<T>(this ILogical logical) where T : class
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            return logical.LogicalParent as T;
        }

        public static IEnumerable<ILogical> GetLogicalSiblings(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            var parent = logical.LogicalParent;
            if (parent is null) return Array.Empty<ILogical>();
            return parent.LogicalChildren;
        }

        public static IEnumerable<ILogical> GetSelfAndLogicalAncestors(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            yield return logical;
            foreach (var a in logical.GetLogicalAncestors())
                yield return a;
        }

        public static IEnumerable<ILogical> GetSelfAndLogicalDescendants(this ILogical logical)
        {
            if (logical is null) throw new ArgumentNullException(nameof(logical));
            yield return logical;
            foreach (var d in logical.GetLogicalDescendants())
                yield return d;
        }

        public static bool IsLogicalAncestorOf(this ILogical? logical, ILogical? target)
        {
            var cur = target?.LogicalParent;
            while (cur != null)
            {
                if (ReferenceEquals(cur, logical)) return true;
                cur = cur.LogicalParent;
            }
            return false;
        }
    }
}

namespace Avalonia.VisualTree
{
    public static partial class VisualExtensions
    {
        public static int CalculateDistanceFromAncestor(this Visual visual, Visual? ancestor)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            if (ancestor is null) return -1;
            int dist = 0;
            Visual? cur = visual;
            while (cur != null)
            {
                if (ReferenceEquals(cur, ancestor)) return dist;
                cur = cur.VisualParent;
                dist++;
            }
            return -1;
        }

        public static int CalculateDistanceFromRoot(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            int dist = 0;
            Visual? cur = visual.VisualParent;
            while (cur != null)
            {
                dist++;
                cur = cur.VisualParent;
            }
            return dist;
        }

        public static T? FindAncestorOfType<T>(this Visual? visual, bool includeSelf = false) where T : class
        {
            if (visual is null) return null;
            Visual? cur = includeSelf ? visual : visual.VisualParent;
            while (cur != null)
            {
                if (cur is T match) return match;
                cur = cur.VisualParent;
            }
            return null;
        }

        public static T? FindAncestorOfType<T>(this Visual? visual, bool includeSelf, Predicate<T> predicate) where T : class
        {
            if (visual is null) return null;
            if (predicate is null) throw new ArgumentNullException(nameof(predicate));
            Visual? cur = includeSelf ? visual : visual.VisualParent;
            while (cur != null)
            {
                if (cur is T match && predicate(match)) return match;
                cur = cur.VisualParent;
            }
            return null;
        }

        public static Visual? FindCommonVisualAncestor(this Visual? visual, Visual? target)
        {
            if (visual is null || target is null) return null;
            var ancestors = new HashSet<Visual>();
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
                ancestors.Add(cur);
            for (Visual? cur = target; cur != null; cur = cur.VisualParent)
            {
                if (ancestors.Contains(cur)) return cur;
            }
            return null;
        }

        public static T? FindDescendantOfType<T>(this Visual? visual, bool includeSelf = false) where T : class
        {
            if (visual is null) return null;
            if (includeSelf && visual is T self) return self;
            foreach (var d in visual.GetVisualDescendants())
            {
                if (d is T match) return match;
            }
            return null;
        }

        public static T? FindDescendantOfType<T>(this Visual? visual, bool includeSelf, Predicate<T> predicate) where T : class
        {
            if (visual is null) return null;
            if (predicate is null) throw new ArgumentNullException(nameof(predicate));
            if (includeSelf && visual is T self && predicate(self)) return self;
            foreach (var d in visual.GetVisualDescendants())
            {
                if (d is T match && predicate(match)) return match;
            }
            return null;
        }

        public static ILayoutManager? GetLayoutManager(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
            {
                if (cur is ILayoutRoot lr) return lr.LayoutManager;
            }
            return null;
        }

        public static IPlatformSettings? GetPlatformSettings(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return DefaultPlatformSettings.Current;
        }

        public static IPresentationSource? GetPresentationSource(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
            {
                if (cur is IPresentationSource ps) return ps;
            }
            return null;
        }

        public static IEnumerable<Visual> GetSelfAndVisualAncestors(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            yield return visual;
            foreach (var a in visual.GetVisualAncestors())
                yield return a;
        }

        public static IEnumerable<Visual> GetSelfAndVisualDescendants(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            yield return visual;
            foreach (var d in visual.GetVisualDescendants())
                yield return d;
        }

        public static TransformedBounds? GetTransformedBounds(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            var chain = new List<Visual>(8);
            for (Visual? cur = visual; cur != null; cur = cur.VisualParent)
                chain.Add(cur);
            chain.Reverse();

            var root = chain[0];
            var clip = new Rect(root.Bounds.Size);
            var transform = Matrix.Identity;

            for (int i = 0; i < chain.Count; i++)
            {
                var node = chain[i];
                var localToParent = i == 0
                    ? node.GetVisualTransformOnlyMatrix()
                    : node.GetVisualMatrixToParent();
                transform = localToParent * transform;

                if (i < chain.Count - 1 && node.ClipToBounds)
                {
                    var nodeClip = new Rect(node.Bounds.Size).TransformToAABB(transform);
                    clip = clip.Intersect(nodeClip);
                }
            }

            return new TransformedBounds(new Rect(visual.Bounds.Size), clip, transform);
        }

        public static IEnumerable<Visual> GetVisualAncestors(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            var cur = visual.VisualParent;
            while (cur != null)
            {
                yield return cur;
                cur = cur.VisualParent;
            }
        }

        public static Visual? GetVisualAt(this Visual visual, Point p)
            => visual.GetVisualsAt(p).FirstOrDefault();

        public static GeometryHitTestResult GetVisualAt(this Visual visual, Geometry geometry)
            => visual.GetVisualsAt(geometry).FirstOrDefault();

        public static Visual? GetVisualAt(this Visual visual, Point p, Func<Visual, bool> filter)
            => visual.GetVisualsAt(p, filter).FirstOrDefault();

        public static GeometryHitTestResult GetVisualAt(this Visual visual, Geometry geometry, Func<Visual, bool> filter)
            => visual.GetVisualsAt(geometry, filter).FirstOrDefault();

        public static IEnumerable<Visual> GetVisualChildren(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualChildren;
        }

        public static IEnumerable<Visual> GetVisualDescendants(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            // Asking for the children of an element without any makes a list for them.
            if (!visual.HasVisualChildren) yield break;
            var children = visual.VisualChildren;
            for (int i = 0; i < children.Count; i++)
            {
                var child = children[i];
                yield return child;
                if (!child.HasVisualChildren) continue;
                foreach (var desc in child.GetVisualDescendants())
                    yield return desc;
            }
        }

        public static Visual? GetVisualParent(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualParent;
        }

        public static T? GetVisualParent<T>(this Visual visual) where T : class
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualParent as T;
        }

        public static IEnumerable<Visual> GetVisualsAt(this Visual visual, Point p)
            => visual.GetVisualsAt(p, v => v.IsVisible);

        public static IEnumerable<GeometryHitTestResult> GetVisualsAt(this Visual visual, Geometry geometry)
            => visual.GetVisualsAt(geometry, v => v.IsVisible);

        public static IEnumerable<Visual> GetVisualsAt(this Visual visual, Point p, Func<Visual, bool> filter)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            if (filter is null) throw new ArgumentNullException(nameof(filter));
            var results = new List<Visual>();
            HitTestRecursive(visual, p, filter, results);
            return results;
        }

        private static void HitTestRecursive(Visual node, Point localPoint, Func<Visual, bool> filter, List<Visual> results)
        {
            if (!filter(node)) return;
            var children = node.VisualChildren;
            if (children.Count > 0)
            {
                var sorted = SortByZIndex(children).ToList();
                for (int i = sorted.Count - 1; i >= 0; i--)
                {
                    var child = sorted[i];
                    var childBounds = child.Bounds;
                    var childPoint = new Point(localPoint.X - childBounds.X, localPoint.Y - childBounds.Y);
                    HitTestRecursive(child, childPoint, filter, results);
                }
            }
            var size = node.Bounds.Size;
            if (localPoint.X >= 0 && localPoint.Y >= 0 && localPoint.X <= size.Width && localPoint.Y <= size.Height)
            {
                results.Add(node);
            }
        }

        public static IEnumerable<GeometryHitTestResult> GetVisualsAt(this Visual visual, Geometry geometry, Func<Visual, bool> filter)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            if (geometry is null) throw new ArgumentNullException(nameof(geometry));
            if (filter is null) throw new ArgumentNullException(nameof(filter));
            var gBounds = geometry.Bounds;
            var results = new List<GeometryHitTestResult>();
            foreach (var v in visual.GetSelfAndVisualDescendants())
            {
                if (!filter(v)) continue;
                if (v.Bounds.Intersects(gBounds))
                    results.Add(new GeometryHitTestResult(v, IntersectionResult.Intersects));
            }
            return results;
        }

        public static bool IsAttachedToVisualTree(this Visual visual)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.VisualRoot != null;
        }

        public static bool IsVisualAncestorOf(this Visual? visual, Visual? target)
        {
            var cur = target?.VisualParent;
            while (cur != null)
            {
                if (ReferenceEquals(cur, visual)) return true;
                cur = cur.VisualParent;
            }
            return false;
        }

        public static IEnumerable<Visual> SortByZIndex(this IEnumerable<Visual> elements)
        {
            if (elements is null) throw new ArgumentNullException(nameof(elements));
            return elements.Select((v, i) => (v, i)).OrderBy(x => x.v.ZIndex).ThenBy(x => x.i).Select(x => x.v);
        }
    }
}

namespace Avalonia
{
    public partial class Visual
    {
        internal virtual PixelPoint PointToScreenCore(Point point)
        {
            var curPoint = point;
            Visual cur = this;
            while (cur.VisualParent != null)
            {
                curPoint = curPoint.Transform(cur.GetVisualMatrixToParent());
                cur = cur.VisualParent;
            }
            if (!ReferenceEquals(cur, this))
                return cur.PointToScreenCore(curPoint);
            return new PixelPoint((int)Math.Round(curPoint.X), (int)Math.Round(curPoint.Y));
        }

        internal virtual Point PointToClientCore(PixelPoint point)
        {
            var toRoot = Matrix.Identity;
            Visual cur = this;
            while (cur.VisualParent != null)
            {
                toRoot = toRoot * cur.GetVisualMatrixToParent();
                cur = cur.VisualParent;
            }
            if (!ReferenceEquals(cur, this))
            {
                var rootPt = cur.PointToClientCore(point);
                return toRoot.TryInvert(out var inv) ? rootPt.Transform(inv) : rootPt;
            }
            return new Point(point.X, point.Y);
        }
    }

    public static partial class VisualExtensions
    {
        public static Point PointToClient(this Visual visual, PixelPoint point)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.PointToClientCore(point);
        }

        public static PixelPoint PointToScreen(this Visual visual, Point point)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            return visual.PointToScreenCore(point);
        }

        public static Matrix? TransformToVisual(this Visual from, Visual to)
        {
            if (from is null || to is null) return null;
            if (ReferenceEquals(from, to)) return Matrix.Identity;
            var common = Avalonia.VisualTree.VisualExtensions.FindCommonVisualAncestor(from, to);
            if (common is null) return null;

            var fromToCommon = Matrix.Identity;
            for (Visual? cur = from; cur != null && !ReferenceEquals(cur, common); cur = cur.VisualParent)
                fromToCommon = fromToCommon * cur.GetVisualMatrixToParent();

            var toToCommon = Matrix.Identity;
            for (Visual? cur = to; cur != null && !ReferenceEquals(cur, common); cur = cur.VisualParent)
                toToCommon = toToCommon * cur.GetVisualMatrixToParent();

            if (!toToCommon.TryInvert(out var commonToTo))
                return null;

            return fromToCommon * commonToTo;
        }

        public static Point? TranslatePoint(this Visual visual, Point point, Visual relativeTo)
        {
            var m = visual.TransformToVisual(relativeTo);
            if (m is null) return null;
            return point.Transform(m.Value);
        }
    }
}

namespace Avalonia.Rendering.Composition
{
    public abstract partial class CompositionObject
    {
        private Compositor? _compositor;
        public Compositor Compositor
        {
            get => _compositor ??= new Compositor(null!);
            internal set => _compositor = value;
        }
    }

    internal sealed class FerroElementCompositionVisual : CompositionContainerVisual
    {
        public Visual OwnerVisual { get; }
        public FerroElementCompositionVisual(Visual visual, Compositor compositor)
        {
            OwnerVisual = visual;
            Compositor = compositor;
        }
    }

    public partial class Compositor
    {
        public System.Threading.Tasks.Task<Avalonia.Media.Imaging.Bitmap> CreateCompositionVisualSnapshot(CompositionVisual visual, double scaling)
        {
            if (visual is null) throw new ArgumentNullException(nameof(visual));
            if (scaling <= 0) scaling = 1.0;

            double w = 100, h = 100;
            if (visual is FerroElementCompositionVisual fev)
            {
                var b = fev.OwnerVisual.Bounds;
                if (b.Width > 0 && b.Height > 0)
                {
                    w = b.Width;
                    h = b.Height;
                }
                else if (fev.OwnerVisual is Avalonia.Layout.Layoutable lay && lay.DesiredSize.Width > 0 && lay.DesiredSize.Height > 0)
                {
                    w = lay.DesiredSize.Width;
                    h = lay.DesiredSize.Height;
                }
            }
            else if (visual.Size.X > 0 && visual.Size.Y > 0)
            {
                w = visual.Size.X;
                h = visual.Size.Y;
            }

            var pxW = Math.Max(1, (int)Math.Round(w * scaling));
            var pxH = Math.Max(1, (int)Math.Round(h * scaling));
            var bmp = new Avalonia.Media.Imaging.WriteableBitmap(
                new PixelSize(pxW, pxH),
                new Vector(96.0 * scaling, 96.0 * scaling),
                Avalonia.Platform.PixelFormats.Bgra8888,
                Avalonia.Platform.AlphaFormat.Premul);
            return System.Threading.Tasks.Task.FromResult<Avalonia.Media.Imaging.Bitmap>(bmp);
        }
    }

    public static partial class ElementComposition
    {
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Visual, CompositionVisual> s_visuals = new();
        private static readonly System.Runtime.CompilerServices.ConditionalWeakTable<Visual, CompositionVisual> s_childVisuals = new();
        private static readonly Compositor s_defaultCompositor = new(null!);

        public static CompositionVisual? GetElementVisual(Visual visual)
        {
            if (visual is null) return null;
            return s_visuals.GetValue(visual, v => new FerroElementCompositionVisual(v, s_defaultCompositor));
        }

        public static CompositionVisual? GetElementChildVisual(Visual visual)
        {
            if (visual is null) return null;
            return s_childVisuals.TryGetValue(visual, out var cv) ? cv : null;
        }

        public static void SetElementChildVisual(Visual visual, CompositionVisual? compositionVisual)
        {
            if (visual is null) return;
            s_childVisuals.Remove(visual);
            if (compositionVisual != null)
                s_childVisuals.Add(visual, compositionVisual);
        }
    }
}
