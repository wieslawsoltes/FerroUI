#nullable enable
// The bindings are those of the original (links.props, originals.json).
using Avalonia.Data.Converters;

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

namespace Avalonia.Data
{
    /// <summary>A binding to a resource, which FerroUI follows by itself: its key, where an object that is no element looks, and the variant.</summary>
    internal interface IResourceBinding
    {
        (object Key, object? Place, Styling.ThemeVariant? Variant)? Resource { get; }
        BindingPriority Priority { get; }
    }

    /// <summary>What FerroUI asks of the bindings of .NET (<c>managed_binding.rs</c>): the setter of a style and a key frame have one for each of
    /// their elements, and a control may have a converter.</summary>
    internal static unsafe class NativeBindings
    {
        static NativeBindings()
        {
            var calls = new BindingCalls { Follow = &Follow, End = &End, Convert = &Convert };
            FerroImports.BindingCalls(&calls);
        }

        internal static void Start() { }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Follow(FerroObjectForm* binding, void* target, int property, long number, FerroObjectForm* kept)
        {
            try
            {
                if (default(FerroHeld).Read(in *binding, 0) is not BindingBase known || FerroElementBridge.ElementOfData((nint)target) is not AvaloniaObject element) return;
                var followed = AvaloniaProperty.OfNumber(property);
                *kept = followed.Follow(element, known.CreateInstance(element, followed, null), BindingPriority.Style, number);
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void End(FerroObjectForm* kept)
        {
            try { (default(FerroHeld).Read(in *kept, 0) as BindingExpressionBase)?.Dispose(); }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        /// <summary>Gives a control of FerroUI a converter.</summary>
        internal static void Give(AvaloniaObject target, long property, IValueConverter converter)
        {
            Start();
            var kept = target.KeepValue(converter);
            FerroNative.Check(FerroImports.SetConverter(target.FerroHandle, property, &kept));
            FerroFreed.Take();
        }

        [ThreadStatic] private static char[]? s_text;

        /// <summary>A text as a number or a number as a text: what the controls convert.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Convert(FerroObjectForm* converter, byte isBack, ConvertedValue* value, byte toText)
        {
            try
            {
                var known = (IValueConverter)default(FerroHeld).Read(in *converter, 0)!;
                object? given = value->Kind switch { 1 => new string((char*)value->Text, 0, (int)value->Length), 2 => *(decimal*)&value->Bits, _ => null };
                var type = toText != 0 ? typeof(string) : typeof(decimal?);
                var answer = isBack != 0 ? known.ConvertBack(given, type, null, CultureInfo.CurrentCulture) : known.Convert(given, type, null, CultureInfo.CurrentCulture);
                *value = default;
                if (toText == 0 && answer is not null) (value->Kind, *(decimal*)&value->Bits) = (2, System.Convert.ToDecimal(answer, CultureInfo.InvariantCulture));
                else if (answer?.ToString() is { } text)
                {
                    text.CopyTo(s_text = GC.AllocateUninitializedArray<char>(text.Length + 1, pinned: true));
                    value->Text = (char*)Unsafe.AsPointer(ref s_text[0]);
                    (value->Kind, value->Length) = (1, text.Length);
                }
                return 1;
            }
            // A value the converter refuses is no value: the control keeps what it has.
            catch (Exception) { return 0; }
        }
    }
}
