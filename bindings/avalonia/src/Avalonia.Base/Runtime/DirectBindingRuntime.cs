using System;
using System.Runtime.InteropServices;
using Avalonia.Data.Core;
using Avalonia.Threading;
using Avalonia.Utilities;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Data
{
    /// <summary>A binding to a property whose values .NET has, from one property of an object that is given, as templates have them
    /// (<c>x[!P]</c>). The value goes from one to the other as it is: no converter, no format, no validation, nothing to look for. It does what
    /// <see cref="FerroBindingExpression"/> does under these conditions (<c>DirectBindings.lean</c>), without an expression of FerroUI.</summary>
    internal sealed class DirectBindingExpression : UntypedBindingExpressionBase
    {
        private readonly AvaloniaObject _target, _source;
        private readonly AvaloniaProperty _property;
        private readonly Listener _listener;
        private readonly bool _isTwoWay;
        private bool _isPublishing, _isWriting, _isEnded;

        /// <summary>The binding for these conditions, or none where one does not hold.</summary>
        internal static DirectBindingExpression? Of(AvaloniaObject target, AvaloniaProperty property, CompiledBinding binding, BindingPriority? priority)
        {
            if (!property.IsDirect || binding.Source is not AvaloniaObject source || binding.Path?.Only is not { } from) return null;
            if (binding.Converter != null || !string.IsNullOrEmpty(binding.StringFormat) || binding.Delay != 0 || !ReferenceEquals(binding.FallbackValue, AvaloniaProperty.UnsetValue)
                || !ReferenceEquals(binding.TargetNullValue, AvaloniaProperty.UnsetValue)) return null;
            var defaults = property.GetMetadata(target.GetType());
            var mode = binding.Mode != BindingMode.Default ? binding.Mode : defaults.DefaultBindingMode;
            if (mode == BindingMode.Default) mode = BindingMode.OneWay;
            if (defaults.EnableDataValidation == true || mode is not (BindingMode.OneWay or BindingMode.TwoWay)) return null;
            if (mode == BindingMode.TwoWay && binding.UpdateSourceTrigger is not (UpdateSourceTrigger.Default or UpdateSourceTrigger.PropertyChanged)) return null;
            // A value of any type may be a notification, or say that there is none.
            var (given, taken) = (from.PropertyType, property.PropertyType);
            if (given == typeof(object) || given != taken && (mode == BindingMode.TwoWay || given.IsValueType || !taken.IsAssignableFrom(given))) return null;
            return new DirectBindingExpression(target, property, source, from, priority ?? binding.Priority, mode == BindingMode.TwoWay);
        }

        private DirectBindingExpression(AvaloniaObject target, AvaloniaProperty property, AvaloniaObject source, AvaloniaProperty from, BindingPriority priority, bool isTwoWay)
        {
            (_target, _targetProperty, _source, _property, _priority, _isTwoWay) = (target, property, source, from, priority, isTwoWay);
            if (isTwoWay) target.AddPropertyListener(OnTargetChanged, property);
            _listener = new Listener(target.WeakHandle, property, from) { Unattached = this };
            source.AddPropertyListener(_listener.OnChanged, from, Listener.IsLeft);
            try { Publish(isForced: true); }
            catch (Exception e) { Thrown = System.Runtime.ExceptionServices.ExceptionDispatchInfo.Capture(e); }
        }

        /// <summary>The target has the binding: the listener finds it there.</summary>
        internal void OnAttached() => _listener.Unattached = null;

        public override string Description => _property.Name;
        public override void UpdateTarget() => Publish(isForced: true);

        /// <summary>Gives the target what the source has now, where that is another value than the last one it was given.</summary>
        private void Publish(bool isForced)
        {
            if (_isEnded) return;
            var value = _property.RouteGetValue(_source);
            if (!isForced && TypeUtilities.IdentityEquals(value, _value, _targetProperty!.PropertyType)) return;
            _value = value;
            bool outer = _isPublishing;
            _isPublishing = true;
            try { _targetProperty!.RouteSetValue(_target, value, _priority); }
            finally { _isPublishing = outer; }
        }

        private void OnSourceChanged()
        {
            // Data may change on any thread; what is bound to it is of the UI thread.
            if (Dispatcher.UIThread.CheckAccess()) Publish(isForced: false);
            else Dispatcher.UIThread.Post(OnSourceChanged);
        }

        private void OnTargetChanged(object? sender, AvaloniaPropertyChangedEventArgs e) { if (e.Property == _targetProperty && !_isPublishing && !_isWriting) UpdateSource(); }

        public override void UpdateSource()
        {
            if (!_isTwoWay || _isEnded || _property.IsReadOnly) return;
            bool outer = _isWriting;
            _isWriting = true;
            try
            {
                var value = _targetProperty!.RouteGetValue(_target);
                // A value that is there already is not written: what it changes may come back here.
                if (!TypeUtilities.IdentityEquals(_property.RouteGetValue(_source), value, _property.PropertyType)) _source.SetCurrentValue(_property, value);
            }
            catch (Exception) { }
            finally { _isWriting = outer; }
        }

        protected override void StartCore() { }
        protected override void StopCore() => Dispose();

        public override void Dispose()
        {
            if (_isEnded) return;
            _isEnded = true;
            if (_isTwoWay) _target.RemovePropertyListener(OnTargetChanged);
            _source.RemovePropertyListener(_listener.OnChanged);
        }

        /// <summary>What the source tells its changes. It knows the target by its weak handle, for a source that lives on does not keep the target,
        /// and finds the binding in the bindings of the target: when it is not there any more, the binding is gone. The handle of a target that is
        /// gone may be that of another object, which has no binding with this listener.</summary>
        private sealed class Listener(nint target, AvaloniaProperty property, AvaloniaProperty from)
        {
            /// <summary>The binding until the target has it: till then it is known here.</summary>
            public DirectBindingExpression? Unattached;

            private DirectBindingExpression? Binding
                => Unattached ?? (GCHandle.FromIntPtr(target).Target is AvaloniaObject known && known.GetBindingExpressionBaseInternal(property) is DirectBindingExpression binding
                    && ReferenceEquals(binding._listener, this) ? binding : null);

            public void OnChanged(object? sender, AvaloniaPropertyChangedEventArgs e)
            {
                if (e.Property != from) return;
                if (Binding is { } binding) binding.OnSourceChanged();
                else (sender as AvaloniaObject)?.RemovePropertyListener(OnChanged);
            }

            /// <summary>Whether a listener is one of a binding that is gone.</summary>
            public static bool IsLeft(Delegate listener) => listener.Target is Listener known && known.Binding is null;
        }
    }
}
