#nullable enable
using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;
using System.Text;
using Avalonia.Data;
using Avalonia.Data.Core;
using Avalonia.Data.Core.Plugins;
using Avalonia.Input;
using Avalonia.Media;

// What no application sees but the libraries that the official assemblies name as friends do: the data grid above all.
// The check `--check-references` of the generator lists what such a library asks for.

namespace Avalonia
{

    public abstract partial class AvaloniaProperty
    {
        /// <summary>What a property of its own tells before and after a change; none has it here.</summary>
        internal Action<AvaloniaObject, bool>? Notifying => null;
    }

    public partial class Visual
    {
        internal bool IsAttachedToVisualTree => VisualRoot != null;
    }
}

namespace Avalonia.Utilities
{

}

namespace Avalonia.Reactive
{

}

namespace Avalonia.Media
{
    internal interface IMutableBrush : IBrush
    {
        internal IImmutableBrush ToImmutable();
    }

    public abstract partial class Brush : IMutableBrush
    {
        IImmutableBrush IMutableBrush.ToImmutable() => this switch
        {
            GradientBrush gradient => gradient.ToImmutable(),
            ISolidColorBrush solid => new Immutable.ImmutableSolidColorBrush(solid),
            _ => throw new NotSupportedException($"A {GetType().Name} has no form that does not change."),
        };
    }
}

namespace Avalonia.PropertyStore
{
    internal interface IValueEntry
    {
        AvaloniaProperty Property { get; }
        bool HasValue();
        object? GetValue();
        bool GetDataValidationState(out BindingValueType state, out Exception? error);
        void Unsubscribe();
    }
}

namespace Avalonia.Input
{
    public partial interface IInputRoot
    {
        internal IInputElement? PointerOverElement { get => Hovered(FocusRoot); set { } }

        private static IInputElement? Hovered(InputElement? at)
        {
            if (at is not { IsPointerOver: true }) return null;
            foreach (var child in at.VisualChildren)
                if (child is InputElement { IsPointerOver: true } inner) return Hovered(inner);
            return at;
        }
    }

    public partial class FocusManager
    {
        internal static FocusManager? GetFocusManager(IInputElement? element)
            => (element as Visual)?.VisualRoot is InputElement root ? new FocusManager(root) : null;
    }
}

namespace Avalonia.Data
{
    internal interface ICompiledBindingPathElement { }

    internal class PropertyElement(IPropertyInfo property) : ICompiledBindingPathElement
    {
        public IPropertyInfo Property => property;
    }

    internal sealed class OtherElement : ICompiledBindingPathElement { }

    public partial class CompiledBindingPath
    {
        internal IReadOnlyList<ICompiledBindingPathElement> Elements
            => Steps?.ConvertAll(step => step.Info is { } info ? new PropertyElement(info) : (ICompiledBindingPathElement)new OtherElement()) ?? new();
    }
}

namespace Avalonia.Data.Core
{
    public abstract partial class UntypedBindingExpressionBase : PropertyStore.IValueEntry
    {
        private protected object? _value = AvaloniaProperty.UnsetValue;
        private protected Exception? _error;
        private protected BindingErrorType _errorType;

        protected internal UntypedBindingExpressionBase() { }

        public BindingErrorType ErrorType => _errorType;
        public bool IsRunning { get; private protected set; }
        public Type TargetType => TargetProperty?.PropertyType ?? typeof(object);
        public object? GetValue() => _value;
        public object? GetValueOrDefault() => ReferenceEquals(_value, AvaloniaProperty.UnsetValue) ? null : _value;

        /// <summary>Writes a value to the source without the target.</summary>
        internal virtual bool WriteValueToSource(object? value) => false;

        AvaloniaProperty PropertyStore.IValueEntry.Property => TargetProperty;
        bool PropertyStore.IValueEntry.HasValue() => !ReferenceEquals(_value, AvaloniaProperty.UnsetValue);
        object? PropertyStore.IValueEntry.GetValue() => _value;
        void PropertyStore.IValueEntry.Unsubscribe() => Dispose();
        bool PropertyStore.IValueEntry.GetDataValidationState(out BindingValueType state, out Exception? error)
        {
            error = _error;
            state = _errorType switch { BindingErrorType.DataValidationError => BindingValueType.DataValidationError, BindingErrorType.Error => BindingValueType.BindingError, _ => BindingValueType.Value };
            return _errorType != BindingErrorType.None;
        }
    }
}

namespace Avalonia.Data.Core.Plugins
{
    internal interface IPropertyAccessorPlugin
    {
        bool Match(object obj, string propertyName);
        IPropertyAccessor? Start(WeakReference<object?> reference, string propertyName);
    }

    internal sealed class PropertyError(BindingNotification error) : IPropertyAccessor
    {
        public Type? PropertyType => null;
        public object? Value => error;
        public void Dispose() { }
        public bool SetValue(object? value, BindingPriority priority) => false;
        public void Subscribe(Action<object?> listener) => listener(error);
        public void Unsubscribe() { }
    }

    /// <summary>Other ways to read the members of data, which a library adds.</summary>
    internal static class BindingPlugins
    {
        private static readonly List<IPropertyAccessorPlugin> s_accessors = new();
        public static IList<IPropertyAccessorPlugin> PropertyAccessors => s_accessors;

        /// <summary>The accessor of a member that a library knows to read.</summary>
        public static IPropertyAccessor? AccessorOf(object source, string member)
        {
            foreach (var plugin in s_accessors)
                if (plugin.Match(source, member)) return plugin.Start(new WeakReference<object?>(source), member);
            return null;
        }
    }
}
