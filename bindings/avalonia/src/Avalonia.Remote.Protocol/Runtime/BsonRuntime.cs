#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Text;
using System.Text.RegularExpressions;
using FerroUI.Avalonia.Interop;

[assembly: System.Runtime.CompilerServices.InternalsVisibleTo("Avalonia.DesignerSupport, PublicKey=" + FerroPublicKeys.Avalonia)]

namespace Metsys.Bson
{
    // A message is an object of any class of the application, whose members only .NET can read and set: they cross as records, and BSON is that of FerroUI (`managed_remote.rs`).
    [RequiresUnreferencedCode("Bson uses reflection"), RequiresDynamicCode("Bson uses reflection")]
    internal static class Serializer
    {
        public static byte[] Serialize(object document)
        {
            using var records = new MemoryStream();
            using var to = new BinaryWriter(records, Encoding.UTF8);
            Write(to, null, document);
            return FerroImports.BsonWrite<byte>(records.GetBuffer().AsSpan(0, (int)records.Length));
        }

        internal static PropertyInfo[] Members(Type type)
            => Array.FindAll(type.GetProperties(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic), static member => member.GetIndexParameters().Length == 0);

        private static void Write(BinaryWriter to, string? name, object? value)
        {
            var code = Convert.GetTypeCode(value);
            to.Write((byte)(code != TypeCode.Object ? (FerroBson)code
                : value switch { byte[] => FerroBson.Bytes, Guid => FerroBson.Guid, Regex => FerroBson.Regex, IEnumerable and not IDictionary => FerroBson.Array, _ => FerroBson.Object }));
            if (name is not null) to.Write(name);
            switch (value)
            {
                case null: return;
                case string text: to.Write(text); return;
                case float or double: to.Write(Convert.ToDouble(value)); return;
                case DateTime time: to.Write((long)(time.ToUniversalTime() - DateTime.UnixEpoch).TotalMilliseconds); return;
                case IConvertible when code != TypeCode.Object: to.Write(Convert.ToInt64(value)); return;
                case Guid guid: to.Write(guid.ToByteArray()); return;
                case byte[] bytes: to.Write(bytes.Length); to.Write(bytes); return;
                case Regex regex: to.Write(regex.ToString()); to.Write((int)regex.Options); return;
                case IDictionary members: foreach (DictionaryEntry member in members) Write(to, (string)member.Key, member.Value); break;
                case IEnumerable items: foreach (var item in items) Write(to, null, item); break;
                default: foreach (var member in Members(value.GetType())) Write(to, member.Name, member.GetValue(value)); break;
            }
            to.Write((byte)FerroBson.End);
        }
    }

    [RequiresUnreferencedCode("Bson uses reflection"), RequiresDynamicCode("Bson uses reflection")]
    internal static class Deserializer
    {
        public static object? Deserialize(byte[] document, Type type)
        {
            using var from = new BinaryReader(new MemoryStream(FerroImports.BsonRead<byte>(document)));
            return Read(from, (FerroBson)from.ReadByte(), type, null);
        }

        private static object? Read(BinaryReader from, FerroBson kind, Type type, object? into)
        {
            type = Nullable.GetUnderlyingType(type) ?? type;
            object? value = kind switch
            {
                FerroBson.Null => null,
                FerroBson.Text => from.ReadString(),
                FerroBson.Double => from.ReadDouble(),
                FerroBson.Time => DateTime.UnixEpoch.AddMilliseconds(from.ReadInt64()),
                < FerroBson.Double => Convert.ChangeType(from.ReadInt64(), (TypeCode)kind),
                FerroBson.Guid => new Guid(from.ReadBytes(16)),
                FerroBson.Bytes => from.ReadBytes(from.ReadInt32()),
                FerroBson.Regex => new Regex(from.ReadString(), (RegexOptions)from.ReadInt32()),
                _ => ReadMany(from, kind == FerroBson.Object, type, into),
            };
            if (value is double number && Type.GetTypeCode(type) is TypeCode.Int32 or TypeCode.Int64) value = Math.Truncate(number);
            return value is not IConvertible || type.IsInstanceOfType(value) ? value
                : type.IsEnum ? Enum.ToObject(type, Convert.ToInt64(value)) : Convert.ChangeType(value, type, CultureInfo.InvariantCulture);
        }

        /// <summary>The members of an object or the items of a list. What a property without a setter has is filled.</summary>
        private static object ReadMany(BinaryReader from, bool named, Type type, object? into)
        {
            if (type == typeof(object) || type.IsInterface && !type.IsGenericType) type = named ? typeof(Dictionary<string, object>) : typeof(List<object>);
            var of = type.IsArray ? [type.GetElementType()!] : type.GetGenericArguments();
            var made = type.IsInterface || type.IsArray ? (of.Length == 2 ? typeof(Dictionary<,>) : typeof(List<>)).MakeGenericType(of) : type;
            var target = into ?? Activator.CreateInstance(made, true)!;
            var members = named && target is not IDictionary ? Serializer.Members(made) : [];
            while ((FerroBson)from.ReadByte() is not FerroBson.End and var kind)
            {
                string name = named ? from.ReadString() : "";
                var member = Array.Find(members, member => string.Equals(member.Name, name, StringComparison.CurrentCultureIgnoreCase));
                var value = Read(from, kind, member?.PropertyType ?? (members.Length == 0 && of.Length != 0 ? of[^1] : typeof(object)), member is { SetMethod: null } ? member.GetValue(target) : null);
                if (target is IDictionary dictionary) dictionary.Add(name, value);
                else if (target is IList list) list.Add(value);
                else if (!named) made.GetMethod("Add", of)!.Invoke(target, [value]);
                else if (member is null) (target as IExpando)?.Expando.Add(name, value!);
                else if (value is not null) member.SetMethod?.Invoke(target, [value]);
            }
            return type.IsArray ? made.GetMethod("ToArray")!.Invoke(target, null)! : target;
        }
    }
}
