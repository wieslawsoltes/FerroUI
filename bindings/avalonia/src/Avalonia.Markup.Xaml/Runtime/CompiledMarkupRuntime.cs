#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Linq;
using System.Reflection;
using Avalonia.Controls;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Data.Core;
using Avalonia.Data.Core.Plugins;
using Avalonia.Platform;

namespace Avalonia.Markup.Xaml.XamlIl.Runtime
{
    /// <summary>What the code calls that the markup compiler writes into an application.</summary>
    public static unsafe partial class XamlIlRuntimeHelpers
    {
        // The compiler writes the accessors of a property as functions and keeps one description for each property.
        public static IPropertyInfo GetPropertyInfoFromPointers<THelper, TValue>(ref IPropertyInfo? field, string name, nint getter, nint setter) where THelper : class
            => field ??= new PointerProperty(name, typeof(TValue), getter, setter);

        public static IPropertyInfo<TSource, TValue> GetTypedPropertyInfoFromPointers<THelper, TSource, TValue>(ref IPropertyInfo<TSource, TValue>? field, string name, nint getter, nint setter)
            where THelper : class where TSource : class
            => field ??= new PointerProperty<TSource, TValue>(name, getter, setter);

        private sealed class PointerProperty(string name, Type type, nint getter, nint setter) : IPropertyInfo
        {
            public string Name => name;
            public Type PropertyType => type;
            public bool CanGet => getter != 0;
            public bool CanSet => setter != 0;
            public object? Get(object target) => ((delegate* managed<object, object?>)Known(getter, name))(target);
            public void Set(object target, object? value) => ((delegate* managed<object, object?, void>)Known(setter, name))(target, value);
        }

        private sealed class PointerProperty<TSource, TValue>(string name, nint getter, nint setter) : IPropertyInfo<TSource, TValue> where TSource : class
        {
            public string Name => name;
            public Type PropertyType => typeof(TValue);
            public bool CanGet => getter != 0;
            public bool CanSet => setter != 0;
            public TValue Get(TSource target) => ((delegate* managed<TSource, TValue>)Known(getter, name))(target);
            public void Set(TSource target, TValue value) => ((delegate* managed<TSource, TValue, void>)Known(setter, name))(target, value);
            object? IPropertyInfo.Get(object target) => Get((TSource)target);
            void IPropertyInfo.Set(object target, object? value) => Set((TSource)target, (TValue)value!);
        }

        private static nint Known(nint accessor, string name)
            => accessor != 0 ? accessor : throw new NotSupportedException($"Property {name} can not be read or written this way.");

        // ---- content that is built later

        public static Func<IServiceProvider, object> DeferredTransformationFactoryV1(Func<IServiceProvider, object> builder, IServiceProvider provider)
            => DeferredTransformationFactoryV2<Control>(builder, provider);

        public static Func<IServiceProvider, object> DeferredTransformationFactoryV2<T>(Func<IServiceProvider, object> builder, IServiceProvider provider)
            => new Later<T>(builder, 0, provider).Build;

        public static IDeferredContent DeferredTransformationFactoryV3<T>(nint builder, IServiceProvider provider)
            => new Later<T>(null, builder, provider);

        /// <summary>The objects around a place in the markup in which a resource can be found, the closest one last.</summary>
        private static IResourceNode[] ResourcesAround(IAvaloniaXamlIlParentStackProvider? provider)
        {
            List<IResourceNode>? found = null;
            if (provider is IAvaloniaXamlIlEagerParentStackProvider eager)
            {
                for (var at = eager; at != null; at = at.ParentProvider)
                    for (int i = at.DirectParentsStack.Count - 1; i >= 0; i--)
                        if (at.DirectParentsStack[i] is IResourceNode node) (found ??= new(8)).Add(node);
            }
            else if (provider != null)
            {
                foreach (var parent in provider.Parents)
                    if (parent is IResourceNode node) (found ??= new(8)).Add(node);
            }
            if (found == null) return Array.Empty<IResourceNode>();
            found.Reverse();
            // The entries of one dictionary have the same surroundings.
            if (s_last is { } last && last.AsSpan().SequenceEqual(System.Runtime.InteropServices.CollectionsMarshal.AsSpan(found))) return last;
            return s_last = found.ToArray();
        }

        [ThreadStatic] private static IResourceNode[]? s_last;

        private sealed class Later<T>(Func<IServiceProvider, object>? builder, nint function, IServiceProvider provider) : IDeferredContent
        {
            private readonly IResourceNode[] _around = ResourcesAround(provider.Get<IAvaloniaXamlIlParentStackProvider>());
            private readonly object? _root = provider.Get<IRootObjectProvider>()?.RootObject;
            private readonly INameScope? _scope = provider.Get<INameScope>();

            public object Build(IServiceProvider? services)
            {
                INameScope scope = _scope == null ? new NameScope() : new ChildNameScope(_scope);
                var surroundings = new Surroundings(services, _around, _root, scope);
                var built = builder != null ? builder(surroundings) : ((delegate*<IServiceProvider, object>)function)(surroundings);
                scope.Complete();
                return new TemplateResult<T>((T)built, scope);
            }
        }

        private sealed class Surroundings(IServiceProvider? services, IResourceNode[] around, object? root, INameScope scope)
            : IAvaloniaXamlIlEagerParentStackProvider, IServiceProvider, IRootObjectProvider, IAvaloniaXamlIlControlTemplateProvider
        {
            public object RootObject => root!;
            public object IntermediateRootObject => root!;
            public IEnumerable<object> Parents => around.Reverse<object>();
            public IReadOnlyList<object> DirectParentsStack => around;
            public IAvaloniaXamlIlEagerParentStackProvider? ParentProvider => services?.Get<IAvaloniaXamlIlParentStackProvider>() as IAvaloniaXamlIlEagerParentStackProvider;

            public object? GetService(Type type)
            {
                if (type == typeof(INameScope)) return scope;
                if (type == typeof(IAvaloniaXamlIlParentStackProvider) || type == typeof(IRootObjectProvider) || type == typeof(IAvaloniaXamlIlControlTemplateProvider)) return this;
                return services?.GetService(type) ?? (type == typeof(IRuntimePlatform) ? Platform : null);
            }
        }

        private static IRuntimePlatform? Platform => AvaloniaLocator.Current.GetService<IRuntimePlatform>();
        private static T? Get<T>(this IServiceProvider services) where T : class => services.GetService(typeof(T)) as T;

        // ---- values the compiler can not assign itself

        public static void ApplyNonMatchingMarkupExtensionV1(object target, object property, IServiceProvider prov, object value)
        {
            switch (value)
            {
                case BindingBase binding when property is AvaloniaProperty bound: ((AvaloniaObject)target).Bind(bound, binding); break;
                case BindingBase: throw new ArgumentException($"A binding needs an Avalonia property, not {property}.", nameof(property));
                case UnsetValueType: if (property is AvaloniaProperty unset) ((AvaloniaObject)target).SetValue(unset, value); break;
                default: throw new ArgumentException($"A value of {value?.GetType()} can not be given to {property}.", nameof(value));
            }
        }

        // ---- services

        public static IServiceProvider CreateRootServiceProviderV2() => CreateRootServiceProviderV3(null!);
        public static IServiceProvider CreateRootServiceProviderV3(IServiceProvider? parentServiceProvider) => new RootServices(parentServiceProvider);
        public static IServiceProvider CreateInnerServiceProviderV1(IServiceProvider compiled) => new TypeServices(compiled);

        public static IAvaloniaXamlIlEagerParentStackProvider AsEagerParentStackProvider(this IAvaloniaXamlIlParentStackProvider provider)
            => provider as IAvaloniaXamlIlEagerParentStackProvider ?? new ParentStack(provider.Parents.Reverse().ToArray());

        private sealed class ParentStack(params object[] parents) : IAvaloniaXamlIlEagerParentStackProvider
        {
            public IEnumerable<object> Parents => parents.Reverse();
            public IReadOnlyList<object> DirectParentsStack => parents;
            public IAvaloniaXamlIlEagerParentStackProvider? ParentProvider => null;
        }

        private sealed class RootServices(IServiceProvider? parent) : IServiceProvider
        {
            private readonly NameScope _scope = new();
            private IAvaloniaXamlIlParentStackProvider? _parents;

            public object? GetService(Type type)
            {
                if (type == typeof(INameScope)) return _scope;
                if (type == typeof(IAvaloniaXamlIlParentStackProvider))
                    return _parents ??= parent?.Get<IAvaloniaXamlIlParentStackProvider>() ?? (Application.Current is { } application ? new ParentStack(application) : new ParentStack());
                return type == typeof(IRuntimePlatform) ? Platform : null;
            }
        }

        private sealed class TypeServices(IServiceProvider compiled) : IServiceProvider, IXamlTypeResolver
        {
            public object? GetService(Type type) => type == typeof(IXamlTypeResolver) ? this : null;

            public Type Resolve(string qualifiedTypeName)
            {
                int colon = qualifiedTypeName.IndexOf(':');
                var (prefix, name) = colon < 0 ? (string.Empty, qualifiedTypeName) : (qualifiedTypeName[..colon], qualifiedTypeName[(colon + 1)..]);
                if (compiled.Get<IAvaloniaXamlIlXmlNamespaceInfoProvider>()?.XmlNamespaces is not { } namespaces || !namespaces.TryGetValue(prefix, out var places))
                    throw new ArgumentException($"Unable to resolve namespace for type {qualifiedTypeName}");
                foreach (var place in places)
                    if (!string.IsNullOrEmpty(place.ClrAssemblyName) && Assembly.Load(new AssemblyName(place.ClrAssemblyName)).GetType($"{place.ClrNamespace}.{name}") is { } type)
                        return type;
                throw new ArgumentException($"Unable to resolve type {qualifiedTypeName} from any of the following locations: "
                    + string.Join(",", places.Select(place => $"`clr-namespace:{place.ClrNamespace};assembly={place.ClrAssemblyName}`")));
            }
        }
    }
}

namespace Avalonia.Markup.Xaml.MarkupExtensions.CompiledBindings
{
    public static partial class PropertyInfoAccessorFactory
    {
        public static IPropertyAccessor CreateInpcPropertyAccessor(WeakReference<object> target, IPropertyInfo property) => new MemberAccessor(target, property);
        public static IPropertyAccessor CreateAvaloniaPropertyAccessor(WeakReference<object> target, IPropertyInfo property) => new MemberAccessor(target, property);
        public static IPropertyAccessor CreateIndexerPropertyAccessor(WeakReference<object> target, IPropertyInfo property, int argument) => new MemberAccessor(target, property);
    }

    /// <summary>A member of an object that is told when it changes: by the property system, by the object or by its items.</summary>
    internal sealed class MemberAccessor(WeakReference<object> target, IPropertyInfo property) : IPropertyAccessor
    {
        private Action<object?>? _listener;
        private object? Target => target.TryGetTarget(out var known) ? known : null;

        public Type PropertyType => property.PropertyType;
        public object? Value => Target is { } known ? property.Get(known) : null;

        public bool SetValue(object? value, BindingPriority priority)
        {
            if (!property.CanSet || Target is not { } known) return false;
            if (property is AvaloniaProperty own && known is AvaloniaObject holder) holder.SetValue(own, value, priority);
            else property.Set(known, value);
            if (known is not AvaloniaObject) Tell();
            return true;
        }

        public void Subscribe(Action<object?> listener)
        {
            _listener = listener;
            if (Target is AvaloniaObject holder && property is AvaloniaProperty) holder.PropertyChanged += OnOwnChanged;
            else if (Target is INotifyPropertyChanged notifying) notifying.PropertyChanged += OnChanged;
            if (property.Name == "Item" && Target is INotifyCollectionChanged items) items.CollectionChanged += OnItems;
            Tell();
        }

        public void Unsubscribe()
        {
            if (Target is AvaloniaObject holder && property is AvaloniaProperty) holder.PropertyChanged -= OnOwnChanged;
            else if (Target is INotifyPropertyChanged notifying) notifying.PropertyChanged -= OnChanged;
            if (property.Name == "Item" && Target is INotifyCollectionChanged items) items.CollectionChanged -= OnItems;
            _listener = null;
        }

        public void Dispose() => Unsubscribe();

        private void OnOwnChanged(object? sender, AvaloniaPropertyChangedEventArgs e) { if (e.Property == property) Tell(); }
        private void OnItems(object? sender, NotifyCollectionChangedEventArgs e) => Tell();
        private void OnChanged(object? sender, PropertyChangedEventArgs e)
        {
            if (string.IsNullOrEmpty(e.PropertyName) || e.PropertyName == property.Name || property.Name == "Item" && e.PropertyName.StartsWith("Item", StringComparison.Ordinal)) Tell();
        }

        private void Tell()
        {
            object? value;
            try { value = Value; }
            catch (Exception e) { value = new BindingNotification(e, BindingErrorType.Error); }
            _listener?.Invoke(value);
        }
    }
}
