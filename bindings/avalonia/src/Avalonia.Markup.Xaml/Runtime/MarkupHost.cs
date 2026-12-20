#nullable enable
using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Linq.Expressions;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Data.Core;
using Avalonia.Data.Core.Plugins;
using Avalonia.Markup.Xaml.MarkupExtensions.CompiledBindings;
using Avalonia.Metadata;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml.XamlIl.Runtime
{
    /// <summary>What FerroUI asks while it loads markup: the types of .NET and their members, and the calls of them. A type or a
    /// member is the number it has in <see cref="s_known"/>.</summary>
    internal static unsafe class MarkupHost
    {
        private const BindingFlags Declared = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Static | BindingFlags.Instance | BindingFlags.DeclaredOnly;

        private static readonly List<object?> s_known = [null];
        private static readonly ConcurrentDictionary<object, int> s_numbers = new();
        private static readonly ConcurrentDictionary<int, Func<object?[], object?>> s_calls = new();
        private static readonly List<Assembly> s_assemblies = [];
        [ThreadStatic] private static byte[]? s_description;
        [ThreadStatic] private static ExceptionDispatchInfo? s_thrown;

        static MarkupHost()
        {
            // The assemblies the markup compiler needs, also when nothing used them yet.
            foreach (var needed in new[] { typeof(object), typeof(Control), typeof(Binding), typeof(System.ComponentModel.TypeConverterAttribute), typeof(System.ComponentModel.ITypeDescriptorContext),
                         typeof(System.ComponentModel.ISupportInitialize), typeof(System.Windows.Input.ICommand), typeof(HashSet<>) }) Assemblies(needed.Assembly);
            var table = new MarkupCalls
            {
                FindType = &FindType, Describe = &Describe, Instantiate = &Instantiate, TypeOf = &TypeOf, IsAssignable = &IsAssignable,
                Invoke = &Invoke, Make = &Make, Release = &Release, Diagnose = &Diagnose,
            };
            FerroImports.MarkupHost(&table);
        }

        // ---- numbers

        public static int Number(object? known)
        {
            if (known == null) return 0;
            if (s_numbers.TryGetValue(known, out int number)) return number;
            lock (s_known)
            {
                if (s_numbers.TryGetValue(known, out number)) return number;
                s_known.Add(known);
                return s_numbers[known] = s_known.Count - 1;
            }
        }

        private static object Known(int number) { lock (s_known) return s_known[number]!; }
        private static Type TypeAt(int number) => (Type)Known(number);

        private static int Assemblies(Assembly? wanted)
        {
            lock (s_assemblies)
            {
                foreach (var loaded in AppDomain.CurrentDomain.GetAssemblies())
                    if (!loaded.IsDynamic && !s_assemblies.Contains(loaded)) s_assemblies.Add(loaded);
                return wanted != null ? s_assemblies.IndexOf(wanted) : s_assemblies.Count;
            }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int FindType(byte* name, int length, int assembly)
        {
            try
            {
                var text = Encoding.UTF8.GetString(name, length);
                if (assembly >= 0) return Number(s_assemblies[assembly].GetType(text));
                for (int i = 0, count = Assemblies(null); i < count; i++)
                    if (s_assemblies[i].GetType(text) is { } found) return Number(found);
            }
            catch (Exception) { }
            return 0;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Instantiate(int of, int kind, int* arguments, int count)
        {
            try
            {
                if (kind == 2) return Number(arguments[0] == 1 ? TypeAt(of).MakeArrayType() : TypeAt(of).MakeArrayType(arguments[0]));
                var types = new Type[count];
                for (int i = 0; i < count; i++) types[i] = TypeAt(arguments[i]);
                return Number(kind == 0 ? TypeAt(of).MakeGenericType(types) : ((MethodInfo)Known(of)).MakeGenericMethod(types));
            }
            catch (Exception) { return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int TypeOf(void* value) => Number(GCHandle.FromIntPtr((nint)value).Target?.GetType());

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int IsAssignable(int to, int from) => TypeAt(to).IsAssignableFrom(TypeAt(from)) ? 1 : 0;

        // ---- descriptions: numbers of 32 bits, and texts behind their length

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte* Describe(int number, int part, int* length)
        {
            var description = new Description();
            try
            {
                switch (part)
                {
                    case 0: description.Type(TypeAt(number)); break;
                    case 1: description.Members(TypeAt(number)); break;
                    case 2: description.Method((MethodBase)Known(number)); break;
                    default: description.Assemblies(number, Assemblies(null)); break;
                }
            }
            catch (Exception e) { s_thrown = ExceptionDispatchInfo.Capture(e); }
            // FerroUI copies it at once.
            s_description = GC.AllocateUninitializedArray<byte>((int)description.Bytes.Length, pinned: true);
            description.Bytes.GetBuffer().AsSpan(0, s_description.Length).CopyTo(s_description);
            *length = s_description.Length;
            return (byte*)Unsafe.AsPointer(ref MemoryMarshal.GetArrayDataReference(s_description));
        }

        private readonly struct Description()
        {
            public readonly MemoryStream Bytes = new(512);

            private void Int(int value) => Bytes.Write(MemoryMarshal.AsBytes(new ReadOnlySpan<int>(ref value)));

            private void Text(string? value)
            {
                var text = Encoding.UTF8.GetBytes(value ?? string.Empty);
                Int(text.Length);
                Bytes.Write(text);
            }

            private void Types(Type[] types)
            {
                Int(types.Length);
                foreach (var type in types) Int(Number(type));
            }

            private void Constant(Type? type, object? value)
            {
                switch (value)
                {
                    case null: Int(0); return;
                    case string text: Int(18); Text(text); return;
                    case Type known: Int(100); Int(Number(known)); return;
                    case IReadOnlyCollection<CustomAttributeTypedArgument> items:
                        Int(101);
                        Int(items.Count);
                        foreach (var item in items) Constant(item.ArgumentType, item.Value);
                        return;
                }
                ManagedItem number;
                Items.Write(value, &number);
                Int(number.Kind);
                Bytes.Write(MemoryMarshal.AsBytes(new ReadOnlySpan<long>(ref number.Bits)));
            }

            private void Attributes(IList<CustomAttributeData> all)
            {
                // What the compilers of C# add is nothing to markup.
                var told = all.Where(one => one.AttributeType.Namespace is not { } space || !space.StartsWith("System", StringComparison.Ordinal) || space == "System.ComponentModel").ToList();
                Int(told.Count);
                foreach (var one in told)
                {
                    Int(Number(one.AttributeType));
                    Int(one.ConstructorArguments.Count);
                    foreach (var argument in one.ConstructorArguments) Constant(argument.ArgumentType, argument.Value);
                    Int(one.NamedArguments.Count);
                    foreach (var argument in one.NamedArguments) { Text(argument.MemberName); Constant(argument.TypedValue.ArgumentType, argument.TypedValue.Value); }
                }
            }

            private static string FullName(Type type) => type.IsNested && !type.IsGenericParameter ? FullName(type.DeclaringType!) + "+" + type.Name
                : type.Namespace is { Length: > 0 } space && !type.IsGenericParameter ? space + "." + type.Name : type.Name;

            public void Type(Type type)
            {
                bool isConstructed = type.IsGenericType && !type.IsGenericTypeDefinition;
                Int((type.IsInterface ? 1 : 0) | (type.IsValueType ? 2 : 0) | (type.IsEnum ? 4 : 0) | (type.IsPublic || type.IsNestedPublic ? 8 : 0) | (type.IsNestedPrivate ? 16 : 0));
                Text(type.Namespace);
                Text(type.Name);
                Text(FullName(type));
                Int(MarkupHost.Assemblies(type.Assembly));
                Int(Number(type.DeclaringType));
                Int(isConstructed ? Number(type.GetGenericTypeDefinition()) : 0);
                Int(type.IsArray ? Number(type.GetElementType()) : 0);
                Int(type.IsEnum ? Number(Enum.GetUnderlyingType(type)) : 0);
                Types(isConstructed ? type.GetGenericArguments() : []);
                Types(type.IsGenericTypeDefinition ? type.GetGenericArguments() : []);
            }

            public void Method(MethodBase method)
            {
                Int(Number(method));
                Int((method.IsPublic ? 8 : 0) | (method.IsStatic ? 32 : 0) | (method.IsFamily || method.IsFamilyOrAssembly ? 64 : 0) | (method.IsPrivate ? 128 : 0) | (method.IsGenericMethodDefinition ? 256 : 0));
                Text(method.Name);
                Int(Number(method.DeclaringType));
                Int(Number(method is MethodInfo { ReturnType: var returned } ? returned : typeof(void)));
                var parameters = method.GetParameters();
                Int(parameters.Length);
                foreach (var parameter in parameters) { Int(Number(parameter.ParameterType)); Attributes(parameter.GetCustomAttributesData()); }
                Types(method.IsGenericMethod ? method.GetGenericArguments() : []);
                Attributes(method.GetCustomAttributesData());
            }

            public void Members(Type type)
            {
                Int(Number(type.BaseType));
                Types(type.IsGenericParameter ? [] : type.GetInterfaces());
                Attributes(type.GetCustomAttributesData());
                var methods = type.GetMethods(Declared);
                Int(methods.Length);
                foreach (var method in methods) Method(method);
                var constructors = type.GetConstructors(BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance);
                Int(constructors.Length);
                foreach (var constructor in constructors) Method(constructor);
                var properties = type.GetProperties(Declared);
                Int(properties.Length);
                foreach (var property in properties)
                {
                    Text(property.Name);
                    Int(Number(property.PropertyType));
                    Int(Array.IndexOf(methods, property.GetGetMethod(true)));
                    Int(Array.IndexOf(methods, property.GetSetMethod(true)));
                    Types(Array.ConvertAll(property.GetIndexParameters(), parameter => parameter.ParameterType));
                    Attributes(property.GetCustomAttributesData());
                }
                var events = type.GetEvents(Declared);
                Int(events.Length);
                foreach (var one in events) { Text(one.Name); Int(Array.IndexOf(methods, one.GetAddMethod(true))); Int(Array.IndexOf(methods, one.GetRemoveMethod(true))); }
                var fields = type.GetFields(Declared);
                Int(fields.Length);
                foreach (var field in fields)
                {
                    Int(Number(field));
                    Int((field.IsPublic ? 8 : 0) | (field.IsStatic ? 32 : 0) | (field.IsLiteral ? 512 : 0));
                    Text(field.Name);
                    Int(Number(field.FieldType));
                    Constant(null, field.IsLiteral ? field.GetRawConstantValue() : null);
                    Attributes(field.GetCustomAttributesData());
                }
            }

            public void Assemblies(int first, int count)
            {
                Int(count - first);
                for (int i = first; i < count; i++)
                {
                    Text(s_assemblies[i].GetName().Name);
                    var spaces = s_assemblies[i].GetCustomAttributes<XmlnsDefinitionAttribute>().ToList();
                    Int(spaces.Count);
                    foreach (var space in spaces) { Text(space.XmlNamespace); Text(space.ClrNamespace); }
                }
            }
        }

        // ---- values

        internal static class Items
        {
            public static object? Read(in ManagedItem item) => item.Kind switch
            {
                0 => null,
                1 => GCHandle.FromIntPtr((nint)item.Bits).Target,
                3 => item.Bits != 0,
                4 => (char)item.Bits,
                5 => (sbyte)item.Bits,
                6 => (byte)item.Bits,
                7 => (short)item.Bits,
                8 => (ushort)item.Bits,
                9 => (int)item.Bits,
                10 => (uint)item.Bits,
                11 => item.Bits,
                12 => (ulong)item.Bits,
                13 => (float)BitConverter.Int64BitsToDouble(item.Bits),
                14 => BitConverter.Int64BitsToDouble(item.Bits),
                15 => Unsafe.ReadUnaligned<decimal>(in Unsafe.As<long, byte>(ref Unsafe.AsRef(in item.Bits))),
                18 => Encoding.UTF8.GetString((byte*)item.Bits, (int)item.Length),
                101 => Enum.ToObject(TypeAt(item.TypeId), item.Bits),
                _ => Known(item.TypeId),
            };

            public static void Write(object? value, ManagedItem* item)
            {
                *item = default;
                if (value == null) return;
                var type = value.GetType();
                var code = Type.GetTypeCode(type);
                item->Kind = (int)code;
                item->Bits = code switch
                {
                    TypeCode.Boolean => (bool)value ? 1 : 0,
                    TypeCode.Char => (char)value,
                    TypeCode.UInt64 => unchecked((long)Convert.ToUInt64(value)),
                    >= TypeCode.SByte and <= TypeCode.Int64 => Convert.ToInt64(value),
                    TypeCode.Single or TypeCode.Double => BitConverter.DoubleToInt64Bits(Convert.ToDouble(value)),
                    _ => 0,
                };
                if (type.IsEnum) (item->Kind, item->TypeId) = (101, Number(type));
                else if (code is < TypeCode.Boolean or > TypeCode.Double) (item->Kind, item->Bits) = (1, GCHandle.ToIntPtr(GCHandle.Alloc(value)));
            }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Release(void* value) => GCHandle.FromIntPtr((nint)value).Free();

        // ---- calls

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Invoke(int member, ManagedItem* arguments, int count, ManagedItem* result)
            => Answer(s_calls.TryGetValue(member, out var known) ? known : s_calls.GetOrAdd(member, static number => CallOf(Known(number))), arguments, count, result);

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Make(int what, ManagedItem* arguments, int count, ManagedItem* result) => Answer(s_makers[what], arguments, count, result);

        private static int Answer(Func<object?[], object?> call, ManagedItem* arguments, int count, ManagedItem* result)
        {
            try
            {
                var values = count == 0 ? [] : new object?[count];
                for (int i = 0; i < count; i++) values[i] = Items.Read(arguments[i]);
                Items.Write(call(values), result);
                return 0;
            }
            catch (Exception e)
            {
                s_thrown = ExceptionDispatchInfo.Capture(e);
                return -1;
            }
        }

        private static Func<object?[], object?> CallOf(object member)
        {
            switch (member)
            {
                case FieldInfo field: return _ => field.GetValue(null);
                case ConstructorInfo constructor:
                    var made = ConstructorInvoker.Create(constructor);
                    return arguments => made.Invoke(arguments.AsSpan());
                default:
                    var method = (MethodInfo)member;
                    var invoked = MethodInvoker.Create(method);
                    if (method.IsStatic) return arguments => invoked.Invoke(null, arguments.AsSpan());
                    return arguments => invoked.Invoke(arguments[0], arguments.AsSpan(1));
            }
        }

        // ---- what the code of the markup compiler makes for itself

        private static readonly Func<object?[], object?>[] s_makers =
        [
            values => new MarkupServices(values),
            values => new MarkupNamespaces((string)values[0]!),
            values => ((IServiceProvider?)values[0])?.GetService(typeof(INameScope)),
            values => (((IServiceProvider?)values[0])?.GetService(typeof(IRootObjectProvider)) as IRootObjectProvider)?.RootObject,
            values => s_deferred.GetOrAdd((Type)values[2]!, static type => typeof(XamlIlRuntimeHelpers).GetMethod(nameof(XamlIlRuntimeHelpers.DeferredTransformationFactoryV2))!
                .MakeGenericMethod(type).CreateDelegate<Func<Func<IServiceProvider, object>, IServiceProvider, Func<IServiceProvider, object>>>())
                (new MarkupContent((long)values[0]!).Build, (IServiceProvider)values[1]!).Target,
            values => Delegate.CreateDelegate((Type)values[0]!, values[1], (MethodInfo)values[2]!),
            values =>
            {
                var array = Array.CreateInstance((Type)values[0]!, values.Length - 1);
                for (int i = 1; i < values.Length; i++) array.SetValue(values[i], i - 1);
                return array;
            },
            values => Property((string)values[0]!, (MethodInfo?)values[1], (MethodInfo?)values[2], (Type)values[3]!, values[4..]),
            values =>
            {
                int index = (int)values[0]!;
                return (Func<WeakReference<object?>, IPropertyInfo, IPropertyAccessor>)((target, info) => PropertyInfoAccessorFactory.CreateIndexerPropertyAccessor(target, info, index));
            },
            values =>
            {
                var method = (MethodInfo)values[1]!;
                var type = Expression.GetDelegateType([.. method.GetParameters().Select(parameter => parameter.ParameterType), method.ReturnType]);
                return ((CompiledBindingPathBuilder)values[0]!).Method(method.MethodHandle, type.TypeHandle, (bool)values[2]!);
            },
            values =>
            {
                var (execute, can) = (MethodInvoker.Create((MethodInfo)values[2]!), values[3] is MethodInfo asked ? MethodInvoker.Create(asked) : null);
                bool takes = ((MethodInfo)values[2]!).GetParameters().Length > 0;
                return ((CompiledBindingPathBuilder)values[0]!).Command((string)values[1]!,
                    (target, parameter) => { if (takes) execute.Invoke(target, parameter); else execute.Invoke(target); },
                    can == null ? null : (target, parameter) => (bool)can.Invoke(target, parameter)!,
                    ((string)values[4]!).Split('\n', StringSplitOptions.RemoveEmptyEntries));
            },
            values => AvaloniaLocator.Current.GetService<AvaloniaXamlLoader.IRuntimeXamlLoader>() != null && AssetLoader.Exists(new Uri((string)values[0]!)),
            values => RuntimeHelpers.GetUninitializedObject((Type)values[0]!),
            values => values[0],
        ];

        private static readonly ConcurrentDictionary<Type, Func<Func<IServiceProvider, object>, IServiceProvider, Func<IServiceProvider, object>>> s_deferred = new();

        private static ClrPropertyInfo Property(string name, MethodInfo? getter, MethodInfo? setter, Type type, object?[] index)
        {
            var (get, set) = (getter != null ? MethodInvoker.Create(getter) : null, setter != null ? MethodInvoker.Create(setter) : null);
            return new ClrPropertyInfo(name,
                get == null ? null : target => get.Invoke(target, index.AsSpan()),
                set == null ? null : (target, value) => { if (index.Length == 0) set.Invoke(target, value); else set.Invoke(target, (Span<object?>)[.. index, value]); },
                type);
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Diagnose(void* handler, MarkupProblem* problem)
        {
            try
            {
                var severity = (RuntimeXamlDiagnosticSeverity)(problem->Severity + 1);
                var told = new RuntimeXamlDiagnostic(Text(problem->Id, problem->IdLength)!, severity, Text(problem->Text, problem->TextLength)!, problem->Line, problem->Position) { Document = Text(problem->Document, problem->DocumentLength) };
                return (int)((RuntimeXamlLoaderConfiguration.XamlDiagnosticFunc)GCHandle.FromIntPtr((nint)handler).Target!)(told) - 1;
            }
            catch (Exception e)
            {
                s_thrown = ExceptionDispatchInfo.Capture(e);
                return 3;
            }
        }

        public static string? Text(byte* text, long length) => length > 0 ? Encoding.UTF8.GetString(text, (int)length) : null;

        // ---- loading

        /// <summary>Builds a document or content of one, or sets up an object from it.</summary>
        public static object? Build(long id, int index, IServiceProvider? services, object? target)
        {
            ManagedItem built;
            Check(FerroImports.MarkupBuild(id, index, Handle(services), Handle(target), &built));
            var value = Items.Read(built);
            if (built.Kind == 1) GCHandle.FromIntPtr((nint)built.Bits).Free();
            return value;
        }

        public static Type? RootType(long group, int index) => FerroImports.MarkupRootType(group, index) is > 0 and var number ? TypeAt(number) : null;

        public static void* Handle(object? value) => value != null ? (void*)GCHandle.ToIntPtr(GCHandle.Alloc(value)) : null;

        /// <summary>Throws what FerroUI could not do, or what .NET threw meanwhile.</summary>
        public static long Check(long status)
        {
            if (status >= 0) return status;
            var thrown = s_thrown;
            s_thrown = null;
            var errors = new List<Exception>();
            MarkupProblem problem;
            for (int i = 0; FerroImports.MarkupProblem(i, &problem); i++)
            {
                if (problem.TextLength == 0) thrown?.Throw();
                errors.Add(new System.Xml.XmlException(Text(problem.Text, problem.TextLength), null, problem.Line, problem.Position));
            }
            throw errors.Count == 1 ? errors[0] : new AggregateException(errors);
        }
    }

    /// <summary>Content FerroUI builds when somebody asks for it.</summary>
    internal sealed class MarkupContent(long id)
    {
        ~MarkupContent()
        {
            long known = id;
            FerroNative.PostToUiThread(() => FerroImports.MarkupFree(known));
        }
        public object Build(IServiceProvider services) { var built = MarkupHost.Build(id, 0, services, null)!; GC.KeepAlive(this); return built; }
    }

    /// <summary>The namespaces of a place in a document, from lines of a prefix, a namespace and an assembly.</summary>
    internal sealed class MarkupNamespaces(string lines) : IAvaloniaXamlIlXmlNamespaceInfoProvider
    {
        public IReadOnlyDictionary<string, IReadOnlyList<AvaloniaXamlIlXmlNamespaceInfo>> XmlNamespaces
            => field ??= lines.Split('\n', StringSplitOptions.RemoveEmptyEntries).Select(line => line.Split('\t')).GroupBy(parts => parts[0])
                .ToDictionary(group => group.Key, group => (IReadOnlyList<AvaloniaXamlIlXmlNamespaceInfo>)group.Select(parts => new AvaloniaXamlIlXmlNamespaceInfo { ClrNamespace = parts[1], ClrAssemblyName = parts[2] }).ToList());
    }

    /// <summary>The services of a place in a document, for markup extensions, converters and templates.</summary>
    internal sealed class MarkupServices(object?[] place) : System.ComponentModel.ITypeDescriptorContext, IRootObjectProvider, IProvideValueTarget, IUriContext, IAvaloniaXamlIlEagerParentStackProvider
    {
        private const int Before = 7;
        private readonly IServiceProvider? _around = (IServiceProvider?)place[0];
        private IServiceProvider? _inner;

        public object RootObject => place[1] ?? (_around?.GetService(typeof(IRootObjectProvider)) as IRootObjectProvider)?.RootObject!;
        public object IntermediateRootObject => place[2]!;
        public object TargetObject => place[3]!;
        public object TargetProperty => place[4]!;
        public Uri BaseUri { get => field ??= place[5] is string uri ? new Uri(uri) : null!; set; }
        public IReadOnlyList<object> DirectParentsStack => field ??= new ArraySegment<object>(place!, Before, place.Length - Before);
        public IAvaloniaXamlIlEagerParentStackProvider? ParentProvider => (_around?.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) as IAvaloniaXamlIlParentStackProvider)?.AsEagerParentStackProvider();

        public IEnumerable<object> Parents
        {
            get
            {
                for (int i = place.Length - 1; i >= Before; i--) yield return place[i]!;
                if (_around?.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) is IAvaloniaXamlIlParentStackProvider around)
                    foreach (var parent in around.Parents) yield return parent;
            }
        }

        public object? GetService(Type type)
        {
            if ((_inner ??= XamlIlRuntimeHelpers.CreateInnerServiceProviderV1(this)).GetService(type) is { } inner) return inner;
            if (type == typeof(IAvaloniaXamlIlXmlNamespaceInfoProvider)) return place[6];
            return type.IsInterface && type != typeof(IServiceProvider) && type.IsInstanceOfType(this) ? this : _around?.GetService(type);
        }

        System.ComponentModel.IContainer? System.ComponentModel.ITypeDescriptorContext.Container => null;
        object? System.ComponentModel.ITypeDescriptorContext.Instance => null;
        System.ComponentModel.PropertyDescriptor? System.ComponentModel.ITypeDescriptorContext.PropertyDescriptor => null;
        void System.ComponentModel.ITypeDescriptorContext.OnComponentChanged() { }
        bool System.ComponentModel.ITypeDescriptorContext.OnComponentChanging() => false;
    }
}

namespace Avalonia.Markup.Xaml.XamlIl
{
    /// <summary>Loads markup at run time: FerroUI parses and resolves it and builds its objects.</summary>
    internal static unsafe class AvaloniaXamlIlRuntimeCompiler
    {
        public static object Load(RuntimeXamlLoaderDocument document, RuntimeXamlLoaderConfiguration configuration)
            => LoadGroup([document], configuration)[0];

        public static IReadOnlyList<object> LoadGroup(IReadOnlyCollection<RuntimeXamlLoaderDocument> documents, RuntimeXamlLoaderConfiguration configuration)
        {
            RuntimeHelpers.RunClassConstructor(typeof(Runtime.MarkupHost).TypeHandle);
            var all = documents.ToArray();
            var texts = new List<GCHandle>();
            var given = new MarkupDocument[all.Length];
            var handler = configuration.DiagnosticHandler;
            void* diagnostics = Runtime.MarkupHost.Handle(handler);
            long group;
            try
            {
                for (int i = 0; i < all.Length; i++)
                {
                    using var reader = new StreamReader(all[i].XamlStream);
                    given[i].Text = Pinned(reader.ReadToEnd(), texts, out given[i].TextLength);
                    given[i].Name = Pinned(all[i].Document, texts, out given[i].NameLength);
                    given[i].BaseUri = Pinned(all[i].BaseUri?.ToString(), texts, out given[i].BaseUriLength);
                    given[i].RootType = Runtime.MarkupHost.Number(all[i].RootInstance?.GetType());
                }
                byte* local = Pinned(configuration.LocalAssembly?.GetName().Name, texts, out long localLength);
                int flags = (configuration.UseCompiledBindingsByDefault ? 1 : 0) | (configuration.DesignMode ? 2 : 0) | (configuration.CreateSourceInfo ? 4 : 0);
                fixed (MarkupDocument* first = given) group = Runtime.MarkupHost.Check(FerroImports.MarkupGroup(first, given.Length, local, localLength, flags, diagnostics));
            }
            finally
            {
                foreach (var text in texts) text.Free();
                if (diagnostics != null) GCHandle.FromIntPtr((nint)diagnostics).Free();
            }
            try { return all.Select((document, index) => LoadOrPopulate(group, index, document)).ToArray(); }
            finally { FerroImports.MarkupFree(group); }
        }

        private static byte* Pinned(string? text, List<GCHandle> texts, out long length)
        {
            length = 0;
            if (text == null) return null;
            var bytes = Encoding.UTF8.GetBytes(text + "\0");
            length = bytes.Length - 1;
            texts.Add(GCHandle.Alloc(bytes, GCHandleType.Pinned));
            return (byte*)texts[^1].AddrOfPinnedObject();
        }

        private static object LoadOrPopulate(long group, int index, RuntimeXamlLoaderDocument document)
        {
            var services = Runtime.XamlIlRuntimeHelpers.CreateRootServiceProviderV3(document.ServiceProvider);
            if (document.RootInstance is { } root)
            {
                Runtime.MarkupHost.Build(group, index, services, root);
                return root;
            }
            // A class with markup of its own makes its object, and takes this document in place of its own.
            var type = Runtime.MarkupHost.RootType(group, index);
            if (type?.GetField("!XamlIlPopulateOverride", BindingFlags.Static | BindingFlags.NonPublic | BindingFlags.Public) is not { } own) return Runtime.MarkupHost.Build(group, index, services, null)!;
            own.SetValue(null, new Action<object>(target => Runtime.MarkupHost.Build(group, index, services, target)));
            try { return Activator.CreateInstance(type)!; }
            finally { own.SetValue(null, null); }
        }
    }
}

// What the linked source names of the markup compiler and of the bindings of .NET, which FerroUI has in Rust.
namespace XamlX { internal static class TrimmingMessages { public const string Sre = "XAML loaded at run time names types that may be trimmed."; } }
namespace Avalonia.Markup.Xaml.XamlIl.CompilerExtensions { internal static class InRust; }
namespace Avalonia.Data.Core.ExpressionNodes { internal static class InRust; }
namespace Avalonia.Data.Core.Parsers { internal static class InRust; }
