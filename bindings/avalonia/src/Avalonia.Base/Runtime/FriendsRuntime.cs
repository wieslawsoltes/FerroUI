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
            ImageBrush image => image.ToImmutable(),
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
            foreach (var child in at.KnownVisuals)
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
            => Array.ConvertAll(Built.Steps, step => step.Info is { } info ? new PropertyElement(info) : (ICompiledBindingPathElement)new OtherElement());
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

        /// <summary>What the target threw at its first value. The binding is there all the same, and who made it gets this then.</summary>
        internal System.Runtime.ExceptionServices.ExceptionDispatchInfo? Thrown { get; private protected set; }

        public BindingErrorType ErrorType => _errorType;
        public bool IsRunning { get; private protected set; }
        public Type TargetType => TargetProperty?.PropertyType ?? typeof(object);
        private protected virtual object? Current => _value;
        public object? GetValue() => Current;
        public object? GetValueOrDefault() => ReferenceEquals(Current, AvaloniaProperty.UnsetValue) ? null : Current;

        AvaloniaProperty PropertyStore.IValueEntry.Property => TargetProperty;
        bool PropertyStore.IValueEntry.HasValue() => !ReferenceEquals(Current, AvaloniaProperty.UnsetValue);
        object? PropertyStore.IValueEntry.GetValue() => Current;
        void PropertyStore.IValueEntry.Unsubscribe() => Dispose();
        bool PropertyStore.IValueEntry.GetDataValidationState(out BindingValueType state, out Exception? error)
        {
            error = _error;
            state = _errorType switch { BindingErrorType.DataValidationError => BindingValueType.DataValidationError, BindingErrorType.Error => BindingValueType.BindingError, _ => BindingValueType.Value };
            return _errorType != BindingErrorType.None;
        }
    }
}

