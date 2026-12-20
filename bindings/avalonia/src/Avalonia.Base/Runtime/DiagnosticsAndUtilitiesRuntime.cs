#nullable enable
using System;
using System.Collections.Generic;
using System.Collections.Specialized;
using System.ComponentModel;
using System.Globalization;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;
using System.Windows.Input;
using Avalonia.Data;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;

namespace Avalonia.Diagnostics
{
    public sealed partial class AvaloniaPropertyValue
    {
        internal AvaloniaPropertyValue(AvaloniaProperty property, object? value, BindingPriority priority, string? diagnostic, bool isOverriddenCurrentValue)
        {
            Property = property;
            Value = value;
            Priority = priority;
            Diagnostic = diagnostic;
            IsOverriddenCurrentValue = isOverriddenCurrentValue;
        }

        internal AvaloniaPropertyValue()
        {
            Property = null!;
        }

        public AvaloniaProperty Property { get; }
        public object? Value { get; }
        public BindingPriority Priority { get; }
        public string? Diagnostic { get; }
        public bool IsOverriddenCurrentValue { get; }
    }

    public static partial class AvaloniaObjectExtensions
    {
        public static AvaloniaPropertyValue GetDiagnostic(this AvaloniaObject o, AvaloniaProperty property)
        {
            if (o is null) throw new ArgumentNullException(nameof(o));
            if (property is null) throw new ArgumentNullException(nameof(property));
            return o.GetDiagnosticCore(property);
        }
    }
}

namespace Avalonia.Input
{
    public sealed partial class DataTransfer
    {
        private readonly List<DataTransferItem> _items = new();

        public DataTransfer() { }

        public IReadOnlyList<DataFormat> Formats
        {
            get
            {
                var set = new List<DataFormat>();
                foreach (var item in _items)
                {
                    foreach (var f in item.Formats)
                    {
                        if (!set.Contains(f)) set.Add(f);
                    }
                }
                return set;
            }
        }

        public IReadOnlyList<DataTransferItem> Items => _items;
        IReadOnlyList<IDataTransferItem> IDataTransfer.Items => _items;
        IReadOnlyList<IAsyncDataTransferItem> IAsyncDataTransfer.Items => _items;

        public void Add(DataTransferItem item)
        {
            if (item is null) throw new ArgumentNullException(nameof(item));
            _items.Add(item);
        }

        void IDisposable.Dispose() { }
    }

    public sealed partial class DataTransferItem
    {
        private readonly List<(DataFormat Format, Func<object?> Getter)> _entries = new();

        public DataTransferItem() { }

        public IReadOnlyList<DataFormat> Formats => _entries.Select(e => e.Format).ToList();

        public static DataTransferItem Create<T>(DataFormat<T> format, T value) where T : class
        {
            var item = new DataTransferItem();
            item.Set(format, value);
            return item;
        }

        public static DataTransferItem Create<T>(DataFormat<T> format, Func<T> getValue) where T : class
        {
            var item = new DataTransferItem();
            item.Set(format, getValue);
            return item;
        }

        public static DataTransferItem CreateFile(IStorageItem value) => Create(DataFormat.File, value);
        public static DataTransferItem CreateText(string value) => Create(DataFormat.Text, value);

        public void Set<T>(DataFormat<T> format, T value) where T : class
        {
            if (format is null) throw new ArgumentNullException(nameof(format));
            SetInternal(format, () => value);
        }

        public void Set<T>(DataFormat<T> format, Func<T> getValue) where T : class
        {
            if (format is null) throw new ArgumentNullException(nameof(format));
            if (getValue is null) throw new ArgumentNullException(nameof(getValue));
            SetInternal(format, () => getValue());
        }

        private void SetInternal(DataFormat format, Func<object?> getter)
        {
            for (int i = 0; i < _entries.Count; i++)
            {
                if (_entries[i].Format.Equals(format))
                {
                    _entries[i] = (format, getter);
                    return;
                }
            }
            _entries.Add((format, getter));
        }

        public void SetBitmap(Bitmap value) => Set(DataFormat.Bitmap, value);
        public void SetFile(IStorageItem value) => Set(DataFormat.File, value);
        public void SetText(string value) => Set(DataFormat.Text, value);

        public object? TryGetRaw(DataFormat format)
        {
            if (format is null) throw new ArgumentNullException(nameof(format));
            for (int i = 0; i < _entries.Count; i++)
            {
                if (_entries[i].Format.Equals(format))
                    return _entries[i].Getter();
            }
            return null;
        }

        Task<object?> IAsyncDataTransferItem.TryGetRawAsync(DataFormat format) => Task.FromResult(TryGetRaw(format));
    }

    public static partial class DataTransferExtensions
    {
        public static bool Contains(this IDataTransfer dataTransfer, DataFormat format)
            => dataTransfer.Formats.Contains(format);

        public static IEnumerable<IDataTransferItem> GetItems(this IDataTransfer dataTransfer, DataFormat format)
            => dataTransfer.Items.Where(i => i.Formats.Contains(format));

        public static Bitmap? TryGetBitmap(this IDataTransfer dataTransfer) => dataTransfer.TryGetValue(DataFormat.Bitmap);
        public static IStorageItem? TryGetFile(this IDataTransfer dataTransfer) => dataTransfer.TryGetValue(DataFormat.File);
        public static IStorageItem[]? TryGetFiles(this IDataTransfer dataTransfer) => dataTransfer.TryGetValues(DataFormat.File);
        public static string? TryGetText(this IDataTransfer dataTransfer) => dataTransfer.TryGetValue(DataFormat.Text);

        public static T? TryGetValue<T>(this IDataTransfer dataTransfer, DataFormat<T> format) where T : class
        {
            foreach (var item in dataTransfer.Items)
            {
                if (item.TryGetRaw(format) is T v) return v;
            }
            return null;
        }

        public static T[]? TryGetValues<T>(this IDataTransfer dataTransfer, DataFormat<T> format) where T : class
        {
            var list = new List<T>();
            foreach (var item in dataTransfer.Items)
            {
                if (item.TryGetRaw(format) is T v) list.Add(v);
            }
            return list.Count > 0 ? list.ToArray() : null;
        }
    }

    public static partial class DataTransferItemExtensions
    {
        public static bool Contains(this IDataTransferItem dataTransferItem, DataFormat format)
            => dataTransferItem.Formats.Contains(format);
        public static Bitmap? TryGetBitmap(this IDataTransferItem dataTransferItem) => dataTransferItem.TryGetValue(DataFormat.Bitmap);
        public static IStorageItem? TryGetFile(this IDataTransferItem dataTransferItem) => dataTransferItem.TryGetValue(DataFormat.File);
        public static string? TryGetText(this IDataTransferItem dataTransferItem) => dataTransferItem.TryGetValue(DataFormat.Text);
        public static T? TryGetValue<T>(this IDataTransferItem dataTransferItem, DataFormat<T> format) where T : class
            => dataTransferItem.TryGetRaw(format) as T;
    }
}

namespace Avalonia.Animation
{
    public partial struct IterationCount
    {
        public static IterationCount Infinite => new(0, IterationType.Infinite);

        public IterationCount(ulong value) : this(value, IterationType.Many) { }

        public IterationCount(ulong value, IterationType type)
        {
            Value = type == IterationType.Infinite ? 0 : value;
            RepeatType = type;
        }

        public ulong Value { get; }
        public IterationType RepeatType { get; }
        public bool IsInfinite => RepeatType == IterationType.Infinite;

        public static IterationCount Parse(string s)
        {
            if (s is null) throw new ArgumentNullException(nameof(s));
            var trimmed = s.Trim();
            if (trimmed.Equals("INFINITE", StringComparison.OrdinalIgnoreCase))
                return Infinite;
            if (ulong.TryParse(trimmed, NumberStyles.Integer, CultureInfo.InvariantCulture, out var val))
                return new IterationCount(val);
            throw new FormatException($"Invalid IterationCount: '{s}'");
        }

        public bool Equals(IterationCount other) => RepeatType == other.RepeatType && (IsInfinite || Value == other.Value);
        public override bool Equals(object? o) => o is IterationCount ic && Equals(ic);
        public override int GetHashCode() => IsInfinite ? (int)IterationType.Infinite : HashCode.Combine(Value, RepeatType);
        public override string ToString() => IsInfinite ? "Infinite" : Value.ToString(CultureInfo.InvariantCulture);
        public static bool operator ==(IterationCount a, IterationCount b) => a.Equals(b);
        public static bool operator !=(IterationCount rc1, IterationCount rc2) => !rc1.Equals(rc2);
    }
}

namespace Avalonia.Data.Core
{
    public partial class ClrPropertyInfo
    {
        private readonly Func<object, object?>? _getter;
        private readonly Action<object, object?>? _setter;

        public ClrPropertyInfo(string name, Func<object, object?>? getter, Action<object, object?>? setter, Type propertyType)
        {
            Name = name;
            _getter = getter;
            _setter = setter;
            PropertyType = propertyType;
        }

        protected internal ClrPropertyInfo()
        {
            Name = string.Empty;
            PropertyType = typeof(object);
        }

        public string Name { get; }
        public Type PropertyType { get; }
        public bool CanGet => _getter != null;
        public bool CanSet => _setter != null;

        public object? Get(object target)
        {
            if (_getter is null) throw new NotSupportedException($"Property {Name} doesn't have a getter.");
            return _getter(target);
        }

        public void Set(object target, object? value)
        {
            if (_setter is null) throw new NotSupportedException($"Property {Name} doesn't have a setter.");
            _setter(target, value);
        }
    }

    public partial class ClrPropertyInfo<TSource, TValue> where TSource : class
    {
        private readonly Func<TSource, TValue>? _getter;
        private readonly Action<TSource, TValue>? _setter;

        public ClrPropertyInfo(string name, Func<TSource, TValue>? getter, Action<TSource, TValue>? setter)
        {
            Name = name;
            _getter = getter;
            _setter = setter;
        }

        protected internal ClrPropertyInfo() { Name = string.Empty; }

        public string Name { get; }
        public Type PropertyType => typeof(TValue);
        public bool CanGet => _getter != null;
        public bool CanSet => _setter != null;

        public TValue Get(TSource target) => _getter is null ? throw new NotSupportedException() : _getter(target);
        public void Set(TSource target, TValue value) { if (_setter is null) throw new NotSupportedException(); _setter(target, value); }
        object? IPropertyInfo.Get(object target) => Get((TSource)target);
        void IPropertyInfo.Set(object target, object? value) => Set((TSource)target, (TValue)value!);
    }

    public partial class ReflectionClrPropertyInfo
    {
        public ReflectionClrPropertyInfo(PropertyInfo info)
            : base(
                info.Name,
                info.GetMethod != null ? target => info.GetValue(target) : null,
                info.SetMethod != null ? (target, value) => info.SetValue(target, value) : null,
                info.PropertyType)
        { }

        protected internal ReflectionClrPropertyInfo() : base() { }
    }
}

namespace Avalonia.Utilities
{

}

namespace Avalonia.Logging
{

}

namespace Avalonia.VisualTree
{
}

namespace Avalonia.Utilities
{
}

namespace Avalonia.Metadata
{
    public sealed partial class MarkupExtensionOptionAttribute
    {
        public MarkupExtensionOptionAttribute(object value)
        {
            Value = value;
        }

        internal MarkupExtensionOptionAttribute() { }

        public int Priority { get; set; }
        public object Value { get; } = null!;
    }
}
