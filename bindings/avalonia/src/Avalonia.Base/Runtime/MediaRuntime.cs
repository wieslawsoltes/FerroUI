#nullable enable
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Media
{
    /// <summary>What FerroUI draws with: the object it has for a brush, a pen, an image or an effect of .NET.</summary>
    internal static partial class NativeMedia
    {
        private static readonly ConditionalWeakTable<object, AvaloniaObject> s_twins = new();

        /// <summary>The handle of the object of FerroUI for a value, zero for none. A value that is no object of the property
        /// system, as an immutable brush, has one made of its values, which stays as long as the value does.</summary>
        internal static ulong HandleOf(object? value) => value switch
        {
            null => 0,
            AvaloniaObject known => known.Counterpart,
            Bitmap bitmap => bitmap.FerroHandle,
            IFerroOwned owned => owned.FerroHandle,
            IBrush or IPen or IDashStyle or IEffect or ITransform => TwinOf(value)?.FerroHandle ?? 0,
            _ => 0,
        };

        private static AvaloniaObject? TwinOf(object value)
        {
            if (s_twins.TryGetValue(value, out var known)) return known;
            var made = value is ITransform transform ? new MatrixTransform(transform.Value) : Make(value);
            if (made != null) s_twins.AddOrUpdate(value, made);
            return made;
        }

        /// <summary>A brush for a drawing call: its color where that is all of it.</summary>
        internal static FerroPaint Paint(IBrush? brush)
        {
            if (brush is null) return default;
            if (brush is not ISolidColorBrush solid) return new FerroPaint { Object = HandleOf(brush), IsSet = 1 };
            // Its four bytes are alpha, red, green and blue.
            uint argb = System.Buffers.Binary.BinaryPrimitives.ReverseEndianness(Unsafe.BitCast<Color, uint>(solid.Color));
            if (solid.Opacity < 1.0) argb = (uint)Math.Clamp(Math.Round((argb >> 24) * solid.Opacity), 0, 255) << 24 | argb & 0x00FFFFFFu;
            return new FerroPaint { Argb = argb, IsSet = 1 };
        }

        /// <summary>A pen for a drawing call: its color and thickness where they are all of it.</summary>
        internal static FerroStroke Stroke(IPen? pen)
        {
            if (pen?.Brush is null) return default;
            bool plain = pen.Brush is ISolidColorBrush && pen.DashStyle?.Dashes is null or { Count: 0 } && pen.LineCap == PenLineCap.Flat && pen.LineJoin == PenLineJoin.Miter && pen.MiterLimit == 10.0;
            return plain ? new FerroStroke { Paint = Paint(pen.Brush), Thickness = pen.Thickness } : new FerroStroke { Object = HandleOf(pen), Thickness = pen.Thickness };
        }
    }

    /// <summary>A collection that is the value of a property: the stops of a gradient, the parts of a group, dashes or points. FerroUI has the
    /// same one, and gets every change of it.</summary>
    internal sealed class MediaParts(AvaloniaObject owner, AvaloniaProperty? property)
    {
        private static readonly ConditionalWeakTable<AvaloniaObject, List<MediaParts>> s_all = new();
        private readonly WeakReference<AvaloniaObject> _owner = new(owner);

        /// <summary>Gives an object its collection, or another one; false for a value that is none.</summary>
        internal static bool Give<T>(AvaloniaObject owner, AvaloniaProperty property, T old, T value)
        {
            if (typeof(T).IsValueType || typeof(T) == typeof(string)) return false;
            var (before, parts) = (old as INotifyCollectionChanged, value as IEnumerable);
            bool areNumbers = parts is IEnumerable<double> or IEnumerable<Point>;
            if (!areNumbers && (owner is StyledElement || (parts ?? before as object) is not INotifyCollectionChanged)) return false;
            return GiveParts(owner, property, old, before, parts);
        }

        /// <summary>Apart from the question before it, which every object that is a value is asked: what a function here captures is made for this alone.</summary>
        private static bool GiveParts(AvaloniaObject owner, AvaloniaProperty property, object? old, INotifyCollectionChanged? before, IEnumerable? parts)
        {
            var all = s_all.GetOrCreateValue(owner);
            if (all.Find(known => known.Property == property) is not { } own) all.Add(own = new(owner, property));
            if (before != null) before.CollectionChanged -= own.OnChanged;
            if (parts is INotifyCollectionChanged changing) changing.CollectionChanged += own.OnChanged;
            if (old is GeometryCollection { Parent: { } parent } left && parent == owner) left.Parent = null;
            if (parts is GeometryCollection geometries) geometries.Parent = owner as GeometryGroup;
            own.Send(owner, 0, -1, parts, isChange: false);
            return true;
        }

        /// <summary>Fills the collection of an object made for one FerroUI has with the parts that has. From then on FerroUI gets its changes.</summary>
        internal static T Take<T>(AvaloniaObject owner, AvaloniaProperty? property, T into) where T : class, IList, INotifyCollectionChanged
        {
            var items = FerroImports.Parts<ulong>(owner.FerroHandle);
            if (into is ICollection<Point> points) foreach (var point in MemoryMarshal.Cast<ulong, Point>(items)) points.Add(point);
            else foreach (var part in items) into.Add(FerroObjects.Take<AvaloniaObject>(part));
            var own = new MediaParts(owner, property);
            s_all.GetOrCreateValue(owner).Add(own);
            into.CollectionChanged += own.OnChanged;
            if (into is GeometryCollection geometries) geometries.Parent = owner as GeometryGroup;
            return into;
        }

        private AvaloniaProperty? Property { get; } = property;
        private bool _isBack;

        private void OnChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (_isBack || !_owner.TryGetTarget(out var owner)) return;
            try { Tell(owner, sender, e); }
            catch when (Property is null && sender is IList parts)
            {
                // FerroUI refused what came: the list is what it was.
                _isBack = true;
                for (int i = e.NewItems?.Count ?? 0; i-- > 0;)
                    if (i < (e.OldItems?.Count ?? 0)) parts[e.NewStartingIndex + i] = e.OldItems![i];
                    else parts.RemoveAt(e.NewStartingIndex + i);
                _isBack = false;
                throw;
            }
        }

        private void Tell(AvaloniaObject owner, object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (sender is IEnumerable<double> or IEnumerable<Point> || e.Action is NotifyCollectionChangedAction.Reset or NotifyCollectionChangedAction.Move) Send(owner, 0, -1, (IEnumerable)sender!, isChange: true);
            else Send(owner, e.Action == NotifyCollectionChangedAction.Remove ? e.OldStartingIndex : e.NewStartingIndex, e.OldItems?.Count ?? 0, e.NewItems, isChange: true);
        }

        /// <summary>Puts parts in the place of <paramref name="removed"/> others, of all for a negative number.</summary>
        private void Send(AvaloniaObject owner, int index, int removed, IEnumerable? parts, bool isChange)
        {
            FerroSharedRing.FlushIfPending();
            if (parts is IEnumerable<double> or IEnumerable<Point>)
            {
                var numbers = parts is IEnumerable<Point> points ? MemoryMarshal.Cast<Point, double>(points.ToArray()) : ((IEnumerable<double>)parts).ToArray();
                FerroImports.SetNumbers(owner.FerroHandle, Property!.FerroPropertyId, numbers, isChange);
                return;
            }
            int status = FerroImports.SetParts(owner.FerroHandle, index, removed, parts?.Cast<object>().Select(NativeMedia.HandleOf).ToArray() ?? []);
            if (Property is null) FerroNative.Check(status);
        }
    }

    public abstract partial class GradientBrush
    {
        internal GradientBrush() { if (!FerroObjects.IsTaking) GradientStops = new GradientStops(); }
    }

    public sealed partial class TransformGroup
    {
        public override Matrix Value => Children?.Aggregate(Matrix.Identity, static (value, child) => value * child.Value) ?? Matrix.Identity;
    }

    public abstract unsafe partial class Drawing
    {
        /// <summary>The bounds of what is drawn, as FerroUI measures them.</summary>
        private protected Rect Measured()
        {
            Rect bounds;
            return FerroImports.DrawingBounds(FerroHandle, (double*)&bounds) == 0 ? bounds : default;
        }
    }

    public partial class GeometryDrawing { public override Rect GetBounds() => Measured(); }
    public partial class ImageDrawing { public override Rect GetBounds() => Measured(); }
    public partial class GlyphRunDrawing { public override Rect GetBounds() => Measured(); }
    public partial class DrawingImage { void IImage.Draw(DrawingContext context, Rect sourceRect, Rect destRect) => context.DrawImage(this, sourceRect, destRect); }
    public partial class DrawingGroup
    {
        public override Rect GetBounds() => Measured();
        public DrawingContext Open() => new FerroDrawingContext(FerroImports.GroupDraw(FerroHandle), isOwn: true);
    }

    public abstract unsafe partial class Geometry
    {
        /// <summary>The geometry of FerroUI with the values .NET has now.</summary>
        private ulong Current { get { FerroSharedRing.FlushIfPending(); return FerroHandle; } }

        private protected Geometry CloneInFerro() => FerroObjects.Take<Geometry>(FerroImports.GeometryClone(Current))!;

        public bool StrokeContains(IPen? pen, Point point)
        {
            var stroke = NativeMedia.Stroke(pen);
            return FerroImports.GeometryContains(Current, &stroke, point.X, point.Y);
        }

        public bool TryGetPointAndTangentAtDistance(double distance, out Point point, out Point tangent)
        {
            Point* found = stackalloc Point[2];
            bool has = FerroImports.GeometryPoint(Current, distance, (double*)found);
            (point, tangent) = has ? (found[0], found[1]) : default;
            return has;
        }
    }

    public partial class StreamGeometry
    {
        public StreamGeometryContext Open() => new(this is PathGeometry path ? new Visuals.Platform.PathGeometryContext(path) : new Platform.FigureNumbers(this) as Platform.IGeometryContext);
    }

    public partial class PolylineGeometry
    {
        public PolylineGeometry() { if (!FerroObjects.IsTaking) Points = new Points(); }
        public PolylineGeometry(IEnumerable<Point> points, bool isFilled) : this(points, isFilled, FillRule.EvenOdd) { }
        public PolylineGeometry(IEnumerable<Point> points, bool isFilled, FillRule fillRule)
        {
            (IsFilled, Points) = (isFilled, new Points(points));
            FerroAbi.Check(FerroAbi.ferro_polyline_geometry_set_fill_rule(FerroHandle, (int)fillRule));
        }
    }
}

namespace Avalonia.Platform
{
    /// <summary>Takes the figures of a geometry as numbers and gives them to FerroUI at the end: each is its command and the numbers of it.</summary>
    internal sealed partial class FigureNumbers(StreamGeometry owner)
    {
        [ThreadStatic] private static double[]? s_kept;
        private double[]? _values = Interlocked.Exchange(ref s_kept, null) ?? new double[256];
        private int _count;

        private void Add(FerroFigure command, params ReadOnlySpan<double> numbers)
        {
            ObjectDisposedException.ThrowIf(_values is null, typeof(StreamGeometryContext));
            if (_count + numbers.Length + 1 > _values.Length) Array.Resize(ref _values, _values.Length * 2);
            _values[_count] = (int)command;
            numbers.CopyTo(_values.AsSpan(_count + 1));
            _count += numbers.Length + 1;
        }

        public void Dispose()
        {
            if (_values is not { } values) return;
            _values = null;
            FerroImports.GeometrySetFigures(owner.FerroHandle, values.AsSpan(0, _count));
            if (values.Length <= 4096) s_kept = values;
        }
    }
}

namespace Avalonia.Media.Imaging
{
    public partial class CroppedBitmap
    {
        public virtual void Dispose() => (Source as IDisposable)?.Dispose();
        public void Draw(DrawingContext context, Rect sourceRect, Rect destRect) => context.DrawImage(this, sourceRect, destRect);
    }
}
