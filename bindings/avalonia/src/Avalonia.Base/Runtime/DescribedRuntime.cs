#nullable enable
namespace Avalonia.Media
{
    /// <summary>The object a property of .NET has while the one of FerroUI beside it is animated: its value is read there.</summary>
    internal sealed class ValueInFerro
    {
        public static readonly ValueInFerro Instance = new();

        public static T Read<T>(AvaloniaObject target, AvaloniaProperty property)
        {
            FerroChanges.TakeIfPending();
            return new DescribedReader(FerroImports.Describe<double>(target.FerroHandle, property.FerroPropertyId)).Value() is T typed ? typed : default!;
        }

        /// <summary>The effect a text names.</summary>
        public static IEffect Effect(string text) => new DescribedReader(FerroImports.EffectParse<double>(text)).Value() as IEffect ?? throw new ArgumentException("Unable to parse effect: " + text);
    }

    /// <summary>Brushes, effects and transforms as numbers (<c>described.rs</c>, <c>described</c> of <c>bridge.json</c>).</summary>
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
        private (ImmutableTransform? By, RelativePoint? Origin) Transform() => Next() == 0 ? default : (new(Matrix()), Point());
    }
}
