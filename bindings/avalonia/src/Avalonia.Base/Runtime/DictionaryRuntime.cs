#nullable enable
#pragma warning disable CS8714 // the key of the generated type has no notnull constraint
using System;
using System.Collections;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Linq;

namespace Avalonia.Collections
{
    /// <summary>A dictionary that tells its changes.</summary>
    public partial class AvaloniaDictionary<TKey, TValue>
    {
        private Dictionary<TKey, TValue> _inner;
        private IDictionary Untyped => _inner;

        public AvaloniaDictionary() => _inner = new();
        public AvaloniaDictionary(int capacity) => _inner = new(capacity);
        public AvaloniaDictionary(IDictionary<TKey, TValue> dictionary, IEqualityComparer<TKey>? comparer = null) => _inner = new(dictionary, comparer);

        public event NotifyCollectionChangedEventHandler? CollectionChanged;
        public event PropertyChangedEventHandler? PropertyChanged;

        public int Count => _inner.Count;
        public bool IsReadOnly => false;
        public ICollection<TKey> Keys => _inner.Keys;
        public ICollection<TValue> Values => _inner.Values;

        public TValue this[TKey key]
        {
            get => _inner[key];
            set
            {
                bool replaced = _inner.TryGetValue(key, out var old);
                _inner[key] = value;
                if (!replaced) { Tell(NotifyCollectionChangedAction.Add, key, value); return; }
                PropertyChanged?.Invoke(this, new($"Item[{key}]"));
                CollectionChanged?.Invoke(this, new(NotifyCollectionChangedAction.Replace, new KeyValuePair<TKey, TValue>(key, value), new KeyValuePair<TKey, TValue>(key, old!)));
            }
        }

        public void Add(TKey key, TValue value)
        {
            _inner.Add(key, value);
            Tell(NotifyCollectionChangedAction.Add, key, value);
        }

        public bool Remove(TKey key)
        {
            if (!_inner.Remove(key, out var value)) return false;
            Tell(NotifyCollectionChangedAction.Remove, key, value);
            return true;
        }

        public void Clear()
        {
            var old = _inner;
            _inner = new(old.Comparer);
            PropertyChanged?.Invoke(this, new(nameof(Count)));
            PropertyChanged?.Invoke(this, new("Item"));
            CollectionChanged?.Invoke(this, new(NotifyCollectionChangedAction.Remove, old.ToArray(), -1));
        }

        private void Tell(NotifyCollectionChangedAction action, TKey key, TValue value)
        {
            PropertyChanged?.Invoke(this, new(nameof(Count)));
            PropertyChanged?.Invoke(this, new($"Item[{key}]"));
            CollectionChanged?.Invoke(this, new(action, new[] { new KeyValuePair<TKey, TValue>(key, value) }, -1));
        }

        public bool ContainsKey(TKey key) => _inner.ContainsKey(key);
        public bool TryGetValue(TKey key, out TValue value) => _inner.TryGetValue(key, out value!);
        public void CopyTo(KeyValuePair<TKey, TValue>[] array, int arrayIndex) => ((ICollection<KeyValuePair<TKey, TValue>>)_inner).CopyTo(array, arrayIndex);
        public IEnumerator<KeyValuePair<TKey, TValue>> GetEnumerator() => _inner.GetEnumerator();

        IEnumerator IEnumerable.GetEnumerator() => _inner.GetEnumerator();
        IEnumerable<TKey> IReadOnlyDictionary<TKey, TValue>.Keys => _inner.Keys;
        IEnumerable<TValue> IReadOnlyDictionary<TKey, TValue>.Values => _inner.Values;
        void ICollection<KeyValuePair<TKey, TValue>>.Add(KeyValuePair<TKey, TValue> item) => Add(item.Key, item.Value);
        bool ICollection<KeyValuePair<TKey, TValue>>.Contains(KeyValuePair<TKey, TValue> item) => _inner.Contains(item);
        bool ICollection<KeyValuePair<TKey, TValue>>.Remove(KeyValuePair<TKey, TValue> item) => Remove(item.Key);
        object? IDictionary.this[object key] { get => Untyped[key]; set => this[(TKey)key] = (TValue)value!; }
        ICollection IDictionary.Keys => _inner.Keys;
        ICollection IDictionary.Values => _inner.Values;
        bool IDictionary.IsFixedSize => false;
        bool IDictionary.Contains(object key) => Untyped.Contains(key);
        void IDictionary.Add(object key, object? value) => Add((TKey)key, (TValue)value!);
        IDictionaryEnumerator IDictionary.GetEnumerator() => Untyped.GetEnumerator();
        void IDictionary.Remove(object key) => Remove((TKey)key);
        object ICollection.SyncRoot => Untyped.SyncRoot;
        bool ICollection.IsSynchronized => false;
        void ICollection.CopyTo(Array array, int index) => Untyped.CopyTo(array, index);
    }

    public static partial class AvaloniaDictionaryExtensions
    {
        /// <summary>Calls for each entry, those there are and those that come, until it is disposed.</summary>
        public static IDisposable ForEachItem<TKey, TValue>(this IAvaloniaReadOnlyDictionary<TKey, TValue> collection, Action<TKey, TValue> added, Action<TKey, TValue> removed, Action reset, bool weakSubscription = false)
        {
            void Changed(object? sender, NotifyCollectionChangedEventArgs e)
            {
                if (e.Action == NotifyCollectionChangedAction.Reset)
                {
                    reset();
                    foreach (var entry in collection) added(entry.Key, entry.Value);
                    return;
                }
                foreach (KeyValuePair<TKey, TValue> entry in e.OldItems ?? Array.Empty<object>()) removed(entry.Key, entry.Value);
                foreach (KeyValuePair<TKey, TValue> entry in e.NewItems ?? Array.Empty<object>()) added(entry.Key, entry.Value);
            }
            foreach (var entry in collection) added(entry.Key, entry.Value);
            collection.CollectionChanged += Changed;
            return new Ended(() => collection.CollectionChanged -= Changed);
        }

        private sealed class Ended(Action end) : IDisposable
        {
            private Action? _end = end;
            public void Dispose() { _end?.Invoke(); _end = null; }
        }
    }
}
