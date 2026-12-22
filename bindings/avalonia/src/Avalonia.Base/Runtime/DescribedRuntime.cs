#nullable enable
namespace Avalonia.Media
{
    /// <summary>The object a property of .NET has while the one of FerroUI beside it is animated: its value is read there.</summary>
    internal sealed unsafe class ValueInFerro
    {
        public static readonly ValueInFerro Instance = new();

        public static T Read<T>(AvaloniaObject target, AvaloniaProperty property)
        {
            FerroSharedRing.FlushIfPending();
            FerroSlice numbers;
            return FerroImports.Describe(target.FerroHandle, property.FerroPropertyId, &numbers) == 0 && new DescribedReader(numbers.Take<double>()).Value() is T typed ? typed : default!;
        }

        /// <summary>The effect a text names.</summary>
        public static IEffect Effect(string text)
        {
            FerroSlice numbers;
            return FerroImports.EffectParse(text, &numbers) == 0 && new DescribedReader(numbers.Take<double>()).Value() is IEffect effect ? effect : throw new ArgumentException("Unable to parse effect: " + text);
        }
    }

    /// <summary>Brushes, effects and transforms as numbers (<c>described.rs</c>).</summary>
    internal ref partial struct DescribedReader(ReadOnlySpan<double> numbers)
    {
        private ReadOnlySpan<double> _rest = numbers;

        private double Next()
        {
            if (_rest.IsEmpty) return 0;
            var next = _rest[0];
            _rest = _rest[1..];
            return next;
        }

        private Color Color() => Media.Color.FromUInt32((uint)Next());
        private RelativePoint Point() => new(Next(), Next(), (RelativeUnit)(int)Next());
        private RelativeScalar Scalar() => new(Next(), (RelativeUnit)(int)Next());
        private Matrix Matrix() => new(Next(), Next(), Next(), Next(), Next(), Next(), Next(), Next(), Next());

        private ImmutableGradientStop[] Stops()
        {
            var stops = new ImmutableGradientStop[(int)Next()];
            for (int i = 0; i < stops.Length; i++) stops[i] = new(Next(), Color());
            return stops;
        }

        private GradientSpreadMethod Spread() => (GradientSpreadMethod)(int)Next();
        private (ImmutableTransform? By, RelativePoint? Origin) Transform() => Next() == 0 ? default : (new(Matrix()), Point());
    }
}
