#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.Linq;
using System.Threading;
using Avalonia.Animation;
using Avalonia.Collections;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Interactivity;
using Avalonia.LogicalTree;
using Avalonia.Metadata;
using Avalonia.Styling;

namespace Avalonia.Controls
{
    public readonly partial struct ResourcesChangedEventArgs
    {
        private static int s_nextSequence;

        internal static readonly ResourcesChangedEventArgs Empty = new(0);

        public ResourcesChangedEventArgs(int SequenceNumber)
        {
            this.SequenceNumber = SequenceNumber;
        }

        public int SequenceNumber { get; init; }

        public static ResourcesChangedEventArgs Create() => new(Interlocked.Increment(ref s_nextSequence));

        public void Deconstruct(out int SequenceNumber) => SequenceNumber = this.SequenceNumber;

        public bool Equals(ResourcesChangedEventArgs other) => SequenceNumber == other.SequenceNumber;
        public override bool Equals(object? obj) => obj is ResourcesChangedEventArgs other && Equals(other);
        public override int GetHashCode() => SequenceNumber.GetHashCode();
        public override string ToString() => $"ResourcesChangedEventArgs {{ SequenceNumber = {SequenceNumber} }}";
        public static bool operator ==(ResourcesChangedEventArgs left, ResourcesChangedEventArgs right) => left.Equals(right);
        public static bool operator !=(ResourcesChangedEventArgs left, ResourcesChangedEventArgs right) => !left.Equals(right);
    }

    public static partial class PseudoClassesExtensions
    {
        public static void Set(this IPseudoClasses classes, string name, bool value)
        {
            if (classes is null) throw new ArgumentNullException(nameof(classes));
            if (value) classes.Add(name);
            else classes.Remove(name);
        }
    }

    public abstract partial class ResourceProvider
    {
        private List<IResourceHost>? _owners;

        protected override ulong CreateNativeFerroHandle() => 0;

        public ResourceProvider() { }

        public ResourceProvider(IResourceHost? owner)
        {
            if (owner != null)
                ((IResourceProvider)this).AddOwner(owner);
        }

        public abstract bool HasResources { get; }

        public IResourceHost? Owner => _owners != null && _owners.Count > 0 ? _owners[0] : null;

        internal IReadOnlyList<IResourceHost> Owners => (IReadOnlyList<IResourceHost>?)_owners ?? Array.Empty<IResourceHost>();

        public event EventHandler? OwnerChanged;

        protected virtual void OnAddOwner(IResourceHost owner) { }
        protected virtual void OnRemoveOwner(IResourceHost owner) { }

        protected void RaiseResourcesChanged()
        {
            if (_owners == null || _owners.Count == 0) return;
            var args = ResourcesChangedEventArgs.Create();
            var snapshot = _owners.ToArray();
            for (int i = 0; i < snapshot.Length; i++)
                snapshot[i].NotifyHostedResourcesChanged(args);
        }

        public abstract bool TryGetResource(object key, ThemeVariant? theme, out object? value);

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            _owners ??= new List<IResourceHost>(1);
            if (_owners.Contains(owner)) return;
            _owners.Add(owner);
            OnAddOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
            if (HasResources)
                owner.NotifyHostedResourcesChanged(ResourcesChangedEventArgs.Create());
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (_owners == null || !_owners.Remove(owner)) return;
            OnRemoveOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
            if (HasResources)
                owner.NotifyHostedResourcesChanged(ResourcesChangedEventArgs.Create());
        }
    }

    public partial class ResourceDictionary
    {
        private readonly Dictionary<object, object?> _inner = new();
        private readonly Dictionary<object, (Func<IServiceProvider?, object?> Factory, bool Shared)> _deferred = new();
        private readonly AvaloniaList<IResourceProvider> _merged;
        private readonly ThemeDictionaryMap _themeDicts;
        private ThemeVariant? _themeKey;

        public ResourceDictionary()
        {
            _merged = CreateMergedList();
            _themeDicts = new ThemeDictionaryMap(this);
        }

        public ResourceDictionary(IResourceHost? owner)
        {
            _merged = CreateMergedList();
            _themeDicts = new ThemeDictionaryMap(this);
            if (owner != null)
                ((IResourceProvider)this).AddOwner(owner);
        }

        private AvaloniaList<IResourceProvider> CreateMergedList()
        {
            var list = new AvaloniaList<IResourceProvider> { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += OnMergedDictionariesChanged;
            return list;
        }

        private void OnMergedDictionariesChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            var owners = Owners;
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                {
                    if (item is IResourceProvider rp)
                    {
                        for (int i = 0; i < owners.Count; i++)
                            rp.RemoveOwner(owners[i]);
                    }
                }
            }
            if (e.NewItems != null)
            {
                foreach (var item in e.NewItems)
                {
                    if (item is IResourceProvider rp)
                    {
                        for (int i = 0; i < owners.Count; i++)
                            rp.AddOwner(owners[i]);
                    }
                }
            }
        }

        public sealed override bool HasResources
        {
            get
            {
                if (_inner.Count > 0 || _deferred.Count > 0) return true;
                if (_merged != null)
                {
                    for (int i = 0; i < _merged.Count; i++)
                        if (_merged[i].HasResources) return true;
                }
                if (_themeDicts != null)
                {
                    foreach (var td in _themeDicts.Values)
                        if (td.HasResources) return true;
                }
                return false;
            }
        }

        public int Count => _inner.Count + _deferred.Count;
        public ICollection<object> Keys => _inner.Keys;
        public ICollection<object?> Values => _inner.Values;
        public IList<IResourceProvider> MergedDictionaries => _merged;
        public IDictionary<ThemeVariant, IThemeVariantProvider> ThemeDictionaries => _themeDicts;

        public object? this[object key]
        {
            get
            {
                if (key is null) throw new ArgumentNullException(nameof(key));
                if (TryGetValue(key, out var v)) return v;
                return null;
            }
            set
            {
                if (key is null) throw new ArgumentNullException(nameof(key));
                _deferred.Remove(key);
                _inner[key] = value;
                RaiseResourcesChanged();
            }
        }

        public void Add(object key, object? value)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            _inner.Add(key, value);
            RaiseResourcesChanged();
        }

        public void AddDeferred(object key, Func<IServiceProvider, object> factory)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (factory is null) throw new ArgumentNullException(nameof(factory));
            _deferred[key] = (sp => factory(sp!), true);
            RaiseResourcesChanged();
        }

        public void AddDeferred(object key, IDeferredContent deferredContent)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (deferredContent is null) throw new ArgumentNullException(nameof(deferredContent));
            _deferred[key] = (sp => deferredContent.Build(sp!), true);
            RaiseResourcesChanged();
        }

        public void AddNotSharedDeferred(object key, IDeferredContent deferredContent)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (deferredContent is null) throw new ArgumentNullException(nameof(deferredContent));
            _deferred[key] = (sp => deferredContent.Build(sp!), false);
            RaiseResourcesChanged();
        }

        public void EnsureCapacity(int capacity) => _inner.EnsureCapacity(capacity);

        public void SetItems(IEnumerable<KeyValuePair<object, object>> values)
        {
            if (values is null) throw new ArgumentNullException(nameof(values));
            bool changed = false;
            foreach (var kv in values)
            {
                _deferred.Remove(kv.Key);
                _inner[kv.Key] = kv.Value;
                changed = true;
            }
            if (changed) RaiseResourcesChanged();
        }

        public void Clear()
        {
            if (_inner.Count == 0 && _deferred.Count == 0) return;
            _inner.Clear();
            _deferred.Clear();
            RaiseResourcesChanged();
        }

        public bool ContainsKey(object key)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            return _inner.ContainsKey(key) || _deferred.ContainsKey(key);
        }

        public bool Remove(object key)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            bool removed = _inner.Remove(key) | _deferred.Remove(key);
            if (removed) RaiseResourcesChanged();
            return removed;
        }

        public bool TryGetValue(object key, out object? value)
        {
            if (key is null) throw new ArgumentNullException(nameof(key));
            if (_inner.TryGetValue(key, out value))
                return true;
            if (_deferred.TryGetValue(key, out var def))
            {
                value = def.Factory(null);
                if (def.Shared)
                {
                    _deferred.Remove(key);
                    _inner[key] = value;
                }
                return true;
            }
            value = null;
            return false;
        }

        public IEnumerator<KeyValuePair<object, object?>> GetEnumerator() => _inner.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _inner.GetEnumerator();

        bool ICollection<KeyValuePair<object, object?>>.IsReadOnly => false;
        void ICollection<KeyValuePair<object, object?>>.Add(KeyValuePair<object, object?> item) => Add(item.Key, item.Value);
        bool ICollection<KeyValuePair<object, object?>>.Contains(KeyValuePair<object, object?> item) => _inner.TryGetValue(item.Key, out var v) && Equals(v, item.Value);
        void ICollection<KeyValuePair<object, object?>>.CopyTo(KeyValuePair<object, object?>[] array, int arrayIndex) => ((ICollection<KeyValuePair<object, object?>>)_inner).CopyTo(array, arrayIndex);
        bool ICollection<KeyValuePair<object, object?>>.Remove(KeyValuePair<object, object?> item) => ((ICollection<KeyValuePair<object, object?>>)_inner).Contains(item) && Remove(item.Key);

        ThemeVariant? IThemeVariantProvider.Key { get => _themeKey; set => _themeKey = value; }

        protected sealed override void OnAddOwner(IResourceHost owner)
        {
            for (int i = 0; i < _merged.Count; i++)
                _merged[i].AddOwner(owner);
            foreach (var td in _themeDicts.Values)
                td.AddOwner(owner);
        }

        protected sealed override void OnRemoveOwner(IResourceHost owner)
        {
            for (int i = 0; i < _merged.Count; i++)
                _merged[i].RemoveOwner(owner);
            foreach (var td in _themeDicts.Values)
                td.RemoveOwner(owner);
        }

        public override bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (key is null) { value = null; return false; }

            if (_themeDicts.Count > 0)
            {
                var cur = theme ?? ThemeVariant.Default;
                while (cur != null)
                {
                    if (_themeDicts.TryGetValue(cur, out var tvp) && tvp.TryGetResource(key, theme, out value))
                        return true;
                    cur = cur.InheritVariant;
                }
                if (_themeDicts.TryGetValue(ThemeVariant.Default, out var defTvp) && defTvp.TryGetResource(key, theme, out value))
                    return true;
            }

            if (TryGetValue(key, out value))
                return true;

            for (int i = _merged.Count - 1; i >= 0; i--)
            {
                if (_merged[i].TryGetResource(key, theme, out value))
                    return true;
            }

            value = null;
            return false;
        }

        private sealed class ThemeDictionaryMap(ResourceDictionary parent) : IDictionary<ThemeVariant, IThemeVariantProvider>
        {
            private readonly Dictionary<ThemeVariant, IThemeVariantProvider> _map = new();

            private void AttachOwners(IThemeVariantProvider provider)
            {
                var owners = parent.Owners;
                for (int i = 0; i < owners.Count; i++)
                    provider.AddOwner(owners[i]);
            }

            private void DetachOwners(IThemeVariantProvider provider)
            {
                var owners = parent.Owners;
                for (int i = 0; i < owners.Count; i++)
                    provider.RemoveOwner(owners[i]);
            }

            public IThemeVariantProvider this[ThemeVariant key]
            {
                get => _map[key];
                set
                {
                    if (_map.TryGetValue(key, out var old)) DetachOwners(old);
                    _map[key] = value;
                    if (value != null) { value.Key = key; AttachOwners(value); }
                }
            }

            public ICollection<ThemeVariant> Keys => _map.Keys;
            public ICollection<IThemeVariantProvider> Values => _map.Values;
            public int Count => _map.Count;
            public bool IsReadOnly => false;

            public void Add(ThemeVariant key, IThemeVariantProvider value)
            {
                _map.Add(key, value);
                if (value != null) { value.Key = key; AttachOwners(value); }
            }

            public void Add(KeyValuePair<ThemeVariant, IThemeVariantProvider> item) => Add(item.Key, item.Value);

            public void Clear()
            {
                var vals = _map.Values.ToArray();
                _map.Clear();
                foreach (var v in vals) DetachOwners(v);
            }

            public bool Contains(KeyValuePair<ThemeVariant, IThemeVariantProvider> item) => ((ICollection<KeyValuePair<ThemeVariant, IThemeVariantProvider>>)_map).Contains(item);
            public bool ContainsKey(ThemeVariant key) => _map.ContainsKey(key);
            public void CopyTo(KeyValuePair<ThemeVariant, IThemeVariantProvider>[] array, int arrayIndex) => ((ICollection<KeyValuePair<ThemeVariant, IThemeVariantProvider>>)_map).CopyTo(array, arrayIndex);
            public IEnumerator<KeyValuePair<ThemeVariant, IThemeVariantProvider>> GetEnumerator() => _map.GetEnumerator();
            IEnumerator IEnumerable.GetEnumerator() => _map.GetEnumerator();

            public bool Remove(ThemeVariant key)
            {
                if (_map.Remove(key, out var old))
                {
                    DetachOwners(old);
                    return true;
                }
                return false;
            }

            public bool Remove(KeyValuePair<ThemeVariant, IThemeVariantProvider> item) => Remove(item.Key);
            public bool TryGetValue(ThemeVariant key, out IThemeVariantProvider value) => _map.TryGetValue(key, out value!);
        }
    }
}

namespace Avalonia.Controls.Templates
{
    public partial class TemplateResult<T>
    {
        public TemplateResult(T result, INameScope nameScope)
        {
            Result = result;
            NameScope = nameScope;
        }

        protected internal TemplateResult()
        {
            Result = default!;
            NameScope = new NameScope();
        }

        public INameScope NameScope { get; }
        public T Result { get; }
        public void Deconstruct(out T result, out INameScope scope) { result = Result; scope = NameScope; }
        object? ITemplateResult.Result => Result;
    }
}

namespace Avalonia.Styling
{
    internal struct SelectorEvalResult
    {
        public bool StructuralMatch;
        public bool IsDynamic;
        public bool IsActiveNow;
        public HashSet<StyledElement>? WatchedClassElements;
        public List<(StyledElement Element, AvaloniaProperty Property)>? WatchedProperties;

        public void AddWatchedClass(StyledElement el)
        {
            WatchedClassElements ??= new HashSet<StyledElement>();
            WatchedClassElements.Add(el);
        }

        public void AddWatchedProperty(StyledElement el, AvaloniaProperty prop)
        {
            WatchedProperties ??= new List<(StyledElement, AvaloniaProperty)>();
            WatchedProperties.Add((el, prop));
        }

        public void MergeWatchersFrom(in SelectorEvalResult other)
        {
            if (other.WatchedClassElements != null)
            {
                WatchedClassElements ??= new HashSet<StyledElement>();
                foreach (var e in other.WatchedClassElements) WatchedClassElements.Add(e);
            }
            if (other.WatchedProperties != null)
            {
                WatchedProperties ??= new List<(StyledElement, AvaloniaProperty)>();
                WatchedProperties.AddRange(other.WatchedProperties);
            }
        }
    }

    public abstract partial class Selector
    {
        protected Selector() { }
        public override string ToString() => ToString(null);
        public abstract string ToString(Style? owner);

        internal virtual Type? TargetType => null;
        internal abstract SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers);
    }

    public static partial class Selectors
    {
        public static Selector Child(this Selector? previous) => new ChildSelector(previous);
        public static Selector Class(this Selector? previous, string name) => new ClassSelector(previous, name);
        public static Selector Descendant(this Selector? previous) => new DescendantSelector(previous);
        public static Selector Is<T>(this Selector? previous) where T : StyledElement => new IsSelector(previous, typeof(T));
        public static Selector Is(this Selector? previous, Type type) => new IsSelector(previous, type);
        public static Selector Name(this Selector? previous, string name) => new NameSelector(previous, name);
        public static Selector Nesting(this Selector? previous) => new NestingSelector(previous);
        public static Selector Not(this Selector? previous, Func<Selector?, Selector> argument) => new NotSelector(previous, argument(null));
        public static Selector Not(this Selector? previous, Selector argument) => new NotSelector(previous, argument);
        public static Selector NthChild(this Selector? previous, int step, int offset) => new NthChildSelector(previous, step, offset, fromEnd: false);
        public static Selector NthLastChild(this Selector? previous, int step, int offset) => new NthChildSelector(previous, step, offset, fromEnd: true);
        public static Selector OfType<T>(this Selector? previous) where T : StyledElement => new OfTypeSelector(previous, typeof(T));
        public static Selector OfType(this Selector? previous, Type type) => new OfTypeSelector(previous, type);
        public static Selector Or(params Selector[] selectors) => new OrSelector(selectors);
        public static Selector Or(IReadOnlyList<Selector> selectors) => new OrSelector(selectors);
        public static Selector PropertyEquals<T>(this Selector? previous, AvaloniaProperty<T> property, object? value) => new PropertyEqualsSelector(previous, property, value);
        public static Selector PropertyEquals(this Selector? previous, AvaloniaProperty property, object? value) => new PropertyEqualsSelector(previous, property, value);
        public static Selector Template(this Selector? previous) => new TemplateSelector(previous);
    }

    internal static class SelectorHelper
    {
        public static SelectorEvalResult EvaluatePrevious(Selector? previous, StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            if (previous is null)
                return new SelectorEvalResult { StructuralMatch = true, IsDynamic = false, IsActiveNow = true };
            return previous.Evaluate(control, ownerStyle, collectWatchers);
        }
    }

    internal sealed class OfTypeSelector(Selector? previous, Type targetType) : Selector
    {
        internal override Type? TargetType => targetType;
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + targetType.Name;

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            if (control.StyleKey != targetType)
                return default;
            return SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
        }
    }

    internal sealed class IsSelector(Selector? previous, Type targetType) : Selector
    {
        internal override Type? TargetType => targetType;
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + $":is({targetType.Name})";

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            if (!targetType.IsAssignableFrom(control.StyleKey))
                return default;
            return SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
        }
    }

    internal sealed class NameSelector(Selector? previous, string name) : Selector
    {
        internal override Type? TargetType => previous?.TargetType;
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + "#" + name;

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            if (!string.Equals(control.Name, name, StringComparison.Ordinal))
                return default;
            return SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
        }
    }

    internal sealed class ClassSelector(Selector? previous, string className) : Selector
    {
        internal override Type? TargetType => previous?.TargetType;
        public override string ToString(Style? owner)
            => (previous?.ToString(owner) ?? "") + (className.StartsWith(':') ? className : "." + className);

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            var prev = SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
            if (!prev.StructuralMatch) return default;
            prev.IsDynamic = true;
            if (collectWatchers) prev.AddWatchedClass(control);
            if (prev.IsActiveNow && !control.Classes.Contains(className))
                prev.IsActiveNow = false;
            return prev;
        }
    }

    internal sealed class PropertyEqualsSelector(Selector? previous, AvaloniaProperty property, object? value) : Selector
    {
        internal override Type? TargetType => previous?.TargetType;
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + $"[{property.Name}={value}]";

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            var prev = SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
            if (!prev.StructuralMatch) return default;
            prev.IsDynamic = true;
            if (collectWatchers) prev.AddWatchedProperty(control, property);
            if (prev.IsActiveNow)
            {
                var current = control.GetValue(property);
                if (!Equals(current, value))
                    prev.IsActiveNow = false;
            }
            return prev;
        }
    }

    internal sealed class NestingSelector(Selector? previous) : Selector
    {
        public override string ToString(Style? owner)
        {
            if (owner?.Parent is Style ps && ps.Selector != null)
                return (previous?.ToString(owner) ?? "") + ps.Selector.ToString(ps);
            return (previous?.ToString(owner) ?? "") + "^";
        }

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            var prev = SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
            if (!prev.StructuralMatch) return default;

            if (ownerStyle is ControlTheme ct)
            {
                if (ct.TargetType != null && !ct.TargetType.IsAssignableFrom(control.StyleKey))
                    return default;
                return prev;
            }

            if (ownerStyle is Style parentStyle)
            {
                if (parentStyle.Selector is null) return default;
                var nested = parentStyle.Selector.Evaluate(control, parentStyle.Parent as StyleBase, collectWatchers);
                if (!nested.StructuralMatch) return default;
                nested.IsDynamic |= prev.IsDynamic;
                nested.IsActiveNow &= prev.IsActiveNow;
                if (collectWatchers) nested.MergeWatchersFrom(prev);
                return nested;
            }

            return default;
        }
    }

    internal sealed class TemplateSelector(Selector? previous) : Selector
    {
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + " /template/ ";

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            if (control.TemplatedParent is not StyledElement tp)
                return default;
            return SelectorHelper.EvaluatePrevious(previous, tp, ownerStyle, collectWatchers);
        }
    }

    internal sealed class ChildSelector(Selector? previous) : Selector
    {
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + " > ";

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            var parent = control.Parent;
            if (parent is null) return default;
            return SelectorHelper.EvaluatePrevious(previous, parent, ownerStyle, collectWatchers);
        }
    }

    internal sealed class DescendantSelector(Selector? previous) : Selector
    {
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + " ";

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            SelectorEvalResult combined = default;
            for (var cur = control.Parent; cur != null; cur = cur.Parent)
            {
                var r = SelectorHelper.EvaluatePrevious(previous, cur, ownerStyle, collectWatchers);
                if (r.StructuralMatch)
                {
                    if (!combined.StructuralMatch)
                    {
                        combined = r;
                    }
                    else
                    {
                        combined.IsDynamic |= r.IsDynamic;
                        combined.IsActiveNow |= r.IsActiveNow;
                        if (collectWatchers) combined.MergeWatchersFrom(r);
                    }
                    if (!combined.IsDynamic && combined.IsActiveNow)
                        return combined;
                }
            }
            return combined;
        }
    }

    internal sealed class NotSelector(Selector? previous, Selector argument) : Selector
    {
        public override string ToString(Style? owner) => (previous?.ToString(owner) ?? "") + $":not({argument.ToString(owner)})";

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            var prev = SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
            if (!prev.StructuralMatch) return default;

            var inner = argument.Evaluate(control, ownerStyle, collectWatchers);
            if (!inner.StructuralMatch)
                return prev;
            if (!inner.IsDynamic)
                return default; // Statically matched inner -> :not(...) never matches!

            prev.IsDynamic = true;
            prev.IsActiveNow = prev.IsActiveNow && !inner.IsActiveNow;
            if (collectWatchers) prev.MergeWatchersFrom(inner);
            return prev;
        }
    }

    internal sealed class OrSelector(IReadOnlyList<Selector> selectors) : Selector
    {
        public override string ToString(Style? owner) => string.Join(", ", selectors.Select(s => s.ToString(owner)));

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            SelectorEvalResult combined = default;
            for (int i = 0; i < selectors.Count; i++)
            {
                var r = selectors[i].Evaluate(control, ownerStyle, collectWatchers);
                if (r.StructuralMatch)
                {
                    if (!combined.StructuralMatch)
                    {
                        combined = r;
                    }
                    else
                    {
                        combined.IsDynamic |= r.IsDynamic;
                        combined.IsActiveNow |= r.IsActiveNow;
                        if (collectWatchers) combined.MergeWatchersFrom(r);
                    }
                }
            }
            return combined;
        }
    }

    internal sealed class NthChildSelector(Selector? previous, int step, int offset, bool fromEnd) : Selector
    {
        public override string ToString(Style? owner)
            => (previous?.ToString(owner) ?? "") + (fromEnd ? $":nth-last-child({step}n+{offset})" : $":nth-child({step}n+{offset})");

        internal override SelectorEvalResult Evaluate(StyledElement control, StyleBase? ownerStyle, bool collectWatchers)
        {
            var prev = SelectorHelper.EvaluatePrevious(previous, control, ownerStyle, collectWatchers);
            if (!prev.StructuralMatch) return default;

            var parent = control.Parent;
            if (parent is null) return default;
            var children = ((ILogical)parent).LogicalChildren;
            int idx = -1;
            for (int i = 0; i < children.Count; i++)
            {
                if (ReferenceEquals(children[i], control)) { idx = i; break; }
            }
            if (idx < 0) return default;
            int pos = fromEnd ? (children.Count - idx) : (idx + 1);
            bool matches;
            if (step == 0)
                matches = pos == offset;
            else
            {
                int diff = pos - offset;
                matches = (diff % step == 0) && (diff / step >= 0);
            }
            if (!matches) return default;
            return prev;
        }
    }

    public partial class Setter
    {
        private object? _value;

        public Setter() { }

        public Setter(AvaloniaProperty property, object? value)
        {
            Property = property;
            Value = value;
        }

        public AvaloniaProperty? Property { get; set; }

        public object? Value
        {
            get => _value;
            set
            {
                if (value is StyledElement)
                    throw new InvalidOperationException("Cannot set a control as a Setter value.");
                _value = value;
            }
        }

        public override string ToString() => $"Setter: {Property?.Name} = {Value}";
    }

    internal sealed class StyleAttachment
    {
        private readonly StyledElement _target;
        private readonly StyleValueFrame _frame;
        private readonly Selector? _selector;
        private readonly StyleBase? _ownerStyle;
        private readonly List<StyledElement>? _watchedClasses;
        private readonly List<(StyledElement Element, AvaloniaProperty Property)>? _watchedProperties;
        private readonly List<IDisposable>? _animationSubs;
        private bool _detached;

        public StyleAttachment(
            StyledElement target,
            StyleValueFrame? frame,
            Selector? selector,
            StyleBase? ownerStyle,
            in SelectorEvalResult match,
            List<IDisposable>? animationSubs = null)
        {
            _target = target;
            _frame = frame!;
            _selector = selector;
            _ownerStyle = ownerStyle;
            _animationSubs = animationSubs;

            if (match.IsDynamic && selector != null)
            {
                if (match.WatchedClassElements != null)
                {
                    _watchedClasses = new List<StyledElement>(match.WatchedClassElements);
                    for (int i = 0; i < _watchedClasses.Count; i++)
                        _watchedClasses[i].Classes.CollectionChanged += OnWatchedClassesChanged;
                }
                if (match.WatchedProperties != null)
                {
                    _watchedProperties = new List<(StyledElement, AvaloniaProperty)>(match.WatchedProperties);
                    var subscribed = new HashSet<StyledElement>();
                    for (int i = 0; i < _watchedProperties.Count; i++)
                    {
                        if (subscribed.Add(_watchedProperties[i].Element))
                            _watchedProperties[i].Element.PropertyChanged += OnWatchedPropertyChanged;
                    }
                }
            }

            if (_frame != null)
                _target.AddStyleFrame(_frame);
        }

        private void OnWatchedClassesChanged(object? sender, NotifyCollectionChangedEventArgs e) => Reevaluate();

        private void OnWatchedPropertyChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
        {
            if (_watchedProperties == null) return;
            for (int i = 0; i < _watchedProperties.Count; i++)
            {
                if (ReferenceEquals(_watchedProperties[i].Element, sender) && _watchedProperties[i].Property == e.Property)
                {
                    Reevaluate();
                    return;
                }
            }
        }

        private void Reevaluate()
        {
            if (_detached || _selector == null || _frame == null) return;
            var eval = _selector.Evaluate(_target, _ownerStyle, collectWatchers: false);
            bool active = eval.StructuralMatch && eval.IsActiveNow;
            _target.UpdateStyleFrameActive(_frame, active);
        }

        public void Detach()
        {
            if (_detached) return;
            _detached = true;
            if (_watchedClasses != null)
            {
                for (int i = 0; i < _watchedClasses.Count; i++)
                    _watchedClasses[i].Classes.CollectionChanged -= OnWatchedClassesChanged;
            }
            if (_watchedProperties != null)
            {
                var unsubscribed = new HashSet<StyledElement>();
                for (int i = 0; i < _watchedProperties.Count; i++)
                {
                    if (unsubscribed.Add(_watchedProperties[i].Element))
                        _watchedProperties[i].Element.PropertyChanged -= OnWatchedPropertyChanged;
                }
            }
            if (_animationSubs != null)
            {
                for (int i = 0; i < _animationSubs.Count; i++)
                    _animationSubs[i].Dispose();
            }
            if (_frame != null)
                _target.RemoveStyleFrame(_frame);
        }
    }

    public abstract partial class StyleBase
    {
        private readonly AvaloniaList<IStyle> _children;
        private readonly List<SetterBase> _setters = new();
        private readonly List<IAnimation> _animations = new();
        private IResourceDictionary? _resources;
        private IResourceHost? _owner;
        private IStyle? _parent;

        protected override ulong CreateNativeFerroHandle() => 0;

        protected StyleBase()
        {
            _children = new AvaloniaList<IStyle> { ResetBehavior = ResetBehavior.Remove };
            _children.CollectionChanged += OnChildrenChanged;
        }

        private void OnChildrenChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            if (e.OldItems != null)
            {
                foreach (var item in e.OldItems)
                {
                    if (item is StyleBase sb && ReferenceEquals(sb._parent, this))
                        sb._parent = null;
                    if (item is IResourceProvider rp && _owner != null)
                        rp.RemoveOwner(_owner);
                }
            }
            if (e.NewItems != null)
            {
                foreach (var item in e.NewItems)
                {
                    if (item is StyleBase sb)
                        sb._parent = this;
                    if (item is IResourceProvider rp && _owner != null)
                        rp.AddOwner(_owner);
                }
            }
        }

        public IList<IAnimation> Animations => _animations;
        public IList<IStyle> Children => _children;
        IReadOnlyList<IStyle> IStyle.Children => _children;
        public IResourceHost? Owner => _owner;
        public IStyle? Parent { get => _parent; internal set => _parent = value; }
        public IList<SetterBase> Setters => _setters;

        public IResourceDictionary Resources
        {
            get => _resources ??= CreateResources();
            set
            {
                if (ReferenceEquals(_resources, value)) return;
                if (_resources != null && _owner != null)
                    _resources.RemoveOwner(_owner);
                _resources = value;
                if (_resources != null && _owner != null)
                    _resources.AddOwner(_owner);
            }
        }

        private ResourceDictionary CreateResources() => _owner != null ? new ResourceDictionary(_owner) : new ResourceDictionary();

        public event EventHandler? OwnerChanged;

        public void Add(SetterBase setter) => _setters.Add(setter);
        public void Add(IStyle style) => _children.Add(style);

        void IAddChild.AddChild(object child)
        {
            if (child is SetterBase sb) _setters.Add(sb);
            else if (child is IStyle st) _children.Add(st);
        }

        bool IResourceNode.HasResources
        {
            get
            {
                if (_resources != null && _resources.HasResources) return true;
                for (int i = 0; i < _children.Count; i++)
                    if (_children[i].HasResources) return true;
                return false;
            }
        }

        public bool TryGetResource(object key, ThemeVariant? themeVariant, out object? result)
        {
            if (_resources != null && _resources.TryGetResource(key, themeVariant, out result))
                return true;
            for (int i = _children.Count - 1; i >= 0; i--)
            {
                if (_children[i].TryGetResource(key, themeVariant, out result))
                    return true;
            }
            result = null;
            return false;
        }

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (ReferenceEquals(_owner, owner)) return;
            _owner = owner;
            _resources?.AddOwner(owner);
            for (int i = 0; i < _children.Count; i++)
            {
                if (_children[i] is IResourceProvider rp)
                    rp.AddOwner(owner);
            }
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (!ReferenceEquals(_owner, owner)) return;
            _resources?.RemoveOwner(owner);
            for (int i = 0; i < _children.Count; i++)
            {
                if (_children[i] is IResourceProvider rp)
                    rp.RemoveOwner(owner);
            }
            _owner = null;
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        internal List<IDisposable>? AttachAnimationsTo(StyledElement target)
        {
            if (_animations.Count == 0) return null;
            List<IDisposable>? subs = null;
            for (int i = 0; i < _animations.Count; i++)
            {
                if (_animations[i] is Animation.Animation anim)
                {
                    subs ??= new List<IDisposable>(_animations.Count);
                    subs.Add(anim.ApplyTo(target));
                }
            }
            return subs;
        }

        internal List<StyleSetterEntry> BuildSetterEntries(bool hasActivator)
        {
            var entries = new List<StyleSetterEntry>(_setters.Count);
            for (int i = 0; i < _setters.Count; i++)
            {
                if (_setters[i] is Setter setter && setter.Property != null)
                {
                    if (hasActivator && setter.Property.IsDirect)
                        throw new InvalidOperationException($"Cannot set direct property '{setter.Property.Name}' in a style with an activator.");
                    entries.Add(new StyleSetterEntry(setter.Property, setter.Value));
                }
            }
            return entries;
        }
    }

    public partial class Style
    {
        public Style() { }

        public Style(Func<Selector?, Selector> selector)
        {
            if (selector is null) throw new ArgumentNullException(nameof(selector));
            Selector = selector(null);
        }

        public Selector? Selector { get; set; }

        public override string ToString() => Selector != null ? $"Style: {Selector.ToString(this)}" : "Style";

        internal void TryAttach(StyledElement target, StyleFrameKind kind, List<StyleAttachment> attachments, StyleBase? ownerStyle = null)
        {
            var effectiveOwner = ownerStyle ?? (Parent as StyleBase);
            SelectorEvalResult eval = Selector != null
                ? Selector.Evaluate(target, effectiveOwner, collectWatchers: true)
                : new SelectorEvalResult { StructuralMatch = true, IsDynamic = false, IsActiveNow = true };

            if (eval.StructuralMatch)
            {
                var entries = BuildSetterEntries(eval.IsDynamic);
                var animSubs = eval.IsActiveNow ? AttachAnimationsTo(target) : null;
                if (entries.Count > 0 || (animSubs != null && animSubs.Count > 0))
                {
                    var priority = eval.IsDynamic ? BindingPriority.StyleTrigger : BindingPriority.Style;
                    var frame = entries.Count > 0 ? new StyleValueFrame(priority, kind, entries, eval.IsActiveNow) : null;
                    attachments.Add(new StyleAttachment(target, frame, Selector, effectiveOwner, eval, animSubs));
                }
            }

            for (int i = 0; i < Children.Count; i++)
            {
                if (Children[i] is Style childStyle)
                    childStyle.TryAttach(target, kind, attachments, this);
            }
        }
    }

    public partial class ControlTheme
    {
        internal static volatile bool s_anyCreated;
        public ControlTheme() { s_anyCreated = true; }
        public ControlTheme(Type targetType) { s_anyCreated = true; TargetType = targetType; }
        public Type? TargetType { get; set; }
        public ControlTheme? BasedOn { get; set; }

        public override string ToString() => TargetType != null ? $"ControlTheme: {TargetType.Name}" : "ControlTheme";

        internal void AttachPrimaryTo(StyledElement target, List<StyleAttachment> attachments)
        {
            // Apply BasedOn chain base-first so derived theme setters override base setters.
            BasedOn?.AttachPrimaryTo(target, attachments);

            if (TargetType != null && !TargetType.IsAssignableFrom(target.StyleKey))
                return;

            var entries = BuildSetterEntries(hasActivator: false);
            var animSubs = AttachAnimationsTo(target);
            if (entries.Count > 0 || (animSubs != null && animSubs.Count > 0))
            {
                var frame = entries.Count > 0 ? new StyleValueFrame(BindingPriority.Style, StyleFrameKind.Theme, entries, isActive: true) : null;
                SelectorEvalResult staticMatch = new() { StructuralMatch = true, IsDynamic = false, IsActiveNow = true };
                attachments.Add(new StyleAttachment(target, frame, null, this, staticMatch, animSubs));
            }

            // Attach child styles that target this control directly (e.g. ^:pointerover, ^.foo)
            for (int i = 0; i < Children.Count; i++)
            {
                if (Children[i] is Style childStyle)
                    childStyle.TryAttach(target, StyleFrameKind.Theme, attachments, this);
            }
        }

        internal void AttachChildStylesToTemplateChild(StyledElement templateChild, List<StyleAttachment> attachments)
        {
            BasedOn?.AttachChildStylesToTemplateChild(templateChild, attachments);

            for (int i = 0; i < Children.Count; i++)
            {
                if (Children[i] is Style childStyle)
                    childStyle.TryAttach(templateChild, StyleFrameKind.TemplatedParentTheme, attachments, this);
            }
        }
    }

    public partial class Styles
    {
        private readonly AvaloniaList<IStyle> _items;
        private IResourceDictionary? _resources;
        private IResourceHost? _owner;

        protected override ulong CreateNativeFerroHandle() => 0;

        public Styles()
        {
            _items = CreateItems();
        }

        public Styles(IResourceHost? owner)
        {
            _items = CreateItems();
            if (owner != null)
                ((IResourceProvider)this).AddOwner(owner);
        }

        private AvaloniaList<IStyle> CreateItems()
        {
            var list = new AvaloniaList<IStyle> { ResetBehavior = ResetBehavior.Remove };
            list.CollectionChanged += OnItemsChanged;
            return list;
        }

        private void OnItemsChanged(object? sender, NotifyCollectionChangedEventArgs e)
        {
            List<IStyle>? removed = null;
            List<IStyle>? added = null;

            if (e.OldItems != null)
            {
                removed = new List<IStyle>(e.OldItems.Count);
                foreach (var item in e.OldItems)
                {
                    if (item is IStyle s)
                    {
                        removed.Add(s);
                        if (_owner != null && s is IResourceProvider rp)
                            rp.RemoveOwner(_owner);
                    }
                }
            }

            if (e.NewItems != null)
            {
                added = new List<IStyle>(e.NewItems.Count);
                foreach (var item in e.NewItems)
                {
                    if (item is IStyle s)
                    {
                        added.Add(s);
                        if (_owner != null && s is IResourceProvider rp)
                            rp.AddOwner(_owner);
                    }
                }
            }

            if (_owner is IStyleHost host)
            {
                if (removed != null && removed.Count > 0)
                    host.StylesRemoved(removed);
                if (added != null && added.Count > 0)
                    host.StylesAdded(added);
            }

            CollectionChanged?.Invoke(this, e);
        }

        public IResourceHost? Owner => _owner;
        public event EventHandler? OwnerChanged;
        public event NotifyCollectionChangedEventHandler? CollectionChanged;

        public int Count => _items.Count;
        bool ICollection<IStyle>.IsReadOnly => false;
        IReadOnlyList<IStyle> IStyle.Children => _items;

        public IResourceDictionary Resources
        {
            get => _resources ??= (_owner != null ? new ResourceDictionary(_owner) : new ResourceDictionary());
            set
            {
                if (ReferenceEquals(_resources, value)) return;
                if (_resources != null && _owner != null)
                    _resources.RemoveOwner(_owner);
                _resources = value;
                if (_resources != null && _owner != null)
                    _resources.AddOwner(_owner);
            }
        }

        public IStyle this[int index] { get => _items[index]; set => _items[index] = value; }
        public void Add(IStyle item) => _items.Add(item);
        public void AddRange(IEnumerable<IStyle> items) => _items.AddRange(items);
        public void Clear() => _items.Clear();
        public bool Contains(IStyle item) => _items.Contains(item);
        public void CopyTo(IStyle[] array, int arrayIndex) => _items.CopyTo(array, arrayIndex);
        public int IndexOf(IStyle item) => _items.IndexOf(item);
        public void Insert(int index, IStyle item) => _items.Insert(index, item);
        public void InsertRange(int index, IEnumerable<IStyle> items) => _items.InsertRange(index, items);
        public void Move(int oldIndex, int newIndex) => _items.Move(oldIndex, newIndex);
        public void MoveRange(int oldIndex, int count, int newIndex) => _items.MoveRange(oldIndex, count, newIndex);
        public bool Remove(IStyle item) => _items.Remove(item);
        public void RemoveAll(IEnumerable<IStyle> items) => _items.RemoveAll(items);
        public void RemoveAt(int index) => _items.RemoveAt(index);
        public void RemoveRange(int index, int count) => _items.RemoveRange(index, count);
        public AvaloniaList<IStyle>.Enumerator GetEnumerator() => _items.GetEnumerator();
        IEnumerator<IStyle> IEnumerable<IStyle>.GetEnumerator() => _items.GetEnumerator();
        IEnumerator IEnumerable.GetEnumerator() => _items.GetEnumerator();

        bool IResourceNode.HasResources
        {
            get
            {
                if (_resources != null && _resources.HasResources) return true;
                for (int i = 0; i < _items.Count; i++)
                    if (_items[i].HasResources) return true;
                return false;
            }
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (_resources != null && _resources.TryGetResource(key, theme, out value))
                return true;
            for (int i = _items.Count - 1; i >= 0; i--)
            {
                if (_items[i].TryGetResource(key, theme, out value))
                    return true;
            }
            value = null;
            return false;
        }

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (ReferenceEquals(_owner, owner)) return;
            _owner = owner;
            _resources?.AddOwner(owner);
            for (int i = 0; i < _items.Count; i++)
            {
                if (_items[i] is IResourceProvider rp)
                    rp.AddOwner(owner);
            }
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (owner is null) throw new ArgumentNullException(nameof(owner));
            if (!ReferenceEquals(_owner, owner)) return;
            _resources?.RemoveOwner(owner);
            for (int i = 0; i < _items.Count; i++)
            {
                if (_items[i] is IResourceProvider rp)
                    rp.RemoveOwner(owner);
            }
            _owner = null;
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        internal void TryAttachAll(StyledElement target, List<StyleAttachment> attachments)
        {
            for (int i = 0; i < _items.Count; i++)
            {
                var item = _items[i];
                if (item is Style st)
                    st.TryAttach(target, StyleFrameKind.Style, attachments);
                else if (item is Styles nested)
                    nested.TryAttachAll(target, attachments);
                else
                    AttachGenericIStyle(item, target, attachments);
            }
        }

        internal static void AttachGenericIStyle(IStyle style, StyledElement target, List<StyleAttachment> attachments)
        {
            if (style is Style st)
            {
                st.TryAttach(target, StyleFrameKind.Style, attachments);
                return;
            }
            if (style is Styles sts)
            {
                sts.TryAttachAll(target, attachments);
                return;
            }
            var children = style.Children;
            if (children != null)
            {
                for (int i = 0; i < children.Count; i++)
                    AttachGenericIStyle(children[i], target, attachments);
            }
        }
    }
}

namespace Avalonia.Input
{
    public partial class FocusChangedEventArgs
    {
        public FocusChangedEventArgs(RoutedEvent routedEvent) : base(routedEvent) { }
        protected internal FocusChangedEventArgs() { }
    }

    public partial class FocusManager
    {
        private readonly Dictionary<IFocusScope, IInputElement?> _scopeFocus = new();
        private IInputElement? _focused;
        private IFocusScope? _currentScope;

        public IInputElement? GetFocusedElement() => _focused;

        public IInputElement? GetFocusedElement(IFocusScope scope)
            => scope != null && _scopeFocus.TryGetValue(scope, out var el) ? el : null;

        public void SetFocusScope(IFocusScope scope)
        {
            _currentScope = scope;
            if (scope != null && _scopeFocus.TryGetValue(scope, out var el) && el != null)
                Focus(el);
        }

        public void RemoveFocusRoot(IFocusScope scope)
        {
            if (scope != null)
            {
                _scopeFocus.Remove(scope);
                if (ReferenceEquals(_currentScope, scope))
                    _currentScope = null;
            }
        }

        public bool Focus(IInputElement? element, NavigationMethod method = NavigationMethod.Unspecified, KeyModifiers keyModifiers = KeyModifiers.None)
        {
            if (element == null)
            {
                SetFocusedElement(null, method, keyModifiers);
                return true;
            }
            if (element is InputElement ie && (!ie.IsEffectivelyEnabled || !ie.IsEffectivelyVisible))
                return false;
            SetFocusedElement(element, method, keyModifiers);
            return true;
        }

        internal void SetFocusedElement(IInputElement? next, NavigationMethod method, KeyModifiers keyModifiers)
        {
            var prev = _focused;
            if (ReferenceEquals(prev, next))
                return;

            _focused = next;

            if (prev is InputElement prevIe)
                prevIe.SetFocusedInternal(false, prev, next, method, keyModifiers);

            if (next is InputElement nextIe)
            {
                var scope = FindFocusScope(nextIe);
                if (scope != null)
                {
                    _currentScope = scope;
                    _scopeFocus[scope] = next;
                }
                nextIe.SetFocusedInternal(true, prev, next, method, keyModifiers);
            }
        }

        private static IFocusScope? FindFocusScope(Visual v)
        {
            for (Visual? cur = v; cur != null; cur = cur.VisualParent)
                if (cur is IFocusScope scope) return scope;
            return null;
        }
    }

    public partial class InputElement
    {
        private static readonly FocusManager s_globalFocusManager = new();
        private bool _isEffectivelyEnabled = true;
        private bool _isFocused;
        private bool _isKeyboardFocusWithin;
        private List<KeyBinding>? _keyBindings;

        static InputElement()
        {
            KeyDownEvent.AddClassHandler<InputElement>((x, e) => x.OnKeyDown(e));
            KeyUpEvent.AddClassHandler<InputElement>((x, e) => x.OnKeyUp(e));
            GotFocusEvent.AddClassHandler<InputElement>((x, e) => x.OnGotFocus(e));
            LostFocusEvent.AddClassHandler<InputElement>((x, e) => x.OnLostFocus(e));
            GettingFocusEvent.AddClassHandler<InputElement>((x, e) => x.OnGettingFocus(e));
            LosingFocusEvent.AddClassHandler<InputElement>((x, e) => x.OnLosingFocus(e));
            PointerPressedEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerPressed(e));
            PointerReleasedEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerReleased(e));
            PointerMovedEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerMoved(e));
            PointerEnteredEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerEntered(e));
            PointerExitedEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerExited(e));
            PointerWheelChangedEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerWheelChanged(e));
            PointerCaptureLostEvent.AddClassHandler<InputElement>((x, e) => x.OnPointerCaptureLost(e));
            TappedEvent.AddClassHandler<InputElement>((x, e) => x.OnTapped(e));
            DoubleTappedEvent.AddClassHandler<InputElement>((x, e) => x.OnDoubleTapped(e));
            RightTappedEvent.AddClassHandler<InputElement>((x, e) => x.OnRightTapped(e));
            TextInputEvent.AddClassHandler<InputElement>((x, e) => x.OnTextInput(e));
        }

        public bool IsEffectivelyEnabled => _isEffectivelyEnabled;
        public bool IsFocused => _isFocused;
        public bool IsKeyboardFocusWithin => _isKeyboardFocusWithin;
        public List<KeyBinding> KeyBindings => _keyBindings ??= new List<KeyBinding>();

        public bool Focus(NavigationMethod method = NavigationMethod.Unspecified, KeyModifiers keyModifiers = KeyModifiers.None)
        {
            if (!IsEffectivelyEnabled || !IsEffectivelyVisible)
                return false;
            var fm = GetFocusManager();
            return fm.Focus(this, method, keyModifiers);
        }

        internal virtual FocusManager? GetLocalFocusManager() => null;

        private FocusManager GetFocusManager()
        {
            for (Visual? cur = this; cur != null; cur = cur.VisualParent)
            {
                if (cur is InputElement ie && ie.GetLocalFocusManager() is { } lfm)
                    return lfm;
                if (cur is IInputRoot root && root.FocusManager is FocusManager rfm)
                    return rfm;
            }
            return s_globalFocusManager;
        }

        internal void SetFocusedInternal(bool focused, IInputElement? oldFocused, IInputElement? newFocused, NavigationMethod method, KeyModifiers keyModifiers)
        {
            if (_isFocused == focused) return;
            var old = _isFocused;
            _isFocused = focused;
            SetDirectStoreValue(IsFocusedProperty, focused);
            PseudoClasses.Set(":focus", focused);
            PseudoClasses.Set(":focus-visible", focused && (method == NavigationMethod.Tab || method == NavigationMethod.Directional));
            RaisePropertyChanged(IsFocusedProperty, old, focused);
            UpdateKeyboardFocusWithinAncestors(focused);

            var args = new FocusChangedEventArgs(focused ? GotFocusEvent : LostFocusEvent)
            {
                OldFocusedElement = oldFocused!,
                NewFocusedElement = newFocused!,
                NavigationMethod = method,
                KeyModifiers = keyModifiers,
                Source = this,
            };
            RaiseEvent(args);
        }

        private void UpdateKeyboardFocusWithinAncestors(bool value)
        {
            for (Visual? cur = this; cur != null; cur = cur.VisualParent)
            {
                if (cur is InputElement ie && ie._isKeyboardFocusWithin != value)
                {
                    var old = ie._isKeyboardFocusWithin;
                    ie._isKeyboardFocusWithin = value;
                    ie.SetDirectStoreValue(IsKeyboardFocusWithinProperty, value);
                    ie.PseudoClasses.Set(":focus-within", value);
                    ie.RaisePropertyChanged(IsKeyboardFocusWithinProperty, old, value);
                }
            }
        }

        protected virtual bool IsEnabledCore => IsEnabled;

        protected void UpdateIsEffectivelyEnabled()
        {
            UpdateIsEffectivelyEnabled(null);
        }

        private void UpdateIsEffectivelyEnabled(InputElement? parent)
        {
            bool parentEnabled = parent?.IsEffectivelyEnabled ?? GetParentIsEffectivelyEnabled();
            bool next = parentEnabled && IsEnabledCore;
            if (_isEffectivelyEnabled != next)
            {
                var old = _isEffectivelyEnabled;
                _isEffectivelyEnabled = next;
                SetDirectStoreValue(IsEffectivelyEnabledProperty, next);
                PseudoClasses.Set(":disabled", !next);
                RaisePropertyChanged(IsEffectivelyEnabledProperty, old, next);
                PropagateIsEffectivelyEnabledToChildren();
            }
        }

        private bool GetParentIsEffectivelyEnabled()
        {
            for (var v = VisualParent; v != null; v = v.VisualParent)
                if (v is InputElement ie) return ie.IsEffectivelyEnabled;
            for (var p = Parent; p != null; p = p.Parent)
                if (p is InputElement ie) return ie.IsEffectivelyEnabled;
            return true;
        }

        private void PropagateIsEffectivelyEnabledToChildren()
        {
            var seen = new HashSet<InputElement>();
            var vc = VisualChildren;
            for (int i = 0; i < vc.Count; i++)
            {
                if (vc[i] is InputElement child && seen.Add(child))
                    child.UpdateIsEffectivelyEnabled(this);
            }
            var lc = ((ILogical)this).LogicalChildren;
            for (int i = 0; i < lc.Count; i++)
            {
                if (lc[i] is InputElement child && seen.Add(child))
                    child.UpdateIsEffectivelyEnabled(this);
            }
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (change.Property == IsEnabledProperty)
                UpdateIsEffectivelyEnabled();
        }

        protected override void OnAttachedToVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            base.OnAttachedToVisualTreeCore(e);
            UpdateIsEffectivelyEnabled();
        }

        protected override void OnDetachedFromVisualTreeCore(VisualTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromVisualTreeCore(e);
            UpdateIsEffectivelyEnabled();
        }

        protected override void OnAttachedToLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnAttachedToLogicalTree(e);
            UpdateIsEffectivelyEnabled();
        }

        protected override void OnDetachedFromLogicalTree(LogicalTreeAttachmentEventArgs e)
        {
            base.OnDetachedFromLogicalTree(e);
            UpdateIsEffectivelyEnabled();
        }
    }
}
