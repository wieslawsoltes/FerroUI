#nullable enable

namespace Avalonia.Media
{
    /// <summary>What FerroUI draws with: the object it has for a brush, a pen, an image or an effect of .NET.</summary>
    internal static partial class NativeMedia
    {
        private static readonly ConditionalWeakTable<object, AvaloniaObject?> s_twins = new();

        /// <summary>The handle of the object of FerroUI for a value, zero for none. A value that is no object of the property
        /// system, as an immutable brush, has one made of its values, which stays as long as the value does.</summary>
        internal static ulong HandleOf(object? value) => value switch
        {
            null => 0,
            AvaloniaObject known => known.Counterpart,
            Bitmap bitmap => bitmap.Shown,
            IFerroOwned owned => owned.FerroHandle,
            IBrush or IPen or IDashStyle or IEffect or ITransform => s_twins.GetValue(value, static value => value is ITransform transform ? new MatrixTransform(transform.Value) : Make(value))?.FerroHandle ?? 0,
            _ => 0,
        };

        /// <summary>The effect a text names.</summary>
        internal static IEffect Effect(string text) => Described.Read(FerroImports.EffectParse<double>(text)) as IEffect ?? throw new ArgumentException("Unable to parse effect: " + text);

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
        private static readonly ConditionalWeakTable<AvaloniaObject, Dictionary<int, MediaParts>> s_all = new();
        private readonly WeakReference<AvaloniaObject> _owner = new(owner);
        private object? _taken;

        private static MediaParts Of(AvaloniaObject owner, AvaloniaProperty? property)
            => CollectionsMarshal.GetValueRefOrAddDefault(s_all.GetOrCreateValue(owner), property?.Id ?? -1, out _) ??= new(owner, property);

        /// <summary>Gives an object its collection, or another one; false for a value that is none.</summary>
        internal static bool Give<T>(AvaloniaObject owner, AvaloniaProperty property, T old, T value)
        {
            if (typeof(T).IsValueType || typeof(T) == typeof(string) || !AreNumbers(value) && (owner is StyledElement || (value ?? old) is not INotifyCollectionChanged or IFerroOwned)) return false;
            var own = Of(owner, property);
            if (old is INotifyCollectionChanged before) before.CollectionChanged -= own.OnChanged;
            if (old is GeometryCollection { Parent: { } parent } left && parent == owner) left.Parent = null;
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
            Of(owner, property).Follow(owner, into);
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
                IEnumerable<Point> points => MemoryMarshal.Cast<Point, double>(points.ToArray()),
                IEnumerable<Color> colors => colors.Select(static color => (double)color.ToUInt32()).ToArray(),
                IEnumerable<double> some => some.ToArray(),
                _ => default,
            };
            FerroChanges.TakeIfPending();
            if (AreNumbers(parts)) FerroImports.SetNumbers(owner.FerroHandle, property!.FerroPropertyId, numbers, isChange);
            else FerroImports.SetParts(owner.FerroHandle, index, removed, parts?.Cast<object>().Select(NativeMedia.HandleOf).ToArray() ?? []);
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
