#nullable enable
using System;
using System.ComponentModel;
using System.Globalization;
using System.Reflection;
using System.Windows.Input;

namespace Avalonia.Data.Converters
{
    public partial class DefaultValueConverter
    {
        public static readonly DefaultValueConverter Instance = new();

        public DefaultValueConverter() { }

        public object? Convert(object? value, Type targetType, object? parameter, CultureInfo culture)
        {
            if (value == null)
                return null;

            if (typeof(ICommand).IsAssignableFrom(targetType) && value is Delegate d && d.Method.GetParameters().Length <= 1)
            {
                if (!d.Method.IsPrivate)
                    return new MethodToCommandAdapter(d);
                return new BindingNotification(new InvalidCastException("You can't bind to private methods!"), BindingErrorType.Error);
            }

            if (TryConvert(targetType, value, culture, out var result))
                return result;

            var msg = IsNumeric(targetType)
                ? $"'{value}' is not a valid number."
                : $"Could not convert '{value}' to '{targetType.Name}'.";
            return new BindingNotification(new InvalidCastException(msg), BindingErrorType.Error);
        }

        public object? ConvertBack(object? value, Type targetType, object? parameter, CultureInfo culture)
            => Convert(value, targetType, parameter, culture);

        internal static bool IsNumeric(Type type)
        {
            var t = Nullable.GetUnderlyingType(type) ?? type;
            return t == typeof(byte) || t == typeof(sbyte) || t == typeof(short) || t == typeof(ushort)
                || t == typeof(int) || t == typeof(uint) || t == typeof(long) || t == typeof(ulong)
                || t == typeof(float) || t == typeof(double) || t == typeof(decimal);
        }

        internal static bool TryConvert(Type to, object? value, CultureInfo? culture, out object? result)
        {
            culture ??= CultureInfo.InvariantCulture;
            if (value is null)
            {
                result = null;
                return !to.IsValueType || Nullable.GetUnderlyingType(to) != null;
            }

            if (to.IsInstanceOfType(value))
            {
                result = value;
                return true;
            }

            var underlying = Nullable.GetUnderlyingType(to);
            if (underlying != null)
            {
                if (value is string s && string.IsNullOrWhiteSpace(s))
                {
                    result = null;
                    return true;
                }
                if (TryConvert(underlying, value, culture, out var inner))
                {
                    result = inner;
                    return true;
                }
                result = null;
                return false;
            }

            if (to == typeof(string))
            {
                result = value is IFormattable f ? f.ToString(null, culture) : value.ToString();
                return true;
            }

            if (to.IsEnum)
            {
                if (value is string es)
                {
                    if (Enum.TryParse(to, es, ignoreCase: true, out var parsed))
                    {
                        result = parsed;
                        return true;
                    }
                    result = null;
                    return false;
                }
                if (IsNumeric(value.GetType()))
                {
                    try
                    {
                        result = Enum.ToObject(to, value);
                        return true;
                    }
                    catch { }
                }
            }

            // TypeConverter on target type or source type
            var toConv = TypeDescriptor.GetConverter(to);
            if (toConv != null && toConv.CanConvertFrom(value.GetType()))
            {
                try
                {
                    result = toConv.ConvertFrom(null, culture, value);
                    return true;
                }
                catch { }
            }

            var fromConv = TypeDescriptor.GetConverter(value.GetType());
            if (fromConv != null && fromConv.CanConvertTo(to))
            {
                try
                {
                    result = fromConv.ConvertTo(null, culture, value, to);
                    return true;
                }
                catch { }
            }

            // Explicit or implicit conversion operators (op_Implicit / op_Explicit)
            if (TryConvertOperator(value, to, out result))
                return true;

            // Static Parse(string, IFormatProvider) or Parse(string)
            if (value is string strVal)
            {
                var parseCulture = to.GetMethod("Parse", BindingFlags.Public | BindingFlags.Static, null, new[] { typeof(string), typeof(IFormatProvider) }, null);
                if (parseCulture != null)
                {
                    try
                    {
                        result = parseCulture.Invoke(null, new object[] { strVal, culture });
                        return true;
                    }
                    catch { }
                }
                var parseSingle = to.GetMethod("Parse", BindingFlags.Public | BindingFlags.Static, null, new[] { typeof(string) }, null);
                if (parseSingle != null)
                {
                    try
                    {
                        result = parseSingle.Invoke(null, new object[] { strVal });
                        return true;
                    }
                    catch { }
                }
            }

            // IConvertible (e.g. decimal -> double, int -> double, string -> int)
            if (value is IConvertible && (IsNumeric(to) || to == typeof(bool) || to == typeof(char) || to == typeof(DateTime)))
            {
                try
                {
                    result = System.Convert.ChangeType(value, to, culture);
                    return true;
                }
                catch { }
            }

            result = null;
            return false;
        }

        private static bool TryConvertOperator(object value, Type to, out object? result)
        {
            var from = value.GetType();
            foreach (var opName in new[] { "op_Implicit", "op_Explicit" })
            {
                foreach (var host in new[] { from, to })
                {
                    foreach (var m in host.GetMethods(BindingFlags.Public | BindingFlags.Static))
                    {
                        if (m.Name != opName) continue;
                        if (!to.IsAssignableFrom(m.ReturnType)) continue;
                        var ps = m.GetParameters();
                        if (ps.Length == 1 && ps[0].ParameterType.IsAssignableFrom(from))
                        {
                            try
                            {
                                result = m.Invoke(null, new[] { value });
                                return true;
                            }
                            catch
                            {
                                result = null;
                                return false;
                            }
                        }
                    }
                }
            }
            result = null;
            return false;
        }

        private sealed class MethodToCommandAdapter(Delegate del) : ICommand
        {
            public event EventHandler? CanExecuteChanged { add { } remove { } }
            public bool CanExecute(object? parameter) => true;
            public void Execute(object? parameter)
            {
                var ps = del.Method.GetParameters();
                if (ps.Length == 0)
                {
                    del.DynamicInvoke();
                }
                else
                {
                    var arg = parameter;
                    if (arg != null && !ps[0].ParameterType.IsInstanceOfType(arg) && TryConvert(ps[0].ParameterType, arg, CultureInfo.InvariantCulture, out var converted))
                        arg = converted;
                    del.DynamicInvoke(arg);
                }
            }
        }
    }
}
