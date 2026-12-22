#nullable enable
using System;
using System.Collections;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Controls;
using Avalonia.Data.Converters;
using Avalonia.Data.Core;
using Avalonia.Data.Core.Plugins;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.Reactive;
using Avalonia.Threading;
using Avalonia.Utilities;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Data
{
    /// <summary>What a step of a path reads; the numbers are those of FerroUI (<c>BindingStepInfo</c>).</summary>
    internal enum StepKind { Property, Attached, Item, Not, Stream, Self, Name, Ancestor, Cast, Itself, Array }

    /// <summary>A step of the path of a binding: what is read from the value before it.</summary>
    internal readonly struct BindingStep
    {
        public StepKind Kind { get; init; }
        public string Name { get; init; }
        public string Owner { get; init; }
        public int Level { get; init; }
        public bool AcceptsNull { get; init; }
        /// <summary>How a compiled path reads the member.</summary>
        public IPropertyInfo? Info { get; init; }
        public Func<WeakReference<object?>, IPropertyInfo, IPropertyAccessor>? Accessors { get; init; }
        public BindingMethod? Method { get; init; }
        public int[]? Indices { get; init; }
        public Type? CastType { get; init; }
    }

    /// <summary>The steps of a path with the path FerroUI has of them.</summary>
    internal sealed unsafe class BindingSteps
    {
        private static readonly ConcurrentDictionary<string, BindingSteps> s_texts = new(StringComparer.Ordinal);
        public readonly BindingStep[] Steps;
        public readonly nint Path;

        /// <summary>The steps a compiler built.</summary>
        public BindingSteps(List<BindingStep> steps)
        {
            Steps = steps.ToArray();
            Path = (nint)FerroImports.BindingPathNew();
            _owner = new Owner(Path) { Weak = GCHandle.ToIntPtr(FerroWeak.For(this)) };
            foreach (var step in Steps)
            {
                var name = Encoding.UTF8.GetBytes(step.Name ?? string.Empty);
                fixed (byte* text = name) FerroImports.BindingPathAdd((void*)Path, (int)step.Kind, text, name.Length, step.AcceptsNull);
            }
        }

        /// <summary>The steps FerroUI reads from a text.</summary>
        private BindingSteps(string text)
        {
            var bytes = Encoding.UTF8.GetBytes(text);
            BindingFailure failure = default;
            fixed (byte* start = bytes) Path = (nint)FerroImports.BindingPath(start, bytes.Length, &failure);
            if (Path == 0) throw new ExpressionParseException(failure.Kind, BindingItems.Text(failure.Text, failure.TextLength));
            var steps = new List<BindingStep>();
            BindingStepInfo info;
            for (int i = 0; FerroImports.BindingPathStep((void*)Path, i, &info); i++)
                steps.Add(new BindingStep { Kind = (StepKind)info.Kind, Level = info.Level, AcceptsNull = info.AcceptsNull != 0, Name = BindingItems.Text(info.Name, info.NameLength), Owner = BindingItems.Text(info.Owner, info.OwnerLength) });
            Steps = steps.ToArray();
        }

        /// <summary>The steps of a text are kept, as the texts are those of the markup of the application.</summary>
        public static BindingSteps Of(string text) => s_texts.GetOrAdd(text, static text => new BindingSteps(text));

        private readonly Owner? _owner;
        private sealed class Owner(nint path) : FerroOwner
        {
            protected override void Release()
            {
                FerroImports.BindingPathFree((void*)path);
                FerroWeak.Release(Weak);
            }
        }
    }

    internal static unsafe class BindingItems
    {
        public static string Text(byte* text, long length) => length > 0 ? Encoding.UTF8.GetString(text, (int)length) : string.Empty;

        /// <summary>Writes a number, a truth or a character; false for another value.</summary>
        public static bool Write(object value, ManagedItem* item)
        {
            var type = value.GetType();
            if (value is decimal amount) { item->Kind = (int)TypeCode.Decimal; *(decimal*)&item->Bits = amount; return true; }
            if (!type.IsPrimitive) return false;
            var code = Type.GetTypeCode(type);
            if (code is < TypeCode.Boolean or > TypeCode.Double) return false;
            item->Kind = (int)code;
            item->Bits = value switch
            {
                bool truth => truth ? 1 : 0, double number => BitConverter.DoubleToInt64Bits(number), float number => BitConverter.DoubleToInt64Bits(number),
                int number => number, char character => character, ulong number => unchecked((long)number), _ => Convert.ToInt64(value, CultureInfo.InvariantCulture),
            };
            return true;
        }

        public static object? Read(in ManagedItem item) => item.Kind switch
        {
            3 => item.Bits != 0 ? BooleanBoxes.True : BooleanBoxes.False,
            4 => (char)item.Bits, 5 => (sbyte)item.Bits, 6 => (byte)item.Bits, 7 => (short)item.Bits, 8 => (ushort)item.Bits, 9 => (int)item.Bits,
            10 => (uint)item.Bits, 11 => item.Bits, 12 => (ulong)item.Bits, 13 => (float)BitConverter.Int64BitsToDouble(item.Bits), 14 => BitConverter.Int64BitsToDouble(item.Bits),
            15 => Unsafe.ReadUnaligned<decimal>(in Unsafe.As<long, byte>(ref Unsafe.AsRef(in item.Bits))),
            200 => AvaloniaProperty.UnsetValue, 201 => BindingOperations.DoNothing, _ => null,
        };
    }

    /// <summary>A binding of an object. FerroUI runs it (<c>managed_binding.rs</c>); this finds its source, reads and writes the members of
    /// objects of .NET for it, and keeps the objects that are its values.</summary>
    internal sealed unsafe class FerroBindingExpression : UntypedBindingExpressionBase, IFerroHolder
    {
        private readonly AvaloniaObject _target;
        private readonly Action<object?>? _sink;
        private readonly BindingSteps _path;
        private readonly BindingMode _mode;
        private readonly UpdateSourceTrigger _trigger;
        private readonly IValueConverter? _converter;
        private readonly object? _parameter, _fallback, _forNull, _given;
        private readonly CultureInfo? _culture;
        private readonly string? _format;
        private readonly Func<string, Type?>? _types;
        private readonly StyledElement? _anchor;
        private readonly INameScope? _scope;
        private readonly RelativeSource? _relative;
        private readonly string? _name;
        private readonly bool _isGiven, _validates, _converts, _isLinkable, _isInStore, _isOfSetter;

        private FerroHeld _held;
        private readonly Native _native;
        private WeakReference<FerroBindingExpression>? _weak;
        private ref nint _binding => ref _native.Binding;
        private ref nint _link => ref _native.Link;
        private IPropertyAccessor?[] _accessors => _native.Accessors;
        private int _opening = -1;
        private object? _opened, _root;
        /// <summary>What the store got last, as an object.</summary>
        private object? _made;
        /// <summary>The expression of a binding that finds its values itself, for the store.</summary>
        private readonly BindingExpressionBase? _inner;
        private bool _isWriting, _isPublishing, _isStarted, _awaitsName, _owesSource, _isEnded, _isAttached, _hasMade, _isForced;

        public ref FerroHeld Held => ref _held;
        private nint Self => _native.Weak;
        private object? ValueOf(in ManagedItem item) => item.Kind == 103 ? _held.Read(new FerroObjectForm((ulong)item.Bits, (ulong)item.Length), Self) : BindingItems.Read(item);

        static FerroBindingExpression()
        {
            var calls = new BindingCalls { Open = &Open, Close = &Close, Write = &Write, Truth = &Truth, Publish = &Publish, Shape = &Shape, Instance = &Instance, Convert = &Convert };
            FerroImports.BindingCalls(&calls);
        }

        /// <summary>Gives FerroUI the functions above, which a style asks for before .NET has made an expression.</summary>
        internal static void Start() { }

        public FerroBindingExpression(AvaloniaObject target, AvaloniaProperty property, BindingBase binding, BindingPriority? priority = null, Action<object?>? sink = null, bool inStore = false)
        {
            (_target, _targetProperty, _sink) = (target, property, sink);
            (_fallback, _forNull) = (AvaloniaProperty.UnsetValue, AvaloniaProperty.UnsetValue);
            var mode = BindingMode.Default;
            _path = BindingSteps.Of(string.Empty);
            switch (binding)
            {
                case ReflectionBinding of:
                    _path = BindingSteps.Of(of.Path ?? string.Empty);
                    (_given, _isGiven) = (of.Source, !ReferenceEquals(of.Source, AvaloniaProperty.UnsetValue));
                    (_name, _relative, _types) = (of.ElementName, of.RelativeSource, of.TypeResolver is { } resolve ? name => name.IndexOf(':') is > 0 and var colon ? resolve(name[..colon], name[(colon + 1)..]) : resolve(string.Empty, name) : null);
                    (_converter, _parameter, _culture, _format, _fallback, _forNull) = (of.Converter, of.ConverterParameter, of.ConverterCulture, of.StringFormat, of.FallbackValue, of.TargetNullValue);
                    (mode, _priority, _trigger, Delay) = (of.Mode, priority ?? of.Priority, of.UpdateSourceTrigger, of.Delay);
                    _anchor = of.DefaultAnchor?.Target as StyledElement;
                    _scope = of.NameScope is { } scope && scope.TryGetTarget(out var known) ? known : null;
                    break;
                case CompiledBinding of:
                    var path = of.Path ?? new CompiledBindingPath();
                    _path = path.Built;
                    (_given, _isGiven) = (of.Source, !ReferenceEquals(of.Source, AvaloniaProperty.UnsetValue));
                    (_name, _scope, _relative) = (path.ElementName, path.ElementScope, path.Root);
                    (_converter, _parameter, _culture, _format, _fallback, _forNull) = (of.Converter, of.ConverterParameter, of.ConverterCulture, of.StringFormat, of.FallbackValue, of.TargetNullValue);
                    (mode, _priority, _trigger, Delay) = (of.Mode, priority ?? of.Priority, of.UpdateSourceTrigger, of.Delay);
                    _anchor = of.DefaultAnchor?.Target as StyledElement;
                    break;
                case TemplateBinding of:
                    if (of.Property != null) _path = of.Property.Path.Built;
                    _relative = new RelativeSource(RelativeSourceMode.TemplatedParent);
                    (_converter, _parameter, _culture, _format) = (of.Converter, of.ConverterParameter, of.ConverterCulture, of.StringFormat);
                    (mode, _priority) = (of.Mode == BindingMode.Default ? BindingMode.OneWay : of.Mode, priority ?? BindingPriority.Template);
                    break;
                default:
                    // It finds its values itself.
                    (_isGiven, _priority) = (true, priority ?? BindingPriority.LocalValue);
                    break;
            }
            foreach (var step in _path.Steps)
                switch (step.Kind)
                {
                    case StepKind.Self: _relative = new RelativeSource(RelativeSourceMode.Self); break;
                    case StepKind.Name: _name = step.Name; break;
                    case StepKind.Ancestor: _relative = new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorType = step.Owner.Length > 0 ? TypeOf(step.Owner) : null, AncestorLevel = step.Level + 1 }; break;
                }
            var defaults = property.GetMetadata(target.GetType());
            _mode = mode != BindingMode.Default ? mode : defaults.DefaultBindingMode is BindingMode.Default ? BindingMode.OneWay : defaults.DefaultBindingMode;
            _validates = defaults.EnableDataValidation == true;
            _native = new Native(new IPropertyAccessor?[_path.Steps.Length]) { Weak = GCHandle.ToIntPtr(FerroWeak.For(this)) };

            bool converts = _converter != null || !string.IsNullOrEmpty(_format) || !ReferenceEquals(_forNull, AvaloniaProperty.UnsetValue) || !ReferenceEquals(_fallback, AvaloniaProperty.UnsetValue);
            _converts = converts;
            // The values of a direct property are in .NET, and who asks for the values of a binding gets them here.
            _isInStore = sink == null && !property.IsDirect;
            _isLinkable = !inStore && !converts && !_validates && _sink == null && Delay == 0 && _trigger is UpdateSourceTrigger.Default or UpdateSourceTrigger.PropertyChanged
                && _mode is BindingMode.OneWay or BindingMode.TwoWay && IsLinked(property) && Array.FindAll(_path.Steps, static step => step.Kind is not (StepKind.Self or StepKind.Name or StepKind.Ancestor)).Length == 1;
            Hear(true);
            _isOfSetter = inStore;
            bool findsItself = binding is not (ReflectionBinding or CompiledBinding or TemplateBinding);
            if (inStore || findsItself) Make();
            try
            {
                if (!findsItself) Find();
                else _inner = binding.CreateExpression(target, property, _priority, Take);
            }
            catch (Exception e) when (sink == null) { Thrown = System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(e); }
        }

        private protected override object? Current => _link != 0 || _isInStore ? _target.GetValue(_targetProperty!) : _value;
        private int Delay { get; }
        public override string Description => _path.Steps.Length == 0 ? string.Empty : string.Join('.', Array.ConvertAll(_path.Steps, step => step.Name));
        private StyledElement? Host => _target as StyledElement ?? _anchor;
        private bool WritesSource => _mode is BindingMode.TwoWay or BindingMode.OneWayToSource;

        // ---- values

        /// <summary>Writes a value for FerroUI: a number, or the place an object is kept at as long as FerroUI has a copy of it.</summary>
        private void Keep(object? value, ManagedItem* item)
        {
            *item = default;
            if (value == null) return;
            if (ReferenceEquals(value, AvaloniaProperty.UnsetValue)) item->Kind = 200;
            else if (ReferenceEquals(value, BindingOperations.DoNothing)) item->Kind = 201;
            else if (!BindingItems.Write(value, item))
            {
                var form = _held.Keep(value, Self);
                (item->Kind, item->Bits, item->Length) = (103, (long)form.Number, (long)form.Serial);
            }
        }

        /// <summary>What is left to do once a call into FerroUI is over.</summary>
        private void Finish()
        {
            FerroFreed.Take();
            if (_owesSource)
            {
                _owesSource = false;
                UpdateSource();
            }
        }

        [ThreadStatic] private static byte[]? s_text;

        /// <summary>A text where FerroUI can read it.</summary>
        private static byte[] Pinned(string text)
        {
            var bytes = GC.AllocateUninitializedArray<byte>(Encoding.UTF8.GetByteCount(text), pinned: true);
            Encoding.UTF8.GetBytes(text, bytes);
            return bytes;
        }

        private static void Say(BindingFailure* failure, int kind, string text)
        {
            s_text = Pinned(text);
            failure->Kind = kind;
            failure->Text = (byte*)Unsafe.AsPointer(ref MemoryMarshal.GetArrayDataReference(s_text));
            failure->TextLength = s_text.Length;
        }

        /// <summary>Writes what a step gave: a value, or a notification with an error.</summary>
        private void Give(object? value, ManagedItem* item, BindingFailure* failure)
        {
            while (value is BindingNotification told)
            {
                if (told.Error is { } error && failure->Kind == 0)
                {
                    Say(failure, told.ErrorType == BindingErrorType.DataValidationError ? 2 : 1, error.Message);
                    ManagedItem kept;
                    Keep(error, &kept);
                    (failure->Exception, failure->ExceptionSerial) = ((ulong)kept.Bits, (ulong)kept.Length);
                }
                value = told.HasValue ? told.Value : AvaloniaProperty.UnsetValue;
            }
            Keep(value, item);
        }

        // ---- what FerroUI calls

        private static FerroBindingExpression? Of(void* self) => GCHandle.FromIntPtr((nint)self).Target as FerroBindingExpression;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Open(void* self, int step, ManagedItem* source, ManagedItem* read, BindingFailure* failure)
        {
            if (Of(self) is not { } me) return;
            // The last step has another object: one that only takes values takes the one of the target.
            if (me._mode == BindingMode.OneWayToSource && step == me._path.Steps.Length - 1) me._owesSource = true;
            try
            {
                var at = me._path.Steps[step];
                var accessor = me.AccessorOf(at, me.ValueOf(*source)!, step, out var error);
                if (accessor == null)
                {
                    read->Kind = 200;
                    Say(failure, 1, error!);
                    return;
                }
                me._accessors[step] = accessor;
                (int outer, me._opening, me._opened) = (me._opening, step, AvaloniaProperty.UnsetValue);
                // A source that lives on does not keep the target.
                var weak = me._weak ??= new(me);
                try { accessor.Subscribe(value => { if (weak.TryGetTarget(out var known)) known.Changed(step, value); }); }
                finally { me._opening = outer; }
                me.Give(me._opened, read, failure);
            }
            catch (Exception e) { read->Kind = 200; Say(failure, 1, (e.InnerException ?? e).Message); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Close(void* self, int step)
        {
            if (Of(self) is not { } me) return;
            if (step < 0) { me.Dispose(); return; }
            try { me._accessors[step]?.Dispose(); }
            catch (Exception) { }
            me._accessors[step] = null;
        }

        private void Changed(int step, object? value)
        {
            if (_opening == step) { _opened = value; return; }
            if (_binding == 0 || _accessors[step] == null) return;
            // Data may change on any thread; what is bound to it is of the UI thread.
            if (!Dispatcher.UIThread.CheckAccess()) { Dispatcher.UIThread.Post(() => Changed(step, value)); return; }
            if (_isInStore && step == _accessors.Length - 1 && _mode == BindingMode.OneWay && _priority == BindingPriority.LocalValue && !_converts && !_validates && _errorType == BindingErrorType.None && _targetProperty!.WriteShared(_target, value)) return;
            // A string for a text goes as it is, kept once: by the target.
            bool isText = value is string && step == _accessors.Length - 1 && _isInStore && _converter is null && _sink is null && _format is null && _targetProperty is StyledProperty<string> { ValidateValue: null } && _target.TakesBeside(_targetProperty);
            ManagedItem item;
            BindingFailure failure = default;
            if (isText) (_made, _hasMade) = (value, true);
            else Give(value, &item, &failure);
            FerroElementBridge.Enter();
            try
            {
                var form = isText ? _target.KeepValue(value) : default;
                if (isText) fixed (char* chars = (string)value!) FerroImports.BindingText((void*)_binding, step, &form, chars, ((string)value!).Length);
                else FerroImports.BindingChanged((void*)_binding, step, &item, &failure);
                Finish();
            }
            finally { FerroElementBridge.Leave(); }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Write(void* self, int step)
        {
            if (Of(self) is not { } me || me._accessors[step] is not { } accessor) return 0;
            try
            {
                var value = me.OfTarget();
                if (ReferenceEquals(value, BindingOperations.DoNothing)) return 1;
                if (accessor.PropertyType is { } type && !TypeUtilities.TryConvert(type, value, me._culture ?? CultureInfo.CurrentCulture, out value)) return 0;
                // A value that is there already is not written: what it changes may come back here.
                if (me._errorType == BindingErrorType.None && TypeUtilities.IdentityEquals(accessor.Value, value, accessor.PropertyType ?? typeof(object))) return 1;
                return accessor.SetValue(value, BindingPriority.LocalValue) ? 1 : 0;
            }
            catch (Exception) { return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Truth(void* self, ManagedItem* given)
            => Of(self)?.ValueOf(*given) is string text && bool.TryParse(text, out bool truth) ? truth ? 1 : 0 : -1;

        /// <summary>The value of the target as the source takes it.</summary>
        private object? OfTarget()
        {
            var value = ForSource(_target.GetValue(_targetProperty!));
            foreach (var step in _path.Steps)
                if (step.Kind == StepKind.Not) value = value is bool truth ? !truth : BindingOperations.DoNothing;
            return value;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Shape(void* self, int isOfSource, ManagedItem* given, void* room, BindingFailure* failure)
        {
            if (Of(self) is not { } me) return 1;
            var value = me.ValueOf(*given);
            try
            {
                var made = value is Delegate method && me._targetProperty!.PropertyType == typeof(System.Windows.Input.ICommand) ? new MethodToCommandConverter(method) : (isOfSource != 0 ? me.ForTarget(value) : me.Taken(value));
                while (made is BindingNotification told) made = told.HasValue ? told.Value : AvaloniaProperty.UnsetValue;
                if (ReferenceEquals(made, AvaloniaProperty.UnsetValue)) return 0;
                if (ReferenceEquals(made, BindingOperations.DoNothing)) return 1;
                if (isOfSource != 0)
                {
                    if (me._hasMade && TypeUtilities.IdentityEquals(made, me._made, me._targetProperty!.PropertyType)) return 3;
                    (me._made, me._hasMade) = (made, true);
                }
                me._targetProperty!.WriteForm(me._target, made, room);
                return 2;
            }
            catch (Exception) { Say(failure, 1, me.NoConversion(value)); return 0; }
        }

        /// <summary>Gives a property of FerroUI a converter, which FerroUI calls.</summary>
        internal static void Give(AvaloniaObject target, long property, IValueConverter converter)
        {
            var kept = target.KeepValue(converter);
            FerroNative.Check(FerroImports.SetConverter(target.FerroHandle, property, &kept));
            FerroFreed.Take();
        }

        [ThreadStatic] private static byte[]? s_converted;

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Convert(FerroObjectForm* converter, int isBack, ManagedItem* given, int to, ManagedItem* made, BindingFailure* failure)
        {
            try
            {
                var known = (IValueConverter)default(FerroHeld).Read(in *converter, 0)!;
                var value = given->Kind == 18 ? BindingItems.Text((byte*)given->Bits, given->Length) : BindingItems.Read(*given);
                var type = to switch { 18 => typeof(string), 15 => typeof(decimal?), _ => typeof(object) };
                var answer = isBack != 0 ? known.ConvertBack(value, type, null, CultureInfo.CurrentCulture) : known.Convert(value, type, null, CultureInfo.CurrentCulture);
                *made = default;
                if (answer is null || to != 18 && BindingItems.Write(answer, made) || answer.ToString() is not { } text) return;
                s_converted = Pinned(text);
                (made->Kind, made->Bits, made->Length) = (18, (long)Unsafe.AsPointer(ref MemoryMarshal.GetArrayDataReference(s_converted)), s_converted.Length);
            }
            catch (Exception e) { Say(failure, 1, e.Message); }
        }

        private string NoConversion(object? value)
            => $"Could not convert '{value}' ({value?.GetType().ToString() ?? "null"}) to '{_targetProperty!.PropertyType}'{(_converter != null ? $" using '{_converter}'" : null)}.";

        /// <summary>Makes the expression of a binding of a setter for one of the elements it is for. The element keeps it as long as its store has it.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Instance(FerroObjectForm* binding, void* target, int property, BindingInstance* made)
        {
            try
            {
                if (default(FerroHeld).Read(in *binding, 0) is not BindingBase known || FerroElementBridge.ElementOfData((nint)target) is not AvaloniaObject element) return 0;
                var expression = new FerroBindingExpression(element, AvaloniaProperty.OfNumber(property), known, inStore: true);
                made->Binding = (void*)expression._binding;
                made->Keeper = element.KeepValue(expression);
                return 1;
            }
            catch (Exception e)
            {
                Logging.Logger.TryGet(Logging.LogEventLevel.Error, Logging.LogArea.Binding)?.Log(null, "A binding could not be made: {Error}", e);
                return 0;
            }
        }

        private object? ForTarget(object? value)
        {
            value = Formed(value);
            if (value is BindingNotification || ReferenceEquals(value, AvaloniaProperty.UnsetValue) || ReferenceEquals(value, BindingOperations.DoNothing)) return value;
            return Taken(value);
        }

        /// <summary>A value as one the property takes.</summary>
        private object? Taken(object? value) => AvaloniaObject.TryConvert(value, _targetProperty!, out value) ? value : throw new InvalidCastException();

        /// <summary>What the converter makes of a value, with the value for null and the format.</summary>
        private object? Formed(object? value)
        {
            // A value for somebody else, as one of several, is no value of the property yet.
            var type = _sink != null ? typeof(object) : _targetProperty!.PropertyType;
            if (_converter != null) value = _converter.Convert(value, type, _parameter, _culture ?? CultureInfo.CurrentCulture);
            if (value is BindingNotification || ReferenceEquals(value, AvaloniaProperty.UnsetValue) || ReferenceEquals(value, BindingOperations.DoNothing)) return value;
            if (value == null && !ReferenceEquals(_forNull, AvaloniaProperty.UnsetValue)) return _forNull;
            return !string.IsNullOrWhiteSpace(_format) && (type == typeof(string) || type == typeof(object)) ? string.Format(_culture ?? CultureInfo.CurrentCulture, FormatOf(_format), value) : value;
        }

        private object? ForSource(object? value)
            => _converter != null ? _converter.ConvertBack(value, Array.FindLast(_accessors, accessor => accessor != null)?.PropertyType ?? typeof(object), _parameter, _culture ?? CultureInfo.CurrentCulture) : value;

        internal static string FormatOf(string format) => format.StartsWith("{}", StringComparison.Ordinal) ? FormatOf(format[2..]) : format.Contains('{') ? format : "{0:" + format + "}";

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Publish(void* self, ManagedItem* given, BindingFailure* failure)
        {
            if (Of(self) is not { } me) return;
            var value = given->Kind == 202 ? s_ofTarget : me.ValueOf(*given);
            // What the target throws goes to who changed the source, past FerroUI.
            try
            {
                if (failure->Kind == 0) { me.Publish(value, null, BindingErrorType.None); return; }
                var text = BindingItems.Text(failure->Text, failure->TextLength);
                var error = failure->Exception != 0 ? me._held.Read(new FerroObjectForm(failure->Exception, failure->ExceptionSerial), me.Self) as Exception : null;
                error ??= new BindingChainException(text, BindingItems.Text(failure->Expression, failure->ExpressionLength), BindingItems.Text(failure->Point, failure->PointLength));
                me.Publish(value, error, failure->Kind == 2 ? BindingErrorType.DataValidationError : BindingErrorType.Error);
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }

        /// <summary>Stands for a value the store has given the target already.</summary>
        private static readonly object s_ofTarget = new();

        private void Publish(object? value, Exception? error, BindingErrorType type)
        {
            bool isInStore = ReferenceEquals(value, s_ofTarget);
            var (before, hadError) = (_value, _errorType != BindingErrorType.None);
            (_error, _errorType) = (error, type);
            // Before there is a source nobody misses its values.
            if (type == BindingErrorType.Error && error is BindingChainException chain && (_root ?? (ReadsDataContext ? (Host ?? _target).GetValue(StyledElement.DataContextProperty) : null)) != null)
                Logging.Logger.TryGet(Logging.LogEventLevel.Warning, Logging.LogArea.Binding)?.Log(_target, "An error occurred binding {Property} to {Expression} at {ExpressionErrorPoint}: {Message}", _targetProperty, chain.Expression, chain.ExpressionErrorPoint, chain.Message);
            if (!isInStore) (value, error, type) = (_value, _error, _errorType) = Converted(value, error, type);
            else
            {
                if (_validates) _target.Validate(_targetProperty!, type.ToBindingValueType(), error);
                return;
            }
            // To FerroUI the same object is another value each time it gets one.
            if (error == null && !hadError && !_isForced && TypeUtilities.IdentityEquals(value, before, _sink != null ? typeof(object) : _targetProperty!.PropertyType)) return;
            var given = error == null ? value : ReferenceEquals(value, AvaloniaProperty.UnsetValue) ? new BindingNotification(error, type) : new BindingNotification(error, type, value);
            bool outer = _isPublishing;
            _isPublishing = true;
            try
            {
                if (_sink != null) _sink(given);
                else _target.ApplyUntypedBindingValueInternal(_targetProperty!, given, _priority);
            }
            finally { _isPublishing = outer; }
        }

        /// <summary>Makes a value of the source one for a property that has its values in .NET, or the fallback where there is none.</summary>
        private (object? Value, Exception? Error, BindingErrorType Type) Converted(object? value, Exception? error, BindingErrorType type)
        {
            var given = value;
            try
            {
                if (value is Delegate method && _sink == null && _targetProperty!.PropertyType == typeof(System.Windows.Input.ICommand)) value = new MethodToCommandConverter(method);
                else if (_converts && !ReferenceEquals(value, AvaloniaProperty.UnsetValue)) value = _sink != null ? Formed(value) : ForTarget(value);
                while (value is BindingNotification told)
                {
                    if (told.Error is { } thrown) (error, type) = (thrown, told.ErrorType);
                    value = told.HasValue ? told.Value : AvaloniaProperty.UnsetValue;
                }
            }
            catch (Exception e) { (value, error, type) = (AvaloniaProperty.UnsetValue, new InvalidCastException(NoConversion(given), e), BindingErrorType.Error); }
            if (!ReferenceEquals(value, AvaloniaProperty.UnsetValue) || ReferenceEquals(_fallback, AvaloniaProperty.UnsetValue)) return (value, error, type);
            return (_sink != null ? _fallback : AvaloniaObject.TryConvert(_fallback, _targetProperty!, out value) ? value : AvaloniaProperty.UnsetValue, error, type);
        }

        // ---- members of objects of .NET

        private Type? TypeOf(string name)
            => (_types ?? throw new InvalidOperationException($"The path of a binding names the type {name}, and the binding has no TypeResolver."))(name);

        private IPropertyAccessor? AccessorOf(in BindingStep step, object source, int index, out string? error)
        {
            error = null;
            var weak = new WeakReference<object?>(source);
            switch (step.Kind)
            {
                case StepKind.Property when step.Method is { } method: return new MethodAccessor(source, method);
                case StepKind.Property:
                    var accessor = step.Info is { } info ? step.Accessors!(weak, info) : null;
                    if (accessor == null)
                        foreach (var plugin in BindingPlugins.s_propertyAccessors)
                            if (plugin.Match(source, step.Name)) { accessor = plugin.Start(weak, step.Name); break; }
                    if (accessor == null) { error = $"Could not find a matching property accessor for '{step.Name}' on '{source.GetType()}'."; return null; }
                    return _validates && index == _accessors.Length - 1 ? Validated(accessor, weak, step.Name) : accessor;
                case StepKind.Attached:
                    if (source is AvaloniaObject && TypeOf(step.Owner) is { } owner && AvaloniaPropertyRegistry.Instance.FindRegistered(owner, step.Name) is { } attached) return PropertyAccessor.Of(weak, attached);
                    error = $"Could not find property '({step.Owner}.{step.Name})'.";
                    return null;
                case StepKind.Item: return ItemAccessor.Of(weak, source, step.Name.Split('\n'), out error);
                case StepKind.Array: return new ItemAccessor(weak, step.Indices!);
                case StepKind.Stream:
                    foreach (var plugin in BindingPlugins.s_streamHandlers)
                        if (plugin.Match(weak)) return new StreamAccessor(plugin.Start(weak));
                    error = $"Stream operator applied to unsupported type '{source.GetType()}'.";
                    return null;
                case StepKind.Cast:
                    var type = step.CastType ?? TypeOf(step.Owner);
                    if (type?.IsInstanceOfType(source) == true) return new ValueAccessor(source);
                    error = $"Could not cast '{source.GetType()}' to '{type?.ToString() ?? step.Owner}'.";
                    return null;
                default: throw new InvalidOperationException($"A binding reads no {step.Kind}.");
            }
        }

        private static IPropertyAccessor Validated(IPropertyAccessor accessor, WeakReference<object?> source, string name)
        {
            foreach (var validator in BindingPlugins.s_dataValidators)
                if (validator.Match(source, name)) accessor = validator.Start(source, name, accessor);
            return accessor;
        }

        // ---- the source

        private bool Searches => !_isGiven && (!string.IsNullOrEmpty(_name) || _relative?.Mode == RelativeSourceMode.FindAncestor);
        private bool IsTemplated => !_isGiven && _relative?.Mode == RelativeSourceMode.TemplatedParent;
        private bool ReadsDataContext => !_isGiven && string.IsNullOrEmpty(_name) && _relative is null or { Mode: RelativeSourceMode.DataContext };
        private bool BindsDataContext => ReferenceEquals(_targetProperty, StyledElement.DataContextProperty) && _target is StyledElement;

        /// <summary>Hears, or hears no more, of what the source depends on.</summary>
        private void Hear(bool on)
        {
            if (Host is { } host)
            {
                if (Searches || ReadsDataContext && BindsDataContext)
                {
                    if (on) { host.AttachedToLogicalTree += OnTree; host.DetachedFromLogicalTree += OnTree; }
                    else { host.AttachedToLogicalTree -= OnTree; host.DetachedFromLogicalTree -= OnTree; }
                    if (host is Visual visual)
                    {
                        if (on) { visual.AttachedToVisualTree += OnVisualTree; visual.DetachedFromVisualTree += OnVisualTree; }
                        else { visual.AttachedToVisualTree -= OnVisualTree; visual.DetachedFromVisualTree -= OnVisualTree; }
                    }
                }
                if (IsTemplated) { if (on) host.AddPropertyListener(OnHostChanged, bounds: false); else host.RemovePropertyListener(OnHostChanged); }
            }
            if (!WritesSource || _isInStore) return;
            if (_trigger == UpdateSourceTrigger.LostFocus && _target is Input.InputElement input) { if (on) input.LostFocus += OnLostFocus; else input.LostFocus -= OnLostFocus; }
            else if (_trigger != UpdateSourceTrigger.Explicit) { if (on) _target.AddPropertyListener(OnTargetChanged, bounds: false); else _target.RemovePropertyListener(OnTargetChanged); }
        }

        private void OnTree(object? sender, LogicalTreeAttachmentEventArgs e) => Find();
        private void OnVisualTree(object? sender, VisualTreeAttachmentEventArgs e) => Find();
        private void OnHostChanged(object? sender, AvaloniaPropertyChangedEventArgs e) { if (e.Property == StyledElement.TemplatedParentProperty) Find(); }
        private void OnLostFocus(object? sender, RoutedEventArgs e) => UpdateSource();
        private void OnTargetChanged(object? sender, AvaloniaPropertyChangedEventArgs e) { if (e.Property == _targetProperty && !_isPublishing && !_isWriting && _link == 0) UpdateSource(atOnce: false); }

        /// <summary>Finds the source and gives it to the expression, when it is another one.</summary>
        private void Find()
        {
            if (_isEnded) return;
            var host = Host;
            object? source;
            if (_isGiven) source = _given;
            else if (!string.IsNullOrEmpty(_name)) source = Named(host);
            else if (_relative?.Mode is RelativeSourceMode.Self) source = _target;
            else if (IsTemplated) source = host?.TemplatedParent;
            else if (_relative?.Mode is RelativeSourceMode.FindAncestor) source = Ancestor(_relative);
            else
            {
                // FerroUI has the data, and hears of it.
                _isStarted = true;
                if (_binding == 0) Make();
                FerroImports.BindingData((void*)_binding, (host ?? _target).FerroHandle, (void*)StyledElement.DataContextProperty.Slot.Address, BindsDataContext);
                Attach();
                Finish();
                return;
            }

            if (source == null)
            {
                // An element that is not there yet comes with the tree; one that is missing in it is an error.
                bool isMissing = Searches && host is Visual { VisualRoot: not null };
                if (isMissing || _isStarted) if (!_isInStore) Publish(_fallback, isMissing ? Missing() : null, isMissing ? BindingErrorType.Error : BindingErrorType.None);
                if (!_isStarted) return;
            }
            if (_isStarted && ReferenceEquals(_root, source)) return;
            (_root, _isStarted) = (source, true);
            Unlink();
            if (Link(source)) return;
            if (_binding == 0) Make();
            Give(source);
        }

        private void Give(object? source)
        {
            ManagedItem item;
            Keep(source, &item);
            FerroElementBridge.Enter();
            try
            {
                FerroImports.BindingSource((void*)_binding, &item);
                Attach();
                Finish();
            }
            finally { FerroElementBridge.Leave(); }
        }

        /// <summary>Takes a value of <see cref="_inner"/>.</summary>
        private void Take(object? value)
        {
            if (_isEnded || ReferenceEquals(value, BindingOperations.DoNothing)) return;
            _isStarted = true;
            Give(value is BindingNotification told ? told.HasValue ? told.Value : AvaloniaProperty.UnsetValue : value);
        }

        /// <summary>Gives the store the expression, which it has from now on.</summary>
        private void Attach()
        {
            if (!_isInStore || _isOfSetter || _isAttached) return;
            _isAttached = true;
            var keeper = _target.KeepValue(this);
            FerroNative.Check(FerroImports.BindingAttach((void*)_binding, _target.FerroHandle, (int)_priority, &keeper));
        }

        /// <summary>Makes the expression of FerroUI.</summary>
        private void Make()
        {
            ManagedItem fallback;
            Keep(_isInStore ? _fallback : AvaloniaProperty.UnsetValue, &fallback);
            _binding = (nint)FerroImports.BindingNew((void*)Self, (void*)_path.Path, (int)_mode, (int)_trigger, (_validates ? 1 : 0) | (_converts || !IsLinked(_targetProperty) ? _isInStore || _converts ? 2 : 0 : 0) | (ReadsDataContext ? 4 : 0), Delay, (void*)(_isInStore ? _targetProperty!.Slot.Address : 0), &fallback);
            GC.KeepAlive(_path);
        }

        private static readonly HashSet<Type> s_linked = [typeof(double), typeof(bool), typeof(int), typeof(Thickness), typeof(CornerRadius), typeof(Rect), typeof(Point), typeof(Size), typeof(Vector), typeof(Media.Color), typeof(decimal), typeof(decimal?)];

        /// <summary>Whether a property has values FerroUI can hand from one object to another, and takes each: those of its own it validates itself.</summary>
        private static bool IsLinked(AvaloniaProperty? property) => property is { IsDirect: false } && s_linked.Contains(property.PropertyType)
            && (property.FerroPropertyId > 0 && property.Slot.Kind != 0 && !property.NeedsSync || property is StyledProperty<double> { ValidateValue: null } or StyledProperty<bool> { ValidateValue: null } or StyledProperty<int> { ValidateValue: null }
                or StyledProperty<Thickness> { ValidateValue: null } or StyledProperty<CornerRadius> { ValidateValue: null } or StyledProperty<Media.Color> { ValidateValue: null });

        /// <summary>Has FerroUI bind the property to that of another of its objects: from then on this is not asked any more.</summary>
        private bool Link(object? source)
        {
            if (_isLinkable && source is AvaloniaObject from)
                foreach (var step in _path.Steps)
                {
                    if (step.Kind is StepKind.Self or StepKind.Name or StepKind.Ancestor) continue;
                    var property = step.Info as AvaloniaProperty ?? AvaloniaPropertyRegistry.Instance.FindRegistered(from, step.Name);
                    if (step.Kind == StepKind.Property && step.Method == null && IsLinked(property) && property!.PropertyType == _targetProperty!.PropertyType)
                        _link = (nint)FerroImports.BindingLink(from.FerroHandle, (void*)property.Slot.Address, _target.FerroHandle, (void*)_targetProperty.Slot.Address, (int)_priority, _mode == BindingMode.TwoWay);
                    break;
                }
            return _link != 0;
        }

        private void Unlink()
        {
            if (_link == 0) return;
            FerroImports.BindingUnlink((void*)_link);
            _link = 0;
        }

        private BindingChainException Missing() => !string.IsNullOrEmpty(_name)
            ? new BindingChainException("NameScope not found or element is missing.", Description, "#" + _name)
            : new BindingChainException("Ancestor not found.", Description, $"$parent[{_relative!.AncestorType?.Name}]");

        private object? Named(StyledElement? host)
        {
            var scope = _scope ?? host?.FindNameScope();
            var found = scope?.Find(_name!);
            if (found == null && scope is { IsCompleted: false } && !_awaitsName)
            {
                _awaitsName = true;
                scope.FindAsync(_name!).OnCompleted(Find);
            }
            return found;
        }

        private object? Ancestor(RelativeSource wanted)
        {
            int left = Math.Max(1, wanted.AncestorLevel);
            bool isVisual = wanted.Tree == TreeType.Visual;
            for (object? at = Parent(_target as StyledElement ?? _anchor); at != null; at = Parent(at))
                if (wanted.AncestorType?.IsInstanceOfType(at) != false && --left == 0) return at;
            return null;
            object? Parent(object? of) => isVisual ? (of as Visual)?.VisualParent : (of as ILogical)?.LogicalParent;
        }

        // ---- the target

        public override void UpdateTarget()
        {
            if (_binding == 0 || !_isStarted || _link != 0) return;
            _isForced = true;
            FerroElementBridge.Enter();
            try { FerroImports.BindingUpdate((void*)_binding); }
            finally
            {
                _isForced = false;
                FerroElementBridge.Leave();
            }
        }

        public override void UpdateSource() => UpdateSource(atOnce: true);

        /// <summary>Has FerroUI write the value of the target (<see cref="Write"/>), at once or after the delay.</summary>
        private void UpdateSource(bool atOnce)
        {
            if (!WritesSource || _binding == 0 || !_isStarted || _link != 0) return;
            bool outer = _isWriting;
            _isWriting = true;
            try { FerroImports.BindingWrite((void*)_binding, atOnce); }
            finally { _isWriting = outer; }
        }

        protected override void StartCore() { }
        protected override void StopCore() => Dispose();

        public override void Dispose()
        {
            if (_isEnded) return;
            _isEnded = true;
            Hear(false);
            _inner?.Dispose();
            if (_validates && _isInStore) _target.Validate(_targetProperty!, BindingValueType.UnsetValue, null);
            _native.Dispose();
        }

        /// <summary>What FerroUI has of an expression, and the accessors, which a source refers to.</summary>
        private sealed class Native(IPropertyAccessor?[] accessors) : FerroOwner
        {
            public nint Binding;
            /// <summary>The binding in the store of FerroUI from its object to this one, which needs no expression.</summary>
            public nint Link;
            public readonly IPropertyAccessor?[] Accessors = accessors;

            public void Dispose()
            {
                GC.SuppressFinalize(this);
                // A call of FerroUI may still be on its way: it finds nothing, and no other binding gets the handle before it is over.
                FerroWeak.Forget(Weak);
                End();
                var weak = Weak;
                FerroNative.PostToUiThread(() => FerroWeak.Release(weak));
            }

            private void End()
            {
                var (binding, link) = (Binding, Link);
                (Binding, Link) = (0, 0);
                foreach (var accessor in Accessors) accessor?.Dispose();
                if (link != 0) FerroImports.BindingUnlink((void*)link);
                if (binding != 0) FerroImports.BindingRelease((void*)binding);
            }

            protected override void Release() => FerroNative.PostToUiThread(() =>
            {
                End();
                FerroWeak.Release(Weak);
            });
        }
    }

    /// <summary>A property of an object of Avalonia.</summary>
    internal sealed class PropertyAccessor(WeakReference<object?> source, AvaloniaProperty property) : PropertyAccessorBase
    {
        public static IPropertyAccessor Of(WeakReference<object?> source, IPropertyInfo property) => new PropertyAccessor(source, (AvaloniaProperty)property);
        private AvaloniaObject? Source => source.TryGetTarget(out var known) ? known as AvaloniaObject : null;
        public override Type PropertyType => property.PropertyType;
        public override object? Value => Source?.GetValue(property);
        public override bool SetValue(object? value, BindingPriority priority)
        {
            if (property.IsReadOnly || Source is not { } known) return false;
            known.SetCurrentValue(property, value);
            return true;
        }

        protected override void SubscribeCore()
        {
            Source?.AddPropertyListener(OnChanged, bounds: property.Name == "Bounds");
            PublishValue(Value);
        }

        protected override void UnsubscribeCore() => Source?.RemovePropertyListener(OnChanged);
        private void OnChanged(object? sender, AvaloniaPropertyChangedEventArgs e) { if (e.Property == property) PublishValue(Value); }
    }

    /// <summary>A value that does not change.</summary>
    internal sealed class ValueAccessor(object? value) : PropertyAccessorBase
    {
        public override Type? PropertyType => value?.GetType();
        public override object? Value => value;
        public override bool SetValue(object? given, BindingPriority priority) => false;
        protected override void SubscribeCore() => PublishValue(value);
        protected override void UnsubscribeCore() { }
    }

    /// <summary>What an observable or a task gave last.</summary>
    internal sealed class StreamAccessor(IObservable<object?> source) : PropertyAccessorBase
    {
        private IDisposable? _running;
        private object? _last = AvaloniaProperty.UnsetValue;
        public override Type PropertyType => typeof(object);
        public override object? Value => _last;
        public override bool SetValue(object? value, BindingPriority priority) => false;
        protected override void SubscribeCore() => _running = source.Subscribe(new AnonymousObserver<object?>(value => PublishValue(_last = value)));
        protected override void UnsubscribeCore() => _running?.Dispose();
    }

    /// <summary>A method as a delegate or a command, which is asked again when a property changes that it depends on.</summary>
    internal sealed class MethodAccessor(object source, BindingMethod method) : PropertyAccessorBase
    {
        private readonly object _value = method.Of(source);
        private readonly WeakReference<object> _source = new(source);
        public override Type PropertyType => _value.GetType();
        public override object? Value => _value;
        public override bool SetValue(object? value, BindingPriority priority) => false;

        protected override void SubscribeCore()
        {
            if (_value is BindingMethod.Command && _source.TryGetTarget(out var known) && known is INotifyPropertyChanged telling) telling.PropertyChanged += OnChanged;
            PublishValue(_value);
        }

        protected override void UnsubscribeCore() { if (_source.TryGetTarget(out var known) && known is INotifyPropertyChanged telling) telling.PropertyChanged -= OnChanged; }
        private void OnChanged(object? sender, PropertyChangedEventArgs e) { if (method.DependsOn(e.PropertyName)) ((BindingMethod.Command)_value).Changed(); }
    }

    /// <summary>An item of a collection, of an array, or of anything that has an indexer.</summary>
    internal sealed class ItemAccessor : PropertyAccessorBase
    {
        private readonly WeakReference<object?> _source;
        private readonly PropertyInfo? _indexer;
        private readonly object?[] _index;

        public ItemAccessor(WeakReference<object?> source, int[] index) => (_source, _index) = (source, Array.ConvertAll(index, at => (object?)at));
        private ItemAccessor(WeakReference<object?> source, PropertyInfo indexer, object?[] index) => (_source, _indexer, _index) = (source, indexer, index);

        public static ItemAccessor? Of(WeakReference<object?> weak, object source, string[] arguments, out string? error)
        {
            error = null;
            if (source is Array)
                return new ItemAccessor(weak, Array.ConvertAll(arguments, text => int.Parse(text, CultureInfo.InvariantCulture)));
            for (var type = source.GetType(); type != null; type = type.BaseType)
                foreach (var indexer in type.GetProperties(BindingFlags.Instance | BindingFlags.Public | BindingFlags.DeclaredOnly))
                {
                    var parameters = indexer.GetIndexParameters();
                    if (parameters.Length != arguments.Length) continue;
                    var index = new object?[arguments.Length];
                    int at = 0;
                    while (at < index.Length && TypeUtilities.TryConvert(parameters[at].ParameterType, arguments[at], CultureInfo.InvariantCulture, out index[at])) at++;
                    if (at == index.Length) return new ItemAccessor(weak, indexer, index);
                }
            error = $"Type '{source.GetType()}' does not have an indexer for '{string.Join(',', arguments)}'.";
            return null;
        }

        private object? Source => _source.TryGetTarget(out var known) ? known : null;
        public override Type? PropertyType => _indexer?.PropertyType ?? Source?.GetType().GetElementType();

        public override object? Value => Source switch
        {
            null => null,
            Array array => array.GetValue(Array.ConvertAll(_index, at => (int)at!)),
            var known => _indexer!.GetValue(known, BindingFlags.DoNotWrapExceptions, null, _index, null),
        };

        public override bool SetValue(object? value, BindingPriority priority)
        {
            if (Source is not { } known || _indexer is { CanWrite: false }) return false;
            if (known is Array array) array.SetValue(value, Array.ConvertAll(_index, at => (int)at!));
            else _indexer!.SetValue(known, value, _index);
            if (known is not (INotifyCollectionChanged or INotifyPropertyChanged)) Tell();
            return true;
        }

        private void Tell()
        {
            object? value;
            // A place a collection does not have is no value, as a key that is missing.
            try { value = Value; }
            catch (Exception e) when (e is ArgumentOutOfRangeException or IndexOutOfRangeException or KeyNotFoundException) { value = AvaloniaProperty.UnsetValue; }
            PublishValue(value);
        }

        protected override void SubscribeCore()
        {
            if (Source is INotifyCollectionChanged items) items.CollectionChanged += OnItems;
            if (Source is INotifyPropertyChanged telling) telling.PropertyChanged += OnChanged;
            Tell();
        }

        protected override void UnsubscribeCore()
        {
            if (Source is INotifyCollectionChanged items) items.CollectionChanged -= OnItems;
            if (Source is INotifyPropertyChanged telling) telling.PropertyChanged -= OnChanged;
        }

        private void OnItems(object? sender, NotifyCollectionChangedEventArgs e) => Tell();
        private void OnChanged(object? sender, PropertyChangedEventArgs e) { if (string.IsNullOrEmpty(e.PropertyName) || CommonPropertyNames.IsIndexerChange(e.PropertyName) && sender is not INotifyCollectionChanged) Tell(); }
    }
}

namespace Avalonia
{
    public partial class AvaloniaObject
    {
        /// <summary>Makes a value one the property takes, with the converters of both types.</summary>
        internal static bool TryConvert(object? value, AvaloniaProperty property, out object? converted)
            => property.IsValidValue(converted = value) || TypeUtilities.TryConvert(property.PropertyType, value, CultureInfo.InvariantCulture, out converted) && property.IsValidValue(converted);

        internal void Validate(AvaloniaProperty property, Data.BindingValueType state, Exception? error) => NotifyDataValidation(property, state, error);

        /// <summary>Keeps an object as long as FerroUI has it.</summary>
        internal FerroObjectForm KeepValue(object? value) => _held.Keep(value, Holder);
    }

    public abstract partial class AvaloniaProperty
    {
        /// <summary>Writes a value as the store of FerroUI has it for an object.</summary>
        /// <summary>Writes a value of a binding where both sides have it, without a call: false where somebody hears it, or it has no place there.</summary>
        internal virtual bool WriteShared(AvaloniaObject owner, object? value) => false;
        internal virtual unsafe void WriteForm(AvaloniaObject owner, object? value, void* room) => throw new InvalidOperationException($"{this} has no values in a store.");
    }

    public partial class StyledProperty<TValue>
    {
        internal override bool WriteShared(AvaloniaObject owner, object? value) => value is TValue typed && _validate?.Invoke(typed) != false
            && (HasObjects ? OwnKind == 3 && value is string && owner.WritesBoth(this, typed) : owner.WritesShared(this, typed));
        internal override unsafe void WriteForm(AvaloniaObject owner, object? value, void* room)
        {
            var allowed = Allowed(owner, value is TValue typed ? typed : default!);
            if (HasObjects) *(FerroObjectForm*)room = FormOf(owner, allowed);
            else ToSlot(allowed, Slot.Kind, (ulong*)room);
        }
    }
}
