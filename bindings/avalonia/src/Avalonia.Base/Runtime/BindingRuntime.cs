#nullable enable
// The bindings are those of the original (links.props, originals.json).
using Avalonia.Data.Converters;
using Avalonia.Data.Core;
using Avalonia.Data.Core.ExpressionNodes;
using Avalonia.Data.Core.ExpressionNodes.Reflection;
using Avalonia.LogicalTree;
using System.Diagnostics.CodeAnalysis;
using System.Reflection;

namespace Avalonia.Reactive
{
    internal static partial class Observable
    {
        /// <summary>What an event of .NET tells: each observer hears it by a delegate, which is the same one when it leaves.</summary>
        internal static IObservable<T> Of<T>(Action<Action<T>> hear, Action<Action<T>> leave) => Create<T>(observer => { hear(observer.OnNext); return Disposable.Create(() => leave(observer.OnNext)); });

        /// <summary>Gives a binding the values of an observable, which does not keep it alive: without the binding it ends.</summary>
        internal static IDisposable Follow(this IObservable<object?> values, IObserver<object?> binding)
        {
            var (known, follows) = (new WeakReference<IObserver<object?>>(binding), (IDisposable?)null);
            return follows = values.Subscribe(new AnonymousObserver<object?>(value => { if (known.TryGetTarget(out var there)) there.OnNext(value); else follows?.Dispose(); }, static _ => { }));
        }
    }

    /// <summary>The values of a property of an object, which this does not keep alive: each that is another one than the last.</summary>
    internal class AvaloniaPropertyObservable<TSource, TResult>(AvaloniaObject target, AvaloniaProperty property, Func<TSource, TResult>? converter = null) : IObservable<TResult>
    {
        private readonly WeakReference<AvaloniaObject> _target = new(target);

        public IDisposable Subscribe(IObserver<TResult> observer)
        {
            if (!_target.TryGetTarget(out var from)) return Disposable.Empty;
            var last = Read(from);
            var hears = from.GetPropertyChangedObservable(property).Subscribe(e => { if (Read(e.Sender) is var now && !EqualityComparer<TResult>.Default.Equals(now, last)) observer.OnNext(last = now); });
            observer.OnNext(last);
            return hears;
        }

        private TResult Read(AvaloniaObject from)
        {
            var value = property is AvaloniaProperty<TSource> typed ? AvaloniaObjectExtensions.GetValue(from, typed) : (TSource)from.GetValue(property)!;
            return converter is null ? (TResult)(object?)value! : converter(value);
        }
    }

    /// <summary>The values of a property as those of a binding.</summary>
    internal sealed class AvaloniaPropertyBindingObservable<TSource, TResult>(AvaloniaObject target, AvaloniaProperty property, Func<TSource, TResult>? converter = null)
        : AvaloniaPropertyObservable<TSource, BindingValue<TResult>>(target, property, converter is null ? static value => (TResult)(object?)value! : value => converter(value));
}

namespace Avalonia.Data
{
    /// <summary>A binding FerroUI follows by itself: to a resource, or to a property of the control a template is for.</summary>
    internal unsafe interface IFollowedBinding
    {
        /// <summary>Says what FerroUI follows for a property, for the next call, and gives the priority; none where .NET converts the values.</summary>
        BindingPriority? Followed(AvaloniaProperty property, FollowedForm* form);
    }

    /// <summary>The expression of such a binding: FerroUI has its value. One without a binding stands for that of a setter.</summary>
    internal sealed unsafe class FollowedExpression(IFollowedBinding? binding, BindingPriority priority) : UntypedBindingExpressionBase(priority)
    {
        private long _number;

        public override string Description => "Followed by FerroUI";

        protected override void StartCore()
        {
            if (!TryGetTarget(out var target)) return;
            FollowedForm form = default;
            var kept = target.KeepValue(this);
            binding!.Followed(TargetProperty!, &form);
            _number = FerroCalls.Follow((void*)target.NativeAddress, (void*)TargetProperty!.Slot.Address, &form, (int)DefaultPriority, &kept);
        }

        protected override void StopCore() => FerroNative.Check(FerroImports.StoreEnd(_number));
    }

    public sealed unsafe partial class TemplateBinding : IFollowedBinding
    {
        BindingPriority? IFollowedBinding.Followed(AvaloniaProperty property, FollowedForm* form)
        {
            if (Converter is not null || Mode is not (BindingMode.Default or BindingMode.OneWay) || Property is not { IsDirect: false } source || source.PropertyType != property.PropertyType) return null;
            form->Source = (void*)source.Slot.Address;
            return source.Slot.Kind == property.Slot.Kind ? BindingPriority.Template : null;
        }

        /// <summary>The nodes for a property whose values .NET converts.</summary>
        private List<ExpressionNode> Nodes => [new ElementNode(FerroTree.TemplatedParent, isTemplateBinding: true), .. Property is { } source ? (ExpressionNode[])[new AvaloniaPropertyAccessorNode(source, acceptsNull: false)] : []];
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

    /// <summary>The paths of bindings: FerroUI reads them (<c>managed_paths.rs</c>), and the nodes of an expression are made of the texts it gives (<c>path_nodes</c>
    /// of <c>bridge.json</c>). A binding makes an expression for each of its elements, all with the same path, so those are kept.</summary>
    internal static unsafe partial class BindingPaths
    {
        [ThreadStatic] private static Dictionary<string, string[]>? s_known;

        private static string[] Read(string text, bool isProperty)
        {
            FerroSlice read = default;
            int status = FerroImports.Path(text, isProperty, &read);
            var texts = read.TakeText().Split('\u001f');
            return status == 0 ? texts : throw new ExpressionParseException(int.Parse(texts[0], CultureInfo.InvariantCulture), texts[1]);
        }

        /// <summary>The namespace, the owner and the name of a property.</summary>
        internal static (string? Space, string? Owner, string Name) PropertyOf(string text)
            => Read(text, isProperty: true) is [var space, var owner, var name] ? (space, owner == "" ? null : owner, name) : default;

        /// <summary>The nodes of a path, null for one that is its source; <paramref name="isRooted"/> says whether it names its source itself.</summary>
        internal static List<ExpressionNode>? NodesOf(string path, Func<string?, string, Type?>? types, INameScope? names, out bool isRooted)
        {
            if (!(s_known ??= new()).TryGetValue(path, out var texts))
            {
                if (s_known.Count == 1024) s_known.Clear();
                s_known[path] = texts = Read(path, isProperty: false);
            }
            List<ExpressionNode>? nodes = null;
            for (int at = 1; at < texts.Length;) (nodes ??= []).Add(NodeOf(texts, ref at, types, names));
            isRooted = texts[0] != "";
            return nodes;
        }

        private static AvaloniaProperty Attached(Type owner, string name)
            => AvaloniaPropertyRegistry.Instance.FindRegistered(owner, name) ?? throw new InvalidOperationException($"Cannot find property {owner}.{name}.");
    }

    /// <summary>What FerroUI asks of the bindings of .NET (<c>managed_binding.rs</c>): the setter of a style and a key frame have one for each of
    /// their elements, a control may give an element it made one, and may have a converter.</summary>
    internal static unsafe partial class NativeBindings
    {
        private static void Follow(BindingBase binding, AvaloniaObject target, int number, long source, Followed* answer)
        {
            var property = AvaloniaProperty.OfNumber(number);
            property.Follow(target, binding.CreateInstance(target, property, null), BindingPriority.Style, source, answer);
        }

        /// <summary>The expression has the object of an element FerroUI made, and who has the binding keeps it.</summary>
        private static void Bind(BindingBase binding, AvaloniaObject holder, AvaloniaObject target, int property, FerroObjectForm* kept)
            => *kept = holder.KeepValue(target.Bind(AvaloniaProperty.OfNumber(property), binding));

        /// <summary>A text as a number or a number as a text: what the controls convert. A value the converter refuses is no value: the control keeps what it has.</summary>
        private static bool Convert(IValueConverter converter, bool isBack, ValueForm* value, bool toText)
        {
            var (given, type) = (NativeResources.Read(value), toText ? typeof(string) : typeof(decimal?));
            var answer = isBack ? converter.ConvertBack(given, type, null, CultureInfo.CurrentCulture) : converter.Convert(given, type, null, CultureInfo.CurrentCulture);
            NativeResources.Write(null, answer is null || toText ? answer?.ToString() : System.Convert.ToDecimal(answer, CultureInfo.InvariantCulture), value);
            return true;
        }
    }
}

namespace Avalonia.Data.Core.ExpressionNodes
{
    /// <summary>The element a binding starts at: an ancestor of its object, of a type and at a level, or the control its template is for. FerroUI
    /// finds it, and tells the node which it is whenever that is another one (<c>managed_elements.rs</c>).</summary>
    internal sealed unsafe partial class ElementNode(FerroTree tree, Type? type = null, int level = 0, bool isTemplateBinding = false) : SourceNode
    {
        private long _following;
        private Action<object?>? _told;

        /// <summary>The element for who asks for it without a binding.</summary>
        internal static IObservable<T?> Track<T>(object source, FerroTree tree, Type? type, int level) where T : class => Reactive.Observable.Create<T?>(observer =>
        {
            var node = new ElementNode(tree, type, level) { _told = found => observer.OnNext((T?)found) };
            node.OnSourceChanged(source, null);
            return Reactive.Disposable.Create(() => node.Unsubscribe(source));
        });

        public bool IsTemplateBinding => isTemplateBinding;
        private bool IsIn(object? element) => tree == FerroTree.VisualParent ? element is Visual : element is StyledElement;
        private bool IsWanted(AvaloniaObject? element) => type!.IsInstanceOfType(element);

        public override void BuildString(StringBuilder builder)
        {
            builder.Append(tree switch { FerroTree.Parent => "$parent", FerroTree.VisualParent => "$visualParent", _ => "$templatedParent" });
            if (type != null || level > 0) builder.Append('[').Append(type?.Name).Append(type != null && level > 0 ? "," : "").Append(level > 0 ? level.ToString(CultureInfo.InvariantCulture) : null).Append(']');
        }

        public override object? SelectSource(object? source, object target, object? anchor)
        {
            if (source != AvaloniaProperty.UnsetValue) throw new NotSupportedException($"{tree} is invalid in conjunction with a binding source.");
            return IsIn(target) ? target : IsIn(anchor) ? anchor : throw new InvalidOperationException($"Cannot find an element to get its {tree}.");
        }

        public override bool ShouldLogErrors(object target) => tree switch
        {
            FerroTree.Parent => target is ILogical { IsAttachedToLogicalTree: true },
            FerroTree.VisualParent => target is Visual { IsAttachedToVisualTree: true },
            _ => base.ShouldLogErrors(target),
        };

        protected override void OnSourceChanged(object? source, Exception? dataValidationError)
        {
            if (!ValidateNonNullSource(source)) return;
            var element = (StyledElement)source;
            var kept = element.KeepValue(this);
            _following = FerroCalls.ElementFollow((void*)element.NativeAddress, (int)tree, (void*)(type != null ? FerroClasses.Exactly(type) : 0), type != null, level, &kept);
        }

        protected override void Unsubscribe(object oldSource)
        {
            FerroNative.Check(FerroImports.StoreEnd(_following));
            FerroFreed.Take();
        }

        private void Take(AvaloniaObject? found)
        {
            if (_told != null) _told(found);
            else if (found is null && tree != FerroTree.TemplatedParent) SetError("Ancestor not found.");
            // A template binding has no value before its element is in a template.
            else if (found is not null || !IsTemplateBinding || Value != AvaloniaProperty.UnsetValue) SetValue(found);
        }
    }
}
