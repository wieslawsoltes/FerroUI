#nullable enable

namespace Avalonia.Media
{
    /// <summary>What FerroUI draws with: the object it has for a brush, a pen, an image or an effect of .NET.</summary>
    internal static partial class NativeMedia
    {
        private static readonly ConditionalWeakTable<object, AvaloniaObject?> s_twins = new();
        private static readonly ConditionalWeakTable<object, FerroOwned?> s_shared = new();

        /// <summary>The handle of the object of FerroUI for a value, zero for none. A value that is no object of the property
        /// system, as an immutable brush, has one made of its values, which stays as long as the value does.</summary>
        internal static ulong HandleOf(object? value) => value switch
        {
            null => 0,
            AvaloniaObject known => known.Counterpart,
            Bitmap bitmap => bitmap.Shown,
            IFerroOwned owned => owned.FerroHandle,
            IFerroTwin or ITransform => s_twins.GetValue(value, static value => value is IFerroTwin of ? (AvaloniaObject)of.Twin() : new MatrixTransform(((ITransform)value).Value))?.FerroHandle ?? 0,
            _ => 0,
        };

        /// <summary>The object for a handle FerroUI gives for a property: the one .NET set, <paramref name="given"/>, for as long as it is of that handle.</summary>
        internal static T? Taken<T>(object? given, ulong handle) where T : class
            => handle == 0 ? null : given is T known && HandleOf(known) == handle ? known : (Rendering.Composition.CompositionObject.Of(handle) ?? FerroObjects.Take<AvaloniaObject>(handle)) as T;

        /// <summary>The effect a text names.</summary>
        internal static IEffect Effect(string text) => Described.Read(FerroImports.EffectParse<double>(text)) as IEffect ?? throw new ArgumentException("Unable to parse effect: " + text);

        /// <summary>The value FerroUI has for any thread for a brush or a pen that does not change (<c>described.rs</c>): it is made of the numbers of it, once, and lives as long
        /// as that does.</summary>
        private static FerroOwned? Shared(object value) => s_shared.GetValue(value, static value =>
        {
            ulong beside = value switch { IPen { Brush: { } brush } => Shared(brush)?.Handle ?? 0, IImageBrush { Source: Bitmap bitmap } => bitmap.FerroHandle, _ => 0 };
            return FerroImports.SharedPaint(Described.Write(value), beside) is not 0 and var made ? new(made) : null;
        });

        /// <summary>The handle of what a record names, and <paramref name="kept"/> has that until it is drawn. A bitmap, shadows, and a brush or a pen that does not change have one for any
        /// thread.</summary>
        internal static ulong Named(object? value, List<object?>? kept)
        {
            if (kept is null) return HandleOf(value);
            var own = value switch { FerroOwned owned => owned, Bitmap bitmap => bitmap._ferro, IImmutableBrush or ImmutablePen => Shared(value), _ => null };
            kept.Add(own ?? value);
            return own?.Handle ?? (value is Brush or Pen or Geometry ? ((AvaloniaObject)value).FerroHandle : FerroNative.IsUiThread || value is IFerroOwned ? HandleOf(value) : 0);
        }

        /// <summary>A brush for a drawing call: its color where that is all of it. One of the property system is followed, because its color may change later.</summary>
        internal static FerroPaint Paint(IBrush? brush, List<object?>? kept = null)
        {
            if (brush is null) return default;
            if (brush is not ISolidColorBrush solid || brush is SolidColorBrush) return new FerroPaint { Object = Named(brush, kept), IsSet = 1 };
            return new FerroPaint { Argb = Argb(solid), IsSet = 1 };
        }

        /// <summary>The color of a brush that is no object.</summary>
        internal static uint Argb(ISolidColorBrush solid)
        {
            // Its four bytes are alpha, red, green and blue.
            uint argb = System.Buffers.Binary.BinaryPrimitives.ReverseEndianness(Unsafe.BitCast<Color, uint>(solid.Color));
            if (solid.Opacity < 1.0) argb = (uint)Math.Clamp(Math.Round((argb >> 24) * solid.Opacity), 0, 255) << 24 | argb & 0x00FFFFFFu;
            return argb;
        }

        /// <summary>Brushes that crossed as their color, one for each place of a color: FerroUI gives a color back as the brush an application has for it.</summary>
        private static readonly ImmutableSolidColorBrush?[] s_solid = new ImmutableSolidColorBrush?[64];
        private static ref ImmutableSolidColorBrush? SolidAt(uint argb) => ref s_solid[argb * 0x9E3779B1u >> 26];

        /// <summary>The color of a brush of an application, which is found again by it.</summary>
        internal static uint Known(ISolidColorBrush solid)
        {
            uint argb = Argb(solid);
            if (solid.GetType() == typeof(ImmutableSolidColorBrush) && !ReferenceEquals(SolidAt(argb), solid)) SolidAt(argb) = (ImmutableSolidColorBrush)solid;
            return argb;
        }

        /// <summary>The brush for a color of FerroUI.</summary>
        internal static ImmutableSolidColorBrush Solid(uint argb, double opacity)
            => SolidAt(argb) is { Transform: null, RelativeTransform: null } brush && brush.Opacity == opacity && brush.Color.ToUInt32() == argb ? brush : SolidAt(argb) = new(Color.FromUInt32(argb), opacity);

        /// <summary>A pen for a drawing call: its color and thickness where they are all of it and stay it.</summary>
        internal static FerroStroke Stroke(IPen? pen, List<object?> kept)
        {
            if (pen is Pen) return new FerroStroke { Object = Named(pen, kept) };
            if (pen?.Brush is null) return default;
            bool plain = pen.Brush is ISolidColorBrush and not SolidColorBrush && pen.DashStyle?.Dashes is null or { Count: 0 } && pen.LineCap == PenLineCap.Flat && pen.LineJoin == PenLineJoin.Miter && pen.MiterLimit == 10.0;
            return plain ? new FerroStroke { Paint = Paint(pen.Brush), Thickness = pen.Thickness } : new FerroStroke { Object = Named(pen, kept), Thickness = pen.Thickness };
        }
    }

    /// <summary>A collection that is the value of a property: the stops of a gradient, the parts of a group, dashes or points. FerroUI has the
    /// same one, and gets every change of it.</summary>
    internal sealed class MediaParts(AvaloniaObject owner, AvaloniaProperty? property)
    {
        private static readonly ConditionalWeakTable<AvaloniaObject, Dictionary<int, MediaParts>> s_all = new();
        private readonly WeakReference<AvaloniaObject> _owner = new(owner);
        private object? _taken;

        private static MediaParts Of(AvaloniaObject owner, AvaloniaProperty? property)
            => CollectionsMarshal.GetValueRefOrAddDefault(s_all.GetOrCreateValue(owner), property?.Id ?? -1, out _) ??= new(owner, property);

        /// <summary>A property has collections for its values.</summary>
        internal static T Bring<T>(T property) where T : AvaloniaProperty
        {
            AvaloniaObject.GivesParts = Give;
            return property;
        }

        /// <summary>Gives an object its collection, or another one; false for a value that is none.</summary>
        private static bool Give(AvaloniaObject owner, AvaloniaProperty property, object? old, object? value)
        {
            if (!AreNumbers(value) && (owner is StyledElement || (value ?? old) is not INotifyCollectionChanged or IFerroOwned)) return false;
            var own = Of(owner, property);
            // Its parts came from FerroUI: given again they would be other ones there than those of who shares them.
            if (value != null && ReferenceEquals(value, own._taken)) return true;
            if (old is INotifyCollectionChanged before) before.CollectionChanged -= own.OnChanged;
            if (old is GeometryCollection { Parent: { } parent } left && parent == owner) left.Parent = null;
            own._taken = null;
            own.Follow(owner, value as INotifyCollectionChanged);
            own.Send(owner, 0, -1, value as IEnumerable, isChange: false);
            return true;
        }

        /// <summary>Fills the collection of an object made for one FerroUI has with the parts that has. From then on FerroUI gets its changes.</summary>
        internal static T Take<T>(AvaloniaObject owner, AvaloniaProperty? property, T into) where T : class, IList, INotifyCollectionChanged
        {
            var items = FerroImports.Parts<ulong>(owner.FerroHandle);
            if (into is ICollection<Point> points) foreach (var point in MemoryMarshal.Cast<ulong, Point>(items)) points.Add(point);
            else foreach (var part in items) into.Add(FerroObjects.Take<AvaloniaObject>(part));
            var own = Of(owner, property);
            own._taken = into;
            own.Follow(owner, into);
            return into;
        }

        private void Follow(AvaloniaObject owner, INotifyCollectionChanged? parts)
        {
            if (parts != null) parts.CollectionChanged += OnChanged;
            if (parts is GeometryCollection geometries) geometries.Parent = owner as GeometryGroup;
        }

        private void OnChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (!_owner.TryGetTarget(out var owner)) return;
            if (AreNumbers(sender) || e.Action is NotifyCollectionChangedAction.Reset or NotifyCollectionChangedAction.Move) Send(owner, 0, -1, (IEnumerable)sender!, isChange: true);
            else Send(owner, e.Action == NotifyCollectionChangedAction.Remove ? e.OldStartingIndex : e.NewStartingIndex, e.OldItems?.Count ?? 0, e.NewItems, isChange: true);
        }

        private static bool AreNumbers(object? parts) => parts is IEnumerable<double> or IEnumerable<Point> or IEnumerable<Color>;

        /// <summary>Puts parts in the place of <paramref name="removed"/> others, of all for a negative number.</summary>
        private void Send(AvaloniaObject owner, int index, int removed, IEnumerable? parts, bool isChange)
        {
            ReadOnlySpan<double> numbers = parts switch
            {
                IEnumerable<Point> points => MemoryMarshal.Cast<Point, double>(CollectionsMarshal.AsSpan(new List<Point>(points))),
                IEnumerable<Color> colors => CollectionsMarshal.AsSpan(new List<Color>(colors).ConvertAll(static color => (double)color.ToUInt32())),
                IEnumerable<double> some => CollectionsMarshal.AsSpan(new List<double>(some)),
                _ => default,
            };
            FerroChanges.TakeIfPending();
            if (AreNumbers(parts)) FerroImports.SetNumbers(owner.FerroHandle, property!.FerroPropertyId, numbers, isChange);
            else FerroImports.SetParts(owner.FerroHandle, index, removed, Among.Handles(parts as IList ?? Among.Of<object>(parts), NativeMedia.HandleOf));
        }

        /// <summary>What FerroUI does not take, as an item another menu has, is refused before the list has it.</summary>
        internal sealed class Taking<T>(AvaloniaObject owner) : Collections.IAvaloniaListItemValidator<T>
        {
            public void Validate(T item) => FerroNative.Check(FerroImports.PartAllowed(owner.FerroHandle, NativeMedia.HandleOf(item)));
        }
    }
}

namespace Avalonia.Platform
{
    /// <summary>Takes the figures of a geometry as numbers and gives them to FerroUI at the end: each is its command and the numbers of it.</summary>
    internal sealed partial class FigureNumbers(StreamGeometry owner)
    {
        [ThreadStatic] private static List<double>? t_kept;
        private List<double>? _values = Interlocked.Exchange(ref t_kept, null) ?? new(256);

        private void Add(FerroFigure command, params ReadOnlySpan<double> numbers)
        {
            ObjectDisposedException.ThrowIf(_values is null, typeof(StreamGeometryContext));
            _values.Add((int)command);
            CollectionExtensions.AddRange(_values, numbers);
        }

        public void Dispose()
        {
            if (_values is not { } values) return;
            FerroImports.GeometrySetFigures(owner.FerroHandle, CollectionsMarshal.AsSpan(values));
            values.Clear();
            (_values, t_kept) = (null, values.Capacity <= 4096 ? values : null);
        }
    }
}
