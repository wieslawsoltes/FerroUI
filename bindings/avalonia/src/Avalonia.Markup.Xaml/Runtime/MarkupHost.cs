#nullable enable
using System.Collections.Concurrent;
using System.IO;
using System.Linq.Expressions;
using System.Reflection.Metadata;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Data.Core.Plugins;
using Avalonia.Markup.Xaml.MarkupExtensions.CompiledBindings;
using Avalonia.Platform;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml.XamlIl.Runtime
{
    /// <summary>What FerroUI asks while it loads markup. What the types of .NET are it reads in their metadata itself; here a type or a
    /// member that is used gets a number, which is its place in <see cref="s_known"/>, and the member of a number is called.</summary>
    internal static unsafe class MarkupHost
    {
        private static readonly List<object?> s_known = [null];
        private static readonly ConcurrentDictionary<object, int> s_numbers = new();
        private static readonly ConcurrentDictionary<int, Func<object?[], object?>> s_calls = new();
        private static readonly List<Assembly> s_assemblies = [];

        static MarkupHost()
        {
            // The assemblies the markup compiler needs, also when nothing used them yet.
            foreach (var needed in new[] { typeof(object), typeof(Control), typeof(Binding), typeof(System.ComponentModel.TypeConverterAttribute), typeof(System.ComponentModel.ITypeDescriptorContext),
                         typeof(System.ComponentModel.ISupportInitialize), typeof(System.Windows.Input.ICommand), typeof(HashSet<>), typeof(System.Xml.XmlException), typeof(MarkupHost) }) Add(needed.Assembly);
            AppDomain.CurrentDomain.AssemblyLoad += static (_, e) => Add(e.LoadedAssembly);
            foreach (var loaded in AppDomain.CurrentDomain.GetAssemblies()) Add(loaded);
            var table = new MarkupCalls { Assembly = &Metadata, Resolve = &Resolve, Place = &Place, Invoke = &Invoke, Release = &Release };
            FerroImports.MarkupHost(&table);
        }

        private static void Add(Assembly assembly) { lock (s_assemblies) if (!assembly.IsDynamic && !s_assemblies.Contains(assembly)) s_assemblies.Add(assembly); }

        private static int Number(object? known)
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
        private static Assembly? AssemblyAt(int index) { lock (s_assemblies) return index < s_assemblies.Count ? s_assemblies[index] : null; }

        /// <summary>Where the metadata of an assembly is. The assembly is kept, so it stays there.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Metadata(int index, byte** data, int* length)
        {
            var assembly = AssemblyAt(index);
            assembly?.TryGetRawMetadata(out *data, out *length);
            return assembly != null ? 1 : 0;
        }

        /// <summary>The number of a type by its token in an assembly, or of a member by its token in the type of a number.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Resolve(int of, int token)
        {
            try
            {
                if (token >> 24 is 1 or 2) return Number(AssemblyAt(of)!.ManifestModule.ResolveType(token));
                var type = (Type)Known(of);
                var handles = type.Module.ModuleHandle;
                return Number(token >> 24 == 4 ? FieldInfo.GetFieldFromHandle(handles.GetRuntimeFieldHandleFromMetadataToken(token), type.TypeHandle)
                    : MethodBase.GetMethodFromHandle(handles.GetRuntimeMethodHandleFromMetadataToken(token), type.TypeHandle));
            }
            catch (Exception) { return 0; }
        }

        /// <summary>The assembly a type is in, with its token there; -1 for one made while the program runs, -2 for an instance of a generic
        /// type, and -3 for an array, with its dimensions.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Place(int number, int* token)
        {
            var type = (Type)Known(number);
            *token = !type.IsArray ? type.MetadataToken : type.IsSZArray ? 0 : type.GetArrayRank();
            lock (s_assemblies) return type.IsArray ? -3 : type.IsConstructedGenericType ? -2 : s_assemblies.IndexOf(type.Assembly);
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Release(void* value) => GCHandle.FromIntPtr((nint)value).Free();

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Invoke(int member, ManagedItem* arguments, int count, ManagedItem* result)
        {
            try
            {
                var values = count == 0 ? [] : new object?[count];
                for (int i = 0; i < count; i++) values[i] = Read(arguments[i]);
                Write(s_calls.GetOrAdd(member, static number => CallOf(Known(number)))(values), result);
                return 0;
            }
            catch (Exception e)
            {
                Write(e, result);
                return -1;
            }
        }

        private static Func<object?[], object?> CallOf(object member)
        {
            if (member is FieldInfo field) return _ => field.GetValue(null);
            if (member is ConstructorInfo constructor) { var made = ConstructorInvoker.Create(constructor); return arguments => made.Invoke(arguments.AsSpan()); }
            var method = MethodInvoker.Create((MethodInfo)member);
            return ((MethodInfo)member).IsStatic ? arguments => method.Invoke(null, arguments.AsSpan()) : arguments => method.Invoke(arguments[0], arguments.AsSpan(1));
        }

        // ---- values

        private static Array List(in ManagedItem items)
        {
            var list = Array.CreateInstance((Type)Known(items.TypeId), items.Length);
            for (int i = 0; i < list.Length; i++) list.SetValue(Read(((ManagedItem*)items.Bits)[i]), i);
            return list;
        }

        private static object? Read(in ManagedItem item) => (TypeCode)item.Kind switch
        {
            TypeCode.Empty => null,
            TypeCode.Object => GCHandle.FromIntPtr((nint)item.Bits).Target,
            TypeCode.UInt64 => (ulong)item.Bits,
            TypeCode.Single or TypeCode.Double => Convert.ChangeType(BitConverter.Int64BitsToDouble(item.Bits), (TypeCode)item.Kind),
            TypeCode.Decimal => Unsafe.ReadUnaligned<decimal>(in Unsafe.As<long, byte>(ref Unsafe.AsRef(in item.Bits))),
            TypeCode.String => Encoding.UTF8.GetString((byte*)item.Bits, (int)item.Length),
            < TypeCode.String => Convert.ChangeType(item.Bits, (TypeCode)item.Kind),
            (TypeCode)101 => Enum.ToObject((Type)Known(item.TypeId), item.Bits),
            (TypeCode)103 => List(item),
            _ => Known(item.TypeId),
        };

        /// <summary>A value for FerroUI, which frees the handle of an object.</summary>
        public static void Write(object? value, ManagedItem* item)
        {
            *item = default;
            if (value == null) return;
            var type = value.GetType();
            var code = Type.GetTypeCode(type);
            if (value is MemberInfo) (item->Kind, item->TypeId) = (value is Type ? 100 : 102, Number(value));
            else if (code is < TypeCode.Boolean or > TypeCode.Double) (item->Kind, item->TypeId, item->Bits) = (1, Number(type), GCHandle.ToIntPtr(GCHandle.Alloc(value)));
            else (item->Kind, item->TypeId, item->Bits) = (type.IsEnum ? 101 : (int)code, type.IsEnum ? Number(type) : 0, code switch
            {
                TypeCode.UInt64 => unchecked((long)Convert.ToUInt64(value)),
                TypeCode.Single or TypeCode.Double => BitConverter.DoubleToInt64Bits(Convert.ToDouble(value)),
                _ => Convert.ToInt64(value),
            });
        }

        /// <summary>What FerroUI made, or throws what it, or .NET meanwhile, could not do.</summary>
        public static object? Take(ManagedItem item, int status = 0)
        {
            var value = Read(item);
            if (item.Kind == 1) GCHandle.FromIntPtr((nint)item.Bits).Free();
            if (status < 0) ExceptionDispatchInfo.Throw(value as Exception ?? new XamlLoadException());
            return value;
        }
    }

    /// <summary>Content FerroUI builds when somebody asks for it, by its number.</summary>
    internal sealed unsafe class MarkupContent(long id)
    {
        ~MarkupContent()
        {
            long known = id;
            FerroNative.PostToUiThread(() => FerroImports.MarkupFree(known));
        }

        /// <summary>The content of a template or of a resource, with what is around it.</summary>
        public object Build(IServiceProvider services) => Build(services, null)!;

        /// <summary>Sets up an object from a document in place of the one of its class.</summary>
        public void Populate(object target) => Build(null, target);

        private object? Build(IServiceProvider? services, object? target)
        {
            var given = stackalloc ManagedItem[2];
            MarkupHost.Write(services, given);
            MarkupHost.Write(target, given + 1);
            ManagedItem built;
            int status = FerroImports.MarkupBuild(id, given, &built);
            GC.KeepAlive(this);
            return MarkupHost.Take(built, status);
        }
    }

    /// <summary>What markup makes of members of .NET.</summary>
    internal static class MarkupMembers
    {
        public static ClrPropertyInfo Property(string name, MethodInfo? getter, MethodInfo? setter, Type type, object?[] index)
        {
            var (get, set) = (getter != null ? MethodInvoker.Create(getter) : null, setter != null ? MethodInvoker.Create(setter) : null);
            return new ClrPropertyInfo(name,
                get == null ? null : target => get.Invoke(target, index.AsSpan()),
                set == null ? null : (target, value) => { if (index.Length == 0) set.Invoke(target, value); else set.Invoke(target, (Span<object?>)[.. index, value]); },
                type);
        }

        public static Func<WeakReference<object?>, IPropertyInfo, IPropertyAccessor> Items(int index)
            => (target, info) => PropertyInfoAccessorFactory.CreateIndexerPropertyAccessor(target, info, index);

        public static CompiledBindingPathBuilder Method(CompiledBindingPathBuilder path, MethodInfo method, bool acceptsNull)
            => path.Method(method.MethodHandle, Expression.GetDelegateType([.. method.GetParameters().Select(parameter => parameter.ParameterType), method.ReturnType]).TypeHandle, acceptsNull);

        public static CompiledBindingPathBuilder Command(CompiledBindingPathBuilder path, string name, MethodInfo method, MethodInfo? asked, string properties)
        {
            var (execute, can) = (MethodInvoker.Create(method), asked != null ? MethodInvoker.Create(asked) : null);
            bool takes = method.GetParameters().Length > 0;
            return path.Command(name, (target, parameter) => { if (takes) execute.Invoke(target, parameter); else execute.Invoke(target); },
                can == null ? null : (target, parameter) => (bool)can.Invoke(target, parameter)!, properties.Split('\n', StringSplitOptions.RemoveEmptyEntries));
        }

        public static bool CanLoad(string uri) => AvaloniaLocator.Current.GetService<AvaloniaXamlLoader.IRuntimeXamlLoader>() != null && AssetLoader.Exists(new Uri(uri));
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
        public static object Load(RuntimeXamlLoaderDocument document, RuntimeXamlLoaderConfiguration configuration) => LoadGroup([document], configuration)[0];

        public static IReadOnlyList<object> LoadGroup(IReadOnlyCollection<RuntimeXamlLoaderDocument> documents, RuntimeXamlLoaderConfiguration configuration)
        {
            if (documents.Count == 0) return [];
            var texts = documents.Select(static document => { using var reader = new StreamReader(document.XamlStream); return (document, reader.ReadToEnd()); }).ToArray();
            var given = stackalloc ManagedItem[2];
            Runtime.MarkupHost.Write(configuration.DiagnosticHandler, given);
            int flags = (configuration.UseCompiledBindingsByDefault ? 1 : 0) | (configuration.DesignMode ? 2 : 0) | (configuration.CreateSourceInfo ? 4 : 0);
            long group = FerroImports.MarkupGroup(configuration.LocalAssembly?.GetName().Name, flags, given);
            foreach (var (document, text) in texts)
            {
                Runtime.MarkupHost.Write(Runtime.XamlIlRuntimeHelpers.CreateRootServiceProviderV3(document.ServiceProvider), given);
                Runtime.MarkupHost.Write(document.RootInstance, given + 1);
                FerroImports.MarkupDocument(group, text, document.Document, document.BaseUri?.ToString(), given);
            }
            var built = new ManagedItem[texts.Length];
            int status;
            fixed (ManagedItem* first = built) status = FerroImports.MarkupLoad(group, first, built.Length);
            if (status < 0) Runtime.MarkupHost.Take(built[0], status);
            return Array.ConvertAll(built, static item => Runtime.MarkupHost.Take(item)!);
        }
    }
}

// What the linked source names of the markup compiler and of the bindings of .NET, which FerroUI has in Rust.
namespace XamlX { internal static class TrimmingMessages { public const string Sre = "XAML loaded at run time names types that may be trimmed."; } }
namespace Avalonia.Markup.Xaml.XamlIl.CompilerExtensions { internal static class InRust; }
namespace Avalonia.Data.Core.ExpressionNodes { internal static class InRust; }
namespace Avalonia.Data.Core.Parsers { internal static class InRust; }
