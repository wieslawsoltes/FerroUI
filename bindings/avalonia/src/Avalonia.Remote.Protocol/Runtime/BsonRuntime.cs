#nullable enable
using System;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.Json.Serialization.Metadata;
using System.Text.RegularExpressions;
using FerroUI.Avalonia.Interop;

[assembly: System.Runtime.CompilerServices.InternalsVisibleTo("Avalonia.DesignerSupport, PublicKey=" + FerroPublicKeys.Avalonia)]

namespace Metsys.Bson
{
    // A message is an object of any type of the application: .NET reads and makes it, as JSON, and BSON is that of FerroUI (`managed_remote.rs`).
    [RequiresUnreferencedCode("Bson uses reflection"), RequiresDynamicCode("Bson uses reflection")]
    internal static class Serializer
    {
        [ThreadStatic] internal static MemoryStream? Bytes;
        internal static readonly JsonSerializerOptions Options = new()
        {
            PropertyNameCaseInsensitive = true,
            PreferredObjectCreationHandling = JsonObjectCreationHandling.Populate,
            TypeInfoResolver = new DefaultJsonTypeInfoResolver { Modifiers = { Shape } },
            Converters = { new Value<object>(), new Value<int>(), new Value<long>(), new Value<double>(), new Value<float>(), new Value<DateTime>(), new Value<Guid>(), new Value<byte[]>(), new Value<Regex>() },
        };

        public static byte[] Serialize(object document)
        {
            using var bytes = Bytes = new();
            return FerroImports.BsonWrite<byte>(JsonSerializer.SerializeToUtf8Bytes(document, document.GetType(), Options), bytes.GetBuffer().AsSpan(0, (int)bytes.Length));
        }

        // A property without a setter is filled, one with any setter is set, and nothing is no value for one.
        private static void Shape(JsonTypeInfo type)
        {
            foreach (var property in type.Properties)
            {
                property.IsRequired = false;
                property.IsExtensionData = property.Name == nameof(IExpando.Expando) && typeof(IExpando).IsAssignableFrom(type.Type);
                if (property.AttributeProvider is not PropertyInfo { SetMethod: not null } declared) continue;
                property.ObjectCreationHandling = JsonObjectCreationHandling.Replace;
                property.Set = (target, value) => { if (value is not null) declared.SetValue(target, value); };
            }
        }
    }

    [RequiresUnreferencedCode("Bson uses reflection"), RequiresDynamicCode("Bson uses reflection")]
    internal static class Deserializer
    {
        public static object? Deserialize(byte[] document, Type type)
        {
            var answer = FerroImports.BsonRead<byte>(document);
            using var bytes = Serializer.Bytes = new(answer, 0, answer.Length, false, true);
            return JsonSerializer.Deserialize(answer.AsSpan(4, BitConverter.ToInt32(answer)), type, Serializer.Options);
        }
    }

    /// <summary>A value that JSON has no form for, or that an application has as an object.</summary>
    internal sealed class Value<T> : JsonConverter<T>
    {
        public override void Write(Utf8JsonWriter writer, T value, JsonSerializerOptions options)
        {
            var (kind, number) = value switch
            {
                long n => (FerroBson.Int64, n),
                double or float => (FerroBson.Double, BitConverter.DoubleToInt64Bits(Convert.ToDouble(value))),
                DateTime time => (FerroBson.Time, (long)(time.ToUniversalTime() - DateTime.UnixEpoch).TotalMilliseconds),
                Guid guid => (FerroBson.Guid, Place(guid.ToByteArray())),
                byte[] bytes => (FerroBson.Bytes, Place(bytes)),
                Regex regex => (FerroBson.Regex, Place(Encoding.UTF8.GetBytes($"{(int)regex.Options}\0{regex}"))),
                _ => default,
            };
            if (value is int plain) writer.WriteNumberValue(plain);
            else if (kind == 0) JsonSerializer.Serialize(writer, value, value!.GetType(), options);
            else
            {
                writer.WriteStartObject();
                writer.WriteNumber($"\0{(int)kind}", number);
                writer.WriteEndObject();
            }
        }

        public override T? Read(ref Utf8JsonReader reader, Type type, JsonSerializerOptions options)
        {
            object? value = reader.TokenType switch
            {
                JsonTokenType.Number => reader.GetInt32(),
                JsonTokenType.String => reader.GetString(),
                JsonTokenType.True or JsonTokenType.False => reader.GetBoolean(),
                JsonTokenType.StartArray => JsonSerializer.Deserialize<List<object>>(ref reader, options),
                _ => Marked(ref reader) ?? JsonSerializer.Deserialize<Dictionary<string, object>>(ref reader, options),
            };
            return typeof(T) == typeof(object) ? (T?)value : (T?)Convert.ChangeType(value, typeof(T), CultureInfo.InvariantCulture);
        }

        private static object? Marked(ref Utf8JsonReader reader)
        {
            var inside = reader;
            if (!inside.Read() || inside.TokenType != JsonTokenType.PropertyName || inside.GetString() is not ['\0', .. var kind] || !inside.Read()) return null;
            long number = inside.GetInt64();
            inside.Read();
            reader = inside;
            return (FerroBson)int.Parse(kind) switch
            {
                FerroBson.Double => BitConverter.Int64BitsToDouble(number),
                FerroBson.Time => DateTime.UnixEpoch.AddMilliseconds(number),
                FerroBson.Guid => new Guid(At(number)),
                FerroBson.Bytes => At(number).ToArray(),
                FerroBson.Regex when Encoding.UTF8.GetString(At(number)).Split('\0', 2) is [var options, var pattern] => new Regex(pattern, (RegexOptions)int.Parse(options)),
                _ => number,
            };
        }

        private static ReadOnlySpan<byte> At(long place) => Serializer.Bytes!.GetBuffer().AsSpan((int)(place >> 32), (int)place);

        private static long Place(byte[] bytes)
        {
            long at = Serializer.Bytes!.Length;
            Serializer.Bytes.Write(bytes);
            return at << 32 | (uint)bytes.Length;
        }
    }
}
