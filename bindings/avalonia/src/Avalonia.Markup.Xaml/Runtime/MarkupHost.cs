#nullable enable
using System.Collections.Concurrent;
using System.IO;
using System.Reflection.Metadata;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using Avalonia.Data.Core.Plugins;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml.XamlIl.Runtime
{
    /// <summary>What FerroUI asks while it loads markup. What the types of .NET are it reads in their metadata itself; here an assembly, a type or a
    /// member that is used gets a number, which is its place in <see cref="s_known"/>, and the member of a number is called.</summary>
    internal static unsafe partial class MarkupHost
    {
        private static readonly ConcurrentDictionary<int, object> s_known = new();
        private static readonly ConcurrentDictionary<object, int> s_numbers = new();
        private static readonly ConcurrentDictionary<int, Func<object?[], object?>> s_calls = new();
        private static int s_last;

        internal static class TrimmingMessages { public const string Sre = "XAML loaded at run time names types that may be trimmed."; }

        static partial void Started()
        {
            AppDomain.CurrentDomain.AssemblyLoad += static (_, e) => Add(e.LoadedAssembly);
            foreach (var loaded in AppDomain.CurrentDomain.GetAssemblies()) Add(loaded);
        }

        /// <summary>FerroUI reads the metadata where it is: the assembly is kept, so it stays there.</summary>
        private static void Add(Assembly assembly)
        {
            if (!assembly.IsDynamic && assembly.TryGetRawMetadata(out byte* data, out int length)) FerroImports.MarkupAssembly(Number(assembly), data, length);
        }

        private static int Number(object? known) => known == null ? 0 : s_numbers.GetOrAdd(known, static known =>
        {
            int number = Interlocked.Increment(ref s_last);
            s_known[number] = known;
            return number;
        });

        /// <summary>The number of a type by its token in the assembly of a number, or of a member by its token in the type of one.</summary>
        private static int Resolve(int of, int token)
        {
            if (s_known[of] is Assembly assembly) return Number(assembly.ManifestModule.ResolveType(token));
            var type = (Type)s_known[of];
            var handles = type.Module.ModuleHandle;
            return Number(token >> 24 == 4 ? FieldInfo.GetFieldFromHandle(handles.GetRuntimeFieldHandleFromMetadataToken(token), type.TypeHandle)
                : MethodBase.GetMethodFromHandle(handles.GetRuntimeMethodHandleFromMetadataToken(token), type.TypeHandle));
        }

        /// <summary>The assembly a type is in, with its token there; -2 for an instance of a generic type, and -3 for an array, with its dimensions.</summary>
        private static int Place(int number, int* token)
        {
            var type = (Type)s_known[number];
            *token = !type.IsArray ? type.MetadataToken : type.IsSZArray ? 0 : type.GetArrayRank();
            return type.IsArray ? -3 : type.IsConstructedGenericType ? -2 : Number(type.Assembly);
        }

        private static void Release(nint value) => GCHandle.FromIntPtr(value).Free();

        private static int Invoke(int member, ManagedItem* arguments, int count, ManagedItem* result)
        {
            Write(s_calls.GetOrAdd(member, static number => CallOf(s_known[number]))(Values(arguments, count)), result);
            return 0;
        }

        private static Func<object?[], object?> CallOf(object member)
        {
            if (member is FieldInfo field) return _ => field.GetValue(null);
            if (member is ConstructorInfo constructor) { var made = ConstructorInvoker.Create(constructor); return arguments => made.Invoke(arguments.AsSpan()); }
            var method = MethodInvoker.Create((MethodInfo)member);
            return ((MethodInfo)member).IsStatic ? arguments => method.Invoke(null, arguments.AsSpan()) : arguments => method.Invoke(arguments[0], arguments.AsSpan(1));
        }

        // ---- values

        private static object?[] Values(ManagedItem* items, long count)
        {
            var values = count == 0 ? [] : new object?[count];
            for (int i = 0; i < values.Length; i++) values[i] = Read(items[i]);
            return values;
        }

        private static Array List(object?[] values, Type type)
        {
            if (type == typeof(object)) return values;
            var list = Array.CreateInstance(type, values.Length);
            Array.Copy(values, list, values.Length);
            return list;
        }

        private static object? Read(in ManagedItem item) => item.Kind switch
        {
            0 => null,
            1 => GCHandle.FromIntPtr((nint)item.Bits).Target,
            2 => RuntimeHelpers.Box(ref Unsafe.As<long, byte>(ref Unsafe.AsRef(in item.Bits)), ((Type)s_known[item.TypeId]).TypeHandle),
            3 => Encoding.UTF8.GetString((byte*)item.Bits, (int)item.Length),
            4 => List(Values((ManagedItem*)item.Bits, item.Length), (Type)s_known[item.TypeId]),
            _ => s_known[item.TypeId],
        };

        /// <summary>A value for FerroUI, which frees the handle of an object.</summary>
        private static void Write(object? value, ManagedItem* item) => (item->Kind, item->TypeId, item->Bits) = value switch
        {
            null => (0, 0, 0L),
            MemberInfo => (value is Type ? 5 : 6, Number(value), 0),
            bool known => (7, 0, known ? 1 : 0),
            int known => (8, 0, known),
            _ => (1, Number(value.GetType()), GCHandle.ToIntPtr(GCHandle.Alloc(value))),
        };

        /// <summary>Has FerroUI build content, or, with none, the documents <paramref name="texts"/> has, and throws what it, or .NET meanwhile, could not do.</summary>
        internal static object? Build(FerroOwned? content, string? texts, params ReadOnlySpan<object?> given)
        {
            var items = stackalloc ManagedItem[given.Length];
            ManagedItem built;
            for (int i = 0; i < given.Length; i++) Write(given[i], items + i);
            int status = FerroImports.MarkupBuild(content?.Handle ?? 0, texts, items, given.Length, &built);
            GC.KeepAlive(content);
            var value = Read(built);
            if (built.Kind == 1) Release((nint)built.Bits);
            if (status < 0) ExceptionDispatchInfo.Throw(value as Exception ?? new XamlLoadException());
            return value;
        }

        internal static object Load(RuntimeXamlLoaderDocument document, RuntimeXamlLoaderConfiguration configuration) => LoadGroup([document], configuration)[0];

        /// <summary>Loads documents, which may include each other. U+001F, which no document can have, is between the texts.</summary>
        internal static IReadOnlyList<object> LoadGroup(IReadOnlyCollection<RuntimeXamlLoaderDocument> documents, RuntimeXamlLoaderConfiguration configuration)
        {
            if (documents.Count == 0) return [];
            StringBuilder texts = new(configuration.LocalAssembly?.GetName().Name);
            List<object?> given = [configuration.DiagnosticHandler, configuration.UseCompiledBindingsByDefault, configuration.DesignMode, configuration.CreateSourceInfo];
            foreach (var document in documents)
            {
                using var reader = new StreamReader(document.XamlStream);
                texts.Append('\u001f').Append(reader.ReadToEnd()).Append('\u001f').Append(document.Document).Append('\u001f').Append(document.BaseUri);
                given.AddRange(XamlIlRuntimeHelpers.CreateRootServiceProviderV3(document.ServiceProvider), document.RootInstance);
            }
            return (object[])Build(null, texts.ToString(), [.. given])!;
        }
    }

    /// <summary>Content FerroUI builds when somebody asks for it, by its handle: that of a template or of a resource, with what is around it, or a document
    /// in place of the one of a class, whose object it sets up.</summary>
    internal sealed class MarkupContent(long content)
    {
        private readonly FerroOwned _content = new((ulong)content);
        public object Build(IServiceProvider services) => MarkupHost.Build(_content, null, services, null)!;
        public void Populate(object target) => MarkupHost.Build(_content, null, null, target);
    }

    /// <summary>A method as the delegates of a compiled path call it, with the values it always gets after or before theirs.</summary>
    internal sealed class MarkupMember(MethodInfo method, object?[] always)
    {
        private readonly MethodInvoker _method = MethodInvoker.Create(method);
        private readonly bool _takes = method.GetParameters().Length > always.Length;

        public object? Get(object target) => _method.Invoke(target, always.AsSpan());
        public bool Can(object target, object? parameter) => (bool)_method.Invoke(target, parameter)!;
        public IPropertyAccessor Make(WeakReference<object?> target, IPropertyInfo info) => (IPropertyAccessor)_method.Invoke(null, target, info, always[0])!;

        public void Set(object target, object? value)
        {
            if (!_takes) Get(target);
            else if (always.Length == 0) _method.Invoke(target, value);
            else _method.Invoke(target, (Span<object?>)[.. always, value]);
        }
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
        public IAvaloniaXamlIlEagerParentStackProvider? ParentProvider => Around?.AsEagerParentStackProvider();

        public IEnumerable<object> Parents => DirectParentsStack.Reverse().Concat(Around?.Parents ?? []);
        private IAvaloniaXamlIlParentStackProvider? Around => _around?.GetService(typeof(IAvaloniaXamlIlParentStackProvider)) as IAvaloniaXamlIlParentStackProvider;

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
