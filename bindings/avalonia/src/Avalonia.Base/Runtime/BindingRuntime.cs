#nullable enable
// The bindings are those of the original (links.props, originals.json).
using Avalonia.Data.Converters;
using Avalonia.Data.Core;
using Avalonia.Data.Core.ExpressionNodes;
using Avalonia.Data.Core.ExpressionNodes.Reflection;
using Avalonia.LogicalTree;
using System.Diagnostics.CodeAnalysis;
using System.Reflection;

namespace Avalonia.PropertyStore
{
    internal sealed class ImmediateValueFrame
    {
        public void OnEntryDisposed(IValueEntry entry) { }
    }
}

namespace Avalonia.Reactive
{
    /// <summary>The values of a property as those of a binding.</summary>
    internal sealed class AvaloniaPropertyBindingObservable<TSource, TResult>(AvaloniaObject target, AvaloniaProperty property, Func<TSource, TResult>? converter = null)
        : AvaloniaPropertyObservable<TSource, BindingValue<TResult>>(target, property, converter is null ? static value => (TResult)(object?)value! : value => converter(value));
}

namespace Avalonia.Data
{
    /// <summary>A binding FerroUI follows by itself: to a resource, or to a property of the control a template is for.</summary>
    internal unsafe interface IFollowedBinding
    {
        BindingPriority Priority { get; }
        string Description { get; }

        /// <summary>Whether FerroUI can, for a property: it converts no values.</summary>
        bool IsFollowed(AvaloniaProperty property);

        /// <summary>Has a property of an object follow it: the number of what does (<see cref="FerroImports.StoreEnd"/>), which keeps the expression.</summary>
        long Follow(AvaloniaObject target, AvaloniaProperty property, FerroObjectForm* expression);

        /// <summary>What a setter has for it (<see cref="SetterForm"/>), zero where each element gets an expression.</summary>
        ulong ReferenceFor(AvaloniaProperty property) => 0;
    }

    /// <summary>The expression of such a binding: FerroUI has its value.</summary>
    internal sealed unsafe class FollowedExpression(IFollowedBinding binding) : UntypedBindingExpressionBase(binding.Priority)
    {
        private long _number;

        public override string Description => binding.Description;

        protected override void StartCore()
        {
            if (!TryGetTarget(out var target)) return;
            var kept = target.KeepValue(this);
            _number = binding.Follow(target, TargetProperty!, &kept);
        }

        protected override void StopCore() { if (Interlocked.Exchange(ref _number, 0) is not 0 and var number) FerroNative.Check(FerroImports.StoreEnd(number)); }
    }

    public sealed unsafe partial class TemplateBinding : IFollowedBinding
    {
        BindingPriority IFollowedBinding.Priority => BindingPriority.Template;
        string IFollowedBinding.Description => $"{{TemplateBinding {Property}}}";

        bool IFollowedBinding.IsFollowed(AvaloniaProperty property) => Converter is null && Mode is BindingMode.Default or BindingMode.OneWay
            && Property is { IsDirect: false } source && source.PropertyType == property.PropertyType && source.Slot.Kind == property.Slot.Kind;

        long IFollowedBinding.Follow(AvaloniaObject target, AvaloniaProperty property, FerroObjectForm* expression)
            => FerroCalls.TemplateFollow((void*)target.NativeAddress, (void*)property.Slot.Address, (void*)Property!.Slot.Address, expression);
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

    /// <summary>The paths of bindings: FerroUI reads them (<c>managed_paths.rs</c>), and the nodes of an expression are made of their parts. A
    /// binding makes an expression for each of its elements, all with the same path, so the parts are kept by its text.</summary>
    internal static unsafe class BindingPaths
    {
        [ThreadStatic] private static Dictionary<string, string[][]>? s_known;

        private static string[][] Read(string text, bool isProperty)
        {
            FerroSlice read;
            FerroNative.Check(FerroImports.Path(text, isProperty, &read));
            var parts = Array.ConvertAll(read.TakeText().Split('\u001f', StringSplitOptions.RemoveEmptyEntries), static part => part.Split('\u001e'));
            return parts is [["error", var column, var message]] ? throw new ExpressionParseException(int.Parse(column, CultureInfo.InvariantCulture), message) : parts;
        }

        private static string[][] PartsOf(string path)
        {
            if ((s_known ??= new()).TryGetValue(path, out var parts)) return parts;
            if (s_known.Count == 1024) s_known.Clear();
            return s_known[path] = Read(path, isProperty: false);
        }

        /// <summary>The namespace, the owner and the name of a property.</summary>
        internal static (string? Space, string? Owner, string Name) PropertyOf(string text)
            => Read(text, isProperty: true) is [[_, var space, var owner, var name]] ? (space == "" ? null : space, owner == "" ? null : owner, name) : default;

        /// <summary>The nodes of a path, null for one that is its source; <paramref name="isRooted"/> says whether it names its source itself.</summary>
        [RequiresUnreferencedCode(TrimmingMessages.ReflectionBindingRequiresUnreferencedCodeMessage)]
        [RequiresDynamicCode(TrimmingMessages.ReflectionBindingRequiresDynamicCodeMessage)]
        internal static List<ExpressionNode>? NodesOf(string path, Func<string?, string, Type?>? types, INameScope? names, out bool isRooted)
        {
            List<ExpressionNode>? nodes = null;
            isRooted = false;
            foreach (var part in PartsOf(path))
            {
                isRooted |= part[0] is "self" or "name" or "parent";
                ExpressionNode? node = part switch
                {
                    ["property", var isOptional, var name] => new DynamicPluginPropertyAccessorNode(name, isOptional != ""),
                    ["attached", var isOptional, var space, var type, var name] => new AvaloniaPropertyAccessorNode(Attached(TypeOf(space, type), name), isOptional != ""),
                    ["indexer", .. var arguments] => new ReflectionIndexerNode(arguments),
                    ["cast", var space, var type] => new ReflectionTypeCastNode(TypeOf(space, type)),
                    ["name", var name] => new NamedElementNode(names, name),
                    ["parent", var space, var type, var level] => new ElementNode(FerroTree.Parent, type == "" ? null : TypeOf(space, type), int.Parse(level, CultureInfo.InvariantCulture)),
                    ["stream"] => new DynamicPluginStreamNode(),
                    ["not"] => new LogicalNotNode(),
                    _ => null,
                };
                if (node != null) (nodes ??= []).Add(node);
            }
            return nodes;

            Type TypeOf(string space, string name) => types?.Invoke(space, name) ?? throw new InvalidOperationException($"Unable to resolve type '{space}:{name}'.");
            static AvaloniaProperty Attached(Type owner, string name) => AvaloniaPropertyRegistry.Instance.FindRegistered(owner, name) ?? throw new InvalidOperationException($"Cannot find property {owner}.{name}.");
        }

        /// <summary>The node a relative source is, null for the object itself.</summary>
        internal static ExpressionNode? SourceOf(RelativeSource source) => (source.Mode, source.Tree) switch
        {
            (RelativeSourceMode.DataContext, _) => new DataContextNode(),
            (RelativeSourceMode.TemplatedParent, _) => new ElementNode(FerroTree.TemplatedParent),
            (RelativeSourceMode.Self, _) => null,
            (RelativeSourceMode.FindAncestor, TreeType.Logical) => new ElementNode(FerroTree.Parent, source.AncestorType, source.AncestorLevel - 1),
            (RelativeSourceMode.FindAncestor, TreeType.Visual) => new ElementNode(FerroTree.VisualParent, source.AncestorType, source.AncestorLevel - 1),
            _ => throw new NotSupportedException("Unsupported RelativeSource mode."),
        };

        /// <summary>The nodes of a template binding whose values .NET converts.</summary>
        internal static List<ExpressionNode> NodesOf(TemplateBinding binding)
            => binding.Property is { } source ? [new ElementNode(FerroTree.TemplatedParent, isTemplateBinding: true), new AvaloniaPropertyAccessorNode(source, acceptsNull: false)] : [new ElementNode(FerroTree.TemplatedParent, isTemplateBinding: true)];

        /// <summary>The node of the data context: a binding of that itself starts at the one of the parent.</summary>
        internal static ExpressionNode DataContextOf(AvaloniaProperty? target) => target == StyledElement.DataContextProperty ? new ParentDataContextNode() : new DataContextNode();
    }

    /// <summary>What FerroUI asks of the bindings of .NET (<c>managed_binding.rs</c>): the setter of a style and a key frame have one for each of
    /// their elements, a control may give an element it made one, and may have a converter.</summary>
    internal static unsafe partial class NativeBindings
    {
        [ThreadStatic] private static char[]? s_text;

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

namespace Avalonia.Data.Core.ExpressionNodes
{
    /// <summary>The element a binding starts at: an ancestor of its object, of a type and at a level, or the control its template is for. FerroUI
    /// finds it, and tells the node which it is whenever that is another one (<c>managed_elements.rs</c>).</summary>
    internal sealed unsafe partial class ElementNode(FerroTree tree, Type? type = null, int level = 0, bool isTemplateBinding = false) : SourceNode
    {
        private long _following;

        public bool IsTemplateBinding => isTemplateBinding;
        private bool IsIn(object? element) => tree == FerroTree.VisualParent ? element is Visual : element is StyledElement;
        private bool IsWanted(object? element) => type!.IsInstanceOfType(element);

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
            _following = 0;
            FerroFreed.Take();
        }

        private static void Found(ElementNode node, nint place) => node.Take(AvaloniaObject.At(place));

        private void Take(AvaloniaObject? found)
        {
            if (found is null && tree != FerroTree.TemplatedParent) SetError("Ancestor not found.");
            // A template binding has no value before its element is in a template.
            else if (found is not null || !IsTemplateBinding || Value != AvaloniaProperty.UnsetValue) SetValue(found);
        }

        private static bool Is(ElementNode node, nint place) => node.IsWanted(AvaloniaObject.At(place));
    }
}
