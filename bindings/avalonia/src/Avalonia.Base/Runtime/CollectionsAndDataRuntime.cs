#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using Avalonia.Controls;
using Avalonia.Data.Converters;
using Avalonia.LogicalTree;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls
{
    public partial class Classes
    {
        internal StyledElement? Owner { get; set; }

        public Classes() { }
        public Classes(IEnumerable<string> items) : base(items) { }
        public Classes(params string[] items) : base(items) { }

        public override void Add(string name)
        {
            if (string.IsNullOrEmpty(name) || Contains(name)) return;
            base.Add(name);
            SyncNative(name, add: true);
        }

        public override void AddRange(IEnumerable<string> names)
        {
            foreach (var n in names) Add(n);
        }

        public override bool Remove(string name)
        {
            var removed = base.Remove(name);
            if (removed) SyncNative(name, add: false);
            return removed;
        }

        public override void Clear()
        {
            var existing = this.ToList();
            base.Clear();
            foreach (var name in existing) SyncNative(name, add: false);
        }

        public static Classes Parse(string s)
        {
            if (string.IsNullOrWhiteSpace(s)) return new Classes();
            return new Classes(s.Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries));
        }

        public void Replace(IList<string> source)
        {
            if (source is null) throw new ArgumentNullException(nameof(source));
            var toRemove = new List<string>();
            for (int i = 0; i < Count; i++)
            {
                var c = this[i];
                if (!c.StartsWith(':') && !source.Contains(c))
                    toRemove.Add(c);
            }
            foreach (var r in toRemove) Remove(r);
            foreach (var a in source) Add(a);
        }

        public void Set(string name, bool value)
        {
            if (value) Add(name);
            else Remove(name);
        }

        void IPseudoClasses.Add(string name) => Add(name);
        bool IPseudoClasses.Remove(string name) => Remove(name);

        /// <summary>FerroUI has given the element a pseudo class, or taken one away.</summary>
        internal void Adopt(string name, bool has)
        {
            if (Contains(name) == has) return;
            if (has) base.Add(name);
            else base.Remove(name);
        }

        private void SyncNative(string name, bool add)
        {
            var h = Owner?.FerroHandle ?? 0;
            if (h == 0 || !FerroNative.IsAvailable) return;
            var ring = FerroSharedRing.GetOrInit();
            bool isPseudo = name.StartsWith(':');
            if (ring.IsBatching)
            {
                if (isPseudo) ring.EnqueuePseudoClass(h, name, add);
                else ring.EnqueueStyleClass(h, name, add);
            }
            else
            {
                if (isPseudo) FerroNative.SetPseudoClass(h, name, add);
                else if (add) FerroNative.StyleClassAdd(h, name);
                else FerroNative.StyleClassRemove(h, name);
            }
        }
    }
}

namespace Avalonia.Data
{
    public static partial class BindingOperations
    {
        public static readonly object DoNothing = new DoNothingMarker();
        private sealed class DoNothingMarker { public override string ToString() => "(do nothing)"; }
    }

    public abstract partial class BindingBase
    {
        internal virtual BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new FerroBindingExpression(target, targetProperty, this, priorityOverride, valueSink);
    }

    internal sealed class ObservableBinding<T>(IObservable<T> source) : BindingBase
    {
        internal override BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new ObservableBindingExpression<T>(target, targetProperty, source, priorityOverride ?? BindingPriority.LocalValue, valueSink);
    }

    internal sealed class ObservableBindingExpression<T> : BindingExpressionBase
    {
        private readonly AvaloniaObject _target;
        private readonly Action<object?>? _valueSink;
        private IDisposable? _sub;
        private bool _disposed;

        public ObservableBindingExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            IObservable<T> source,
            BindingPriority priority,
            Action<object?>? valueSink)
        {
            _target = target;
            _targetProperty = targetProperty;
            _priority = priority;
            _valueSink = valueSink;
            _sub = source.Subscribe(new Obs(this));
        }

        private void OnNext(T value)
        {
            if (_disposed || _targetProperty == null) return;
            object? boxed = value;
            if (ReferenceEquals(boxed, BindingOperations.DoNothing)) return;
            if (_valueSink != null)
                _valueSink(boxed);
            else
                _target.ApplyUntypedBindingValueInternal(_targetProperty, boxed, _priority);
        }

        public override void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            _sub?.Dispose();
            _sub = null;
        }

        private sealed class Obs(ObservableBindingExpression<T> owner) : IObserver<T>
        {
            private readonly WeakReference<ObservableBindingExpression<T>> _weak = new(owner);
            public void OnCompleted() { }
            public void OnError(Exception error) { }
            public void OnNext(T value)
            {
                if (_weak.TryGetTarget(out var expr))
                    expr.OnNext(value);
            }
        }
    }

    public partial class ReflectionBinding
    {
        public ReflectionBinding() { }
        public ReflectionBinding(string path) { Path = path; }
        public ReflectionBinding(string path, BindingMode mode) { Path = path; Mode = mode; }
        [global::Avalonia.Metadata.ConstructorArgument("path")]
        public string Path { get; set; } = string.Empty;
        public string? ElementName { get; set; }
        public RelativeSource? RelativeSource { get; set; }
        public object? Source { get; set; }
        public IValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
        public object? FallbackValue { get; set; } = AvaloniaProperty.UnsetValue;
        public object? TargetNullValue { get; set; } = AvaloniaProperty.UnsetValue;
        public BindingMode Mode { get; set; } = BindingMode.OneWay;
        public BindingPriority Priority { get; set; }

        /// <summary>What stands for a target that is no element: the closest element in the markup.</summary>
        internal WeakReference? DefaultAnchor { get; set; }
        internal WeakReference<Controls.INameScope?>? NameScope { get; set; }
    }

    public partial class TemplateBinding
    {
        public TemplateBinding() { }
        public TemplateBinding([global::Avalonia.Metadata.InheritDataTypeFrom(global::Avalonia.Metadata.InheritDataTypeFromScopeKind.ControlTemplate)] AvaloniaProperty property) { Property = property; }
        [global::Avalonia.Metadata.ConstructorArgument("property")]
        [global::Avalonia.Metadata.InheritDataTypeFrom(global::Avalonia.Metadata.InheritDataTypeFromScopeKind.ControlTemplate)]
        public AvaloniaProperty? Property { get; set; }
        public IValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
        public BindingMode Mode { get; set; }
        public BindingBase ProvideValue() => this;
    }

    public static partial class BindingOperations
    {
        public static BindingExpressionBase? GetBindingExpressionBase(AvaloniaObject target, AvaloniaProperty property)
        {
            if (target is null) throw new ArgumentNullException(nameof(target));
            if (property is null) throw new ArgumentNullException(nameof(property));
            return target.GetBindingExpressionBaseInternal(property);
        }
    }

    public partial class CompiledBindingPath
    {
        private readonly List<BindingStep>? _steps;

        public CompiledBindingPath() : this(string.Empty) { }
        internal CompiledBindingPath(string path) => Built = BindingSteps.Of(path);

        internal CompiledBindingPath(List<BindingStep> steps, RelativeSource? root, string? elementName, Controls.INameScope? elementScope)
            => (_steps, Root, ElementName, ElementScope) = (steps, root, elementName, elementScope);

        /// <summary>The steps of the path.</summary>
        internal BindingSteps Built { get => field ??= new BindingSteps(_steps!); private set; }
        internal RelativeSource? Root { get; }
        internal string? ElementName { get; }
        internal Controls.INameScope? ElementScope { get; }

        public override string ToString()
        {
            var text = new System.Text.StringBuilder(ElementName != null ? "#" + ElementName : Root?.Mode switch
            {
                RelativeSourceMode.Self => "$self",
                RelativeSourceMode.TemplatedParent => "$templatedParent",
                RelativeSourceMode.FindAncestor => $"${(Root.Tree == TreeType.Visual ? "visualParent" : "parent")}[{Root.AncestorType?.Name},{Root.AncestorLevel - 1}]",
                _ => string.Empty,
            });
            foreach (var step in Built.Steps)
            {
                if (step.Kind == StepKind.Not) text.Insert(0, '!');
                else if (step.Kind == StepKind.Property) text.Append(text.Length > 0 && text[^1] != '!' ? step.AcceptsNull ? "?." : "." : null).Append(step.Name);
                else text.Append(step.Kind switch { StepKind.Item or StepKind.Array => $"[{step.Name.Replace('\n', ',')}]", StepKind.Stream => "^", StepKind.Cast => $"({step.CastType?.Name ?? step.Owner})", _ => null });
            }
            return text.ToString();
        }
    }

    public partial class CompiledBindingPathBuilder
    {
        private readonly List<BindingStep> _steps = new();
        private RelativeSource? _root;
        private string? _elementName;
        private Controls.INameScope? _elementScope;

        public CompiledBindingPathBuilder() { }

        private CompiledBindingPathBuilder Add(in BindingStep step)
        {
            _steps.Add(step);
            return this;
        }

        private CompiledBindingPathBuilder From(RelativeSource root)
        {
            _root = root;
            return this;
        }

        public CompiledBindingPathBuilder Property(Core.IPropertyInfo info, Func<WeakReference<object>, Core.IPropertyInfo, Core.Plugins.IPropertyAccessor> accessorFactory)
            => Property(info, accessorFactory, acceptsNull: false);

        public CompiledBindingPathBuilder Property(Core.IPropertyInfo info, Func<WeakReference<object>, Core.IPropertyInfo, Core.Plugins.IPropertyAccessor> accessorFactory, bool acceptsNull)
            => Add(new BindingStep { Kind = StepKind.Property, Name = info.Name, Info = info, Accessors = accessorFactory!, AcceptsNull = acceptsNull });

        public CompiledBindingPathBuilder Property<TSource, TResult>(Core.IPropertyInfo<TSource, TResult> info, Func<WeakReference<object>, Core.IPropertyInfo, Core.Plugins.IPropertyAccessor> accessorFactory, bool acceptsNull) where TSource : class
            => Property((Core.IPropertyInfo)info, accessorFactory, acceptsNull);

        public CompiledBindingPathBuilder ArrayElement(int[] indices, Type elementType) => Add(new BindingStep { Kind = StepKind.Array, Name = string.Join('\n', indices), Indices = indices });
        public CompiledBindingPathBuilder Ancestor(Type ancestorType, int level) => From(new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorType = ancestorType, AncestorLevel = level + 1, Tree = TreeType.Logical });
        public CompiledBindingPathBuilder VisualAncestor(Type ancestorType, int level) => From(new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorType = ancestorType, AncestorLevel = level + 1, Tree = TreeType.Visual });
        public CompiledBindingPathBuilder Self() => From(new RelativeSource(RelativeSourceMode.Self));
        public CompiledBindingPathBuilder TemplatedParent() => From(new RelativeSource(RelativeSourceMode.TemplatedParent));

        public CompiledBindingPathBuilder ElementName(Controls.INameScope nameScope, string name)
        {
            (_elementScope, _elementName) = (nameScope, name);
            return this;
        }

        public CompiledBindingPathBuilder Not() => Add(new BindingStep { Kind = StepKind.Not, Name = string.Empty });
        public CompiledBindingPathBuilder StreamObservable<T>() => StreamObservable();
        public CompiledBindingPathBuilder StreamObservable() => Add(new BindingStep { Kind = StepKind.Stream, Name = string.Empty });
        public CompiledBindingPathBuilder StreamTask<T>() => StreamObservable();
        public CompiledBindingPathBuilder StreamTask() => StreamObservable();

        public CompiledBindingPathBuilder Method(RuntimeMethodHandle handle, RuntimeTypeHandle delegateType)
            => Method(handle, delegateType, acceptsNull: false);

        public CompiledBindingPathBuilder Method(RuntimeMethodHandle handle, RuntimeTypeHandle delegateType, bool acceptsNull)
        {
            var method = (MethodInfo)(MethodBase.GetMethodFromHandle(handle) ?? throw new ArgumentException("The handle is of no method.", nameof(handle)));
            return Add(new BindingStep { Kind = StepKind.Property, Name = method.Name, Method = new BindingMethod(method, Type.GetTypeFromHandle(delegateType)!), AcceptsNull = acceptsNull });
        }

        public CompiledBindingPathBuilder Command(string methodName, Action<object, object> executeHelper, Func<object, object, bool> canExecuteHelper, string[] dependsOnProperties)
            => Add(new BindingStep { Kind = StepKind.Property, Name = methodName, Method = new BindingMethod(executeHelper, canExecuteHelper, dependsOnProperties ?? Array.Empty<string>()) });

        public CompiledBindingPathBuilder TypeCast<T>() => TypeCast(typeof(T));
        public CompiledBindingPathBuilder TypeCast(Type targetType) => Add(new BindingStep { Kind = StepKind.Cast, Name = string.Empty, CastType = targetType });

        public CompiledBindingPath Build() => new CompiledBindingPath(_steps, _root, _elementName, _elementScope);
    }

    /// <summary>A method as the value of a compiled path: a delegate, or a command that calls it.</summary>
    internal sealed class BindingMethod
    {
        private readonly MethodInfo? _method;
        private readonly Type? _delegateType;
        private readonly Action<object, object>? _execute;
        private readonly Func<object, object, bool>? _canExecute;
        private readonly string[] _dependsOn = Array.Empty<string>();

        public BindingMethod(MethodInfo method, Type delegateType) => (_method, _delegateType) = (method, delegateType);
        public BindingMethod(Action<object, object> execute, Func<object, object, bool>? canExecute, string[] dependsOn)
            => (_execute, _canExecute, _dependsOn) = (execute, canExecute, dependsOn);

        public object Of(object source)
            => _method is { } method ? method.CreateDelegate(_delegateType!, method.IsStatic ? null : source) : new Command(this, source);

        public bool DependsOn(string? property) => _dependsOn.Length > 0 && (string.IsNullOrEmpty(property) || Array.IndexOf(_dependsOn, property) >= 0);

        internal sealed class Command(BindingMethod method, object source) : System.Windows.Input.ICommand
        {
            private readonly WeakReference<object> _source = new(source);
            public event EventHandler? CanExecuteChanged;
            public BindingMethod Method => method;
            public bool IsOf(object other) => _source.TryGetTarget(out var source) && ReferenceEquals(source, other);
            public bool CanExecute(object? parameter) => _source.TryGetTarget(out var source) && method._canExecute?.Invoke(source, parameter!) != false;
            public void Execute(object? parameter) { if (_source.TryGetTarget(out var source)) method._execute!(source, parameter!); }
            public void Changed() => Threading.Dispatcher.UIThread.Post(() => CanExecuteChanged?.Invoke(this, EventArgs.Empty), Threading.DispatcherPriority.Input);
        }
    }

    public partial class CompiledBinding
    {
        public CompiledBinding() { }
        public CompiledBinding(CompiledBindingPath path) { Path = path; }

        [global::Avalonia.Metadata.ConstructorArgument("path")]
        public CompiledBindingPath Path { get; set; } = new CompiledBindingPath();
        public object? Source { get; set; } = AvaloniaProperty.UnsetValue;
        public IValueConverter? Converter { get; set; }
        [global::System.ComponentModel.TypeConverter(typeof(global::Avalonia.Data.CultureInfoIetfLanguageTagConverter))]
        public CultureInfo? ConverterCulture { get; set; }
        public object? ConverterParameter { get; set; }
        public int Delay { get; set; }
        public object? FallbackValue { get; set; } = AvaloniaProperty.UnsetValue;
        public BindingMode Mode { get; set; }
        public BindingPriority Priority { get; set; }
        public string? StringFormat { get; set; }
        public object? TargetNullValue { get; set; } = AvaloniaProperty.UnsetValue;
        public UpdateSourceTrigger UpdateSourceTrigger { get; set; }

        /// <summary>What stands for a target that is no element: the closest element in the markup.</summary>
        internal WeakReference? DefaultAnchor { get; set; }

        public static CompiledBinding Create<TIn, TOut>(
            System.Linq.Expressions.Expression<Func<TIn, TOut>> expression,
            object? source = null,
            IValueConverter? converter = null,
            BindingMode mode = BindingMode.Default,
            BindingPriority priority = BindingPriority.LocalValue,
            CultureInfo? converterCulture = null,
            object? converterParameter = null,
            object? fallbackValue = null,
            string? stringFormat = null,
            object? targetNullValue = null,
            UpdateSourceTrigger updateSourceTrigger = UpdateSourceTrigger.Default,
            int delay = 0)
        {
            if (expression is null) throw new ArgumentNullException(nameof(expression));
            var pathStr = ExtractExpressionPath(expression.Body);
            return new CompiledBinding(new CompiledBindingPath(pathStr))
            {
                Source = source ?? AvaloniaProperty.UnsetValue,
                Converter = converter,
                Mode = mode,
                Priority = priority,
                ConverterCulture = converterCulture,
                ConverterParameter = converterParameter,
                FallbackValue = fallbackValue ?? AvaloniaProperty.UnsetValue,
                StringFormat = stringFormat,
                TargetNullValue = targetNullValue ?? AvaloniaProperty.UnsetValue,
                UpdateSourceTrigger = updateSourceTrigger,
                Delay = delay,
            };
        }

        private static string ExtractExpressionPath(System.Linq.Expressions.Expression expr)
        {
            var parts = new List<string>();
            System.Linq.Expressions.Expression? cur = expr;
            while (cur != null)
            {
                switch (cur)
                {
                    case System.Linq.Expressions.UnaryExpression ue when ue.NodeType is System.Linq.Expressions.ExpressionType.Convert or System.Linq.Expressions.ExpressionType.ConvertChecked or System.Linq.Expressions.ExpressionType.TypeAs:
                        cur = ue.Operand;
                        break;
                    case System.Linq.Expressions.MemberExpression me:
                        parts.Add("." + me.Member.Name);
                        cur = me.Expression;
                        break;
                    case System.Linq.Expressions.BinaryExpression be when be.NodeType == System.Linq.Expressions.ExpressionType.ArrayIndex:
                        var idxVal = EvaluateExpressionConstant(be.Right);
                        parts.Add($"[{idxVal}]");
                        cur = be.Left;
                        break;
                    case System.Linq.Expressions.IndexExpression ie:
                        var idxArgs = string.Join(",", ie.Arguments.Select(EvaluateExpressionConstant));
                        parts.Add($"[{idxArgs}]");
                        cur = ie.Object;
                        break;
                    case System.Linq.Expressions.MethodCallExpression mce when mce.Method.Name == "get_Item" && mce.Object != null:
                        var mArgs = string.Join(",", mce.Arguments.Select(EvaluateExpressionConstant));
                        parts.Add($"[{mArgs}]");
                        cur = mce.Object;
                        break;
                    case System.Linq.Expressions.ParameterExpression:
                        cur = null;
                        break;
                    default:
                        cur = null;
                        break;
                }
            }
            parts.Reverse();
            var result = string.Concat(parts);
            if (result.StartsWith('.'))
                result = result.Substring(1);
            return result;
        }

        private static object? EvaluateExpressionConstant(System.Linq.Expressions.Expression expr)
        {
            if (expr is System.Linq.Expressions.ConstantExpression ce) return ce.Value;
            return System.Linq.Expressions.Expression.Lambda(expr).Compile().DynamicInvoke();
        }
    }

    public partial class MultiBinding
    {
        [global::Avalonia.Metadata.Content]
        [global::Avalonia.Data.AssignBinding]
        public IList<BindingBase> Bindings { get; set; } = new List<BindingBase>();
        public IMultiValueConverter? Converter { get; set; }
        public object? ConverterParameter { get; set; }
        public string? StringFormat { get; set; }
        public object? FallbackValue { get; set; } = AvaloniaProperty.UnsetValue;
        public object? TargetNullValue { get; set; } = AvaloniaProperty.UnsetValue;
        public BindingMode Mode { get; set; }
        public BindingPriority Priority { get; set; }

        internal override BindingExpressionBase CreateExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
            => new FerroMultiBindingExpression(target, targetProperty, this, priorityOverride, valueSink);
    }

    public abstract partial class BindingExpressionBase
    {
        internal AvaloniaProperty? _targetProperty;
        internal BindingPriority _priority;
        public AvaloniaProperty TargetProperty => _targetProperty!;
        public BindingPriority Priority => _priority;
        public virtual void Dispose() { }
        public virtual void UpdateSource() { }
        public virtual void UpdateTarget() { }
    }

    internal sealed class FerroMultiBindingExpression : BindingExpressionBase
    {
        private readonly AvaloniaObject _target;
        private readonly MultiBinding _multi;
        private readonly Action<object?>? _valueSink;
        private readonly object?[] _values;
        private readonly bool[] _hasValue;
        private readonly List<BindingExpressionBase> _childExpressions = new();
        private bool _disposed;

        public FerroMultiBindingExpression(
            AvaloniaObject target,
            AvaloniaProperty targetProperty,
            MultiBinding multi,
            BindingPriority? priorityOverride = null,
            Action<object?>? valueSink = null)
        {
            _target = target;
            _targetProperty = targetProperty;
            _multi = multi;
            _priority = priorityOverride ?? multi.Priority;
            _valueSink = valueSink;

            int count = multi.Bindings.Count;
            _values = new object?[count];
            _hasValue = new bool[count];
            for (int i = 0; i < count; i++)
                _values[i] = AvaloniaProperty.UnsetValue;

            for (int i = 0; i < count; i++)
            {
                var childBinding = multi.Bindings[i];
                if (childBinding is null) continue;
                int slot = i;
                var expr = childBinding.CreateExpression(target, targetProperty, _priority, val => OnChildValue(slot, val));
                _childExpressions.Add(expr);
            }
        }

        private void OnChildValue(int index, object? value)
        {
            if (_disposed) return;
            if (ReferenceEquals(value, BindingOperations.DoNothing)) return;
            if (value is BindingNotification bn)
                value = bn.HasValue ? bn.Value : AvaloniaProperty.UnsetValue;
            _values[index] = value;
            _hasValue[index] = true;
            Evaluate();
        }

        public override void UpdateTarget()
        {
            if (_disposed) return;
            for (int i = 0; i < _childExpressions.Count; i++)
                _childExpressions[i].UpdateTarget();
            Evaluate();
        }

        private void Evaluate()
        {
            if (_disposed || _targetProperty is null) return;
            for (int i = 0; i < _hasValue.Length; i++)
            {
                if (!_hasValue[i])
                    return;
            }

            object? result;
            bool allowStringFormat = !string.IsNullOrEmpty(_multi.StringFormat)
                && (_targetProperty.PropertyType == typeof(string) || _targetProperty.PropertyType == typeof(object));
            if (_multi.Converter != null)
            {
                result = _multi.Converter.Convert(_values, _targetProperty.PropertyType, _multi.ConverterParameter, _multi.ConverterCulture ?? CultureInfo.CurrentCulture);
                if (allowStringFormat
                    && !ReferenceEquals(result, AvaloniaProperty.UnsetValue)
                    && !ReferenceEquals(result, BindingOperations.DoNothing)
                    && result != null)
                {
                    result = string.Format(_multi.ConverterCulture ?? CultureInfo.CurrentCulture, FerroBindingExpression.FormatOf(_multi.StringFormat!), result);
                }
            }
            else if (allowStringFormat)
            {
                result = string.Format(_multi.ConverterCulture ?? CultureInfo.CurrentCulture, FerroBindingExpression.FormatOf(_multi.StringFormat!), _values);
            }
            else if (_targetProperty.PropertyType.IsAssignableFrom(typeof(object?[])))
            {
                result = _values.ToArray();
            }
            else
            {
                result = AvaloniaProperty.UnsetValue;
            }

            if (ReferenceEquals(result, BindingOperations.DoNothing))
                return;

            if (ReferenceEquals(result, AvaloniaProperty.UnsetValue))
            {
                if (!ReferenceEquals(_multi.FallbackValue, AvaloniaProperty.UnsetValue))
                    result = _multi.FallbackValue;
                else
                {
                    if (_valueSink != null) _valueSink(AvaloniaProperty.UnsetValue);
                    else _target.ApplyExpressionValue(_targetProperty, AvaloniaProperty.UnsetValue, _priority);
                    return;
                }
            }

            if (result is null && !ReferenceEquals(_multi.TargetNullValue, AvaloniaProperty.UnsetValue))
                result = _multi.TargetNullValue;

            if (_valueSink != null)
                _valueSink(result);
            else
                _target.ApplyExpressionValue(_targetProperty, result, _priority);
        }

        public override void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            for (int i = 0; i < _childExpressions.Count; i++)
                _childExpressions[i].Dispose();
            _childExpressions.Clear();
        }
    }
}

