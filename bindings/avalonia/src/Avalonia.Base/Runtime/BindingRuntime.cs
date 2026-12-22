#nullable enable
// The bindings are those of the original (links.props, originals.json).
using Avalonia.Data.Converters;
using Avalonia.Data.Core.Parsers;
using System.Reflection;

namespace Avalonia.PropertyStore
{
    /// <summary>What holds the values of one priority in the original: here a source of values FerroUI has.</summary>
    internal abstract class ValueFrame
    {
        /// <summary>The values of the object it is for, null when that is gone.</summary>
        public abstract ValueStore? Owner { get; }
        public abstract void OnBindingValueChanged(IValueEntry entry);
        public abstract void OnBindingCompleted(IValueEntry entry);
    }

    internal sealed class ImmediateValueFrame
    {
        public void OnEntryDisposed(IValueEntry entry) { }
    }
}

namespace Avalonia.Utilities
{
    internal partial class WeakHashList<T>
    {
        /// <summary>The item, where there is one only and it is alive. An event of a source mostly has one subscriber, which it tells without a list of them.</summary>
        public T? Single => _arrCount == 1 && _arr?[0] is { } only && only.TryGetTarget(out var item) ? item : null;
    }
}

namespace Avalonia.Data
{
    /// <summary>A binding to a resource, which FerroUI follows by itself: its key, where an object that is no element looks, and the variant.</summary>
    internal interface IResourceBinding
    {
        (object Key, object? Place, Styling.ThemeVariant? Variant)? Resource { get; }
        BindingPriority Priority { get; }
    }

    /// <summary>What reads a property of the sources of a class at each change: one for all of them.</summary>
    internal static class SourceGetters
    {
        private static readonly ConditionalWeakTable<PropertyInfo, MethodInvoker> s_known = new();
        private static readonly Type s_ofRuntime = typeof(string).GetProperty(nameof(string.Length))!.GetType();

        /// <summary>None for a property without a getter, and for one a class describes itself (<see cref="IReflectableType"/>), which reads its value.</summary>
        internal static MethodInvoker? Of(PropertyInfo property) => property.GetType() == s_ofRuntime && property.GetGetMethod(true) != null
            ? s_known.GetValue(property, static property => MethodInvoker.Create(property.GetGetMethod(true)!)) : null;
    }

    /// <summary>The parts of a path by its text: a binding makes an expression for each of its elements, all with the same path. Nobody changes them.</summary>
    internal static class ParsedPaths
    {
        [ThreadStatic] private static Dictionary<string, List<BindingExpressionGrammar.INode>>? s_known;

        internal static List<BindingExpressionGrammar.INode> Of(string path)
        {
            if ((s_known ??= new()).TryGetValue(path, out var parts)) return parts;
            if (s_known.Count == 1024) s_known.Clear();
            return s_known[path] = BindingExpressionGrammar.Parse(path).Nodes;
        }
    }

    /// <summary>What FerroUI asks of the bindings of .NET (<c>managed_binding.rs</c>): the setter of a style and a key frame have one for each of
    /// their elements, a control may give an element it made one, and may have a converter.</summary>
    internal static unsafe partial class NativeBindings
    {
        [ThreadStatic] private static char[]? s_text;

        static NativeBindings()
        {
            var calls = new BindingCalls { Follow = &FollowCalled, Bind = &BindCalled, End = &EndCalled, Convert = &ConvertCalled };
            FerroImports.BindingCalls(&calls);
        }

        internal static void Start() { }

        private static void Follow(BindingBase binding, AvaloniaObject target, int number, long source, Followed* answer)
        {
            var property = AvaloniaProperty.OfNumber(number);
            property.Follow(target, binding.CreateInstance(target, property, null), BindingPriority.Style, source, answer);
        }

        /// <summary>The expression has the object of an element FerroUI made, and who has the binding keeps it.</summary>
        private static void Bind(BindingBase binding, AvaloniaObject holder, AvaloniaObject target, int property, FerroObjectForm* kept)
            => *kept = holder.KeepValue(target.Bind(AvaloniaProperty.OfNumber(property), binding));

        private static void End(BindingExpressionBase expression) => expression.Dispose();

        /// <summary>Gives a control of FerroUI a converter.</summary>
        internal static void Give(AvaloniaObject target, long property, IValueConverter converter)
        {
            var kept = target.KeepValue(converter);
            FerroNative.Check(FerroImports.SetConverter(target.FerroHandle, property, &kept));
            FerroFreed.Take();
        }

        /// <summary>A text as a number or a number as a text: what the controls convert.</summary>
        private static bool Convert(IValueConverter converter, bool isBack, ConvertedValue* value, bool toText)
        {
            try
            {
                object? given = value->Kind switch { 1 => new string((char*)value->Text, 0, (int)value->Length), 2 => *(decimal*)&value->Bits, _ => null };
                var type = toText ? typeof(string) : typeof(decimal?);
                var answer = isBack ? converter.ConvertBack(given, type, null, CultureInfo.CurrentCulture) : converter.Convert(given, type, null, CultureInfo.CurrentCulture);
                *value = default;
                if (!toText && answer is not null) (value->Kind, *(decimal*)&value->Bits) = (2, System.Convert.ToDecimal(answer, CultureInfo.InvariantCulture));
                else if (answer?.ToString() is { } text)
                {
                    text.CopyTo(s_text = GC.AllocateUninitializedArray<char>(text.Length + 1, pinned: true));
                    value->Text = (char*)Unsafe.AsPointer(ref s_text[0]);
                    (value->Kind, value->Length) = (1, text.Length);
                }
                return true;
            }
            // A value the converter refuses is no value: the control keeps what it has.
            catch (Exception) { return false; }
        }
    }
}
