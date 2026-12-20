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

