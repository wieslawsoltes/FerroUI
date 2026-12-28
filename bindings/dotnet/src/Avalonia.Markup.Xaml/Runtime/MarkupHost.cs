using System.Collections.Concurrent;
using System.Reflection.Metadata;
using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using Avalonia.Data.Core.Plugins;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml.XamlIl.Runtime
{
    /// <summary>What FerroUI asks while it loads markup. What the types of .NET are it reads in their metadata itself; here an assembly, a type or a
    /// member that is used gets a number, the handle of its description, and the member of a number is called.</summary>
    internal static unsafe partial class MarkupHost
    {
        private static readonly ConcurrentDictionary<object, object> s_numbers = new();
        private static readonly ConcurrentDictionary<object, Func<object?[], object?>> s_calls = new();

        internal static class TrimmingMessages { public const string Sre = "XAML loaded at run time names types that may be trimmed."; }

        static partial void Started()
        {
            Platform.NativeAssets.Start(); Media.Fonts.FontAssets.Start(); Controls.InputArgumentsOfControls.Give();
            AppDomain.CurrentDomain.AssemblyLoad += static (_, e) => Add(e.LoadedAssembly);
            foreach (var loaded in AppDomain.CurrentDomain.GetAssemblies()) Add(loaded);
        }

        /// <summary>FerroUI reads the metadata where it is: the assembly is kept, so it stays there.</summary>
        private static void Add(Assembly assembly)
        {
            if (!assembly.IsDynamic && assembly.TryGetRawMetadata(out byte* data, out int length)) FerroImports.MarkupAssembly(Number(assembly), data, length);
        }

        private static nint Number(object? known) => known == null ? 0 : (nint)s_numbers.GetOrAdd(known, static known => GCHandle.ToIntPtr(GCHandle.Alloc(known)));

        private static object? At(nint handle) => GCHandle.FromIntPtr(handle).Target;

        /// <summary>The number of a type by its token in the assembly of a number, or of a member by its token in the type of one.</summary>
        private static nint Resolve(nint of, int token)
        {
            if (At(of) is Assembly assembly) return Number(assembly.ManifestModule.ResolveType(token));
            var type = (Type)At(of)!;
            var handles = type.Module.ModuleHandle;
            return Number(token >> 24 == 4 ? FieldInfo.GetFieldFromHandle(handles.GetRuntimeFieldHandleFromMetadataToken(token), type.TypeHandle)
                : MethodBase.GetMethodFromHandle(handles.GetRuntimeMethodHandleFromMetadataToken(token), type.TypeHandle));
        }

        /// <summary>The assembly a type is in, with its token there; -2 for an instance of a generic type, and -3 for an array, with its dimensions.</summary>
        private static nint Place(nint number, int* token)
        {
            var type = (Type)At(number)!;
            *token = !type.IsArray ? type.MetadataToken : type.IsSZArray ? 0 : type.GetArrayRank();
            return type.IsArray ? -3 : type.IsConstructedGenericType ? -2 : Number(type.Assembly);
        }

        private static int Invoke(nint member, ValueForm* arguments, int count, ValueForm* result)
        {
            Write(s_calls.GetOrAdd(At(member)!, static (object member) => CallOf(member))(Values(arguments, count)), result);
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

        private static object?[] Values(ValueForm* forms, long count)
        {
            var values = count == 0 ? [] : new object?[count];
            for (int i = 0; i < values.Length; i++) values[i] = Read(forms + i);
            return values;
        }

        /// <summary>A value of FerroUI: what a resource can be, and the forms of managed_markup.rs.</summary>
        private static object? Read(ValueForm* form) => form->What switch
        {
            13 or 14 => At((nint)form->Value),
            15 => RuntimeHelpers.Box(ref *(byte*)&form->Value, ((Type)At((nint)form->Fourth)!).TypeHandle),
            16 when form->Fourth != 0 => new System.Collections.ArrayList(Values((ValueForm*)form->Value, form->Length)).ToArray((Type)At((nint)form->Fourth)!),
            16 => Values((ValueForm*)form->Value, form->Length),
            _ => Controls.NativeResources.Read(form),
        };

        /// <summary>A value for FerroUI, which frees the handle of an object.</summary>
        private static void Write(object? value, ValueForm* form)
        {
            if (value is null or bool or int) Controls.NativeResources.Write(null, value, form);
            else if (value is MemberInfo) *form = new() { What = 14, Kind = value is Type ? 1 : 0, Value = (ulong)Number(value) };
            else *form = new() { What = 13, Value = (ulong)GCHandle.ToIntPtr(GCHandle.Alloc(value)), Fourth = (ulong)Number(value.GetType()) };
        }

        private static readonly bool s_hasMetadata = typeof(object).Assembly.TryGetRawMetadata(out _, out _);

        /// <summary>Has FerroUI build content, or the documents <paramref name="texts"/> has, or, with none of both, set up an object from the document of its class, and
        /// throws what it, or .NET meanwhile, could not do.</summary>
        internal static object? Build(FerroOwned? content, string? texts, params ReadOnlySpan<object?> given)
        {
            // First, and here: the linker leaves the loader out of a program with the library in it.
            if (FerroNative.IsLinked || !s_hasMetadata) throw new XamlLoadException("A program that is compiled ahead of time has no metadata to load a document with: compile its documents with it (docs/dotnet-build-configuration.md).");
            var forms = stackalloc ValueForm[given.Length + 1];
            for (int i = 0; i < given.Length; i++) Write(given[i], forms + i);
            var built = forms + given.Length;
            int status = FerroImports.MarkupBuild(content?.Handle ?? 0, texts, forms, given.Length, built);
            GC.KeepAlive(content);
            var value = Read(built);
            if (built->What == 13) GCHandle.FromIntPtr((nint)built->Value).Free();
            if (status < 0) ExceptionDispatchInfo.Throw(value as Exception ?? new XamlLoadException());
            return value;
        }
    }

    /// <summary>Content FerroUI builds when somebody asks for it, by its handle: that of a template or of a resource, with what is around it, or a document
    /// in place of the compiled one of a class, whose object it sets up.</summary>
    internal sealed class MarkupContent(long content)
    {
        private readonly FerroOwned _content = new((ulong)content);
        public object Build(IServiceProvider services) => MarkupHost.Build(_content, null, services, null)!;
        public void Populate(object target) => MarkupHost.Build(_content, null, null, target);
    }

    /// <summary>A method as a compiled path calls it, with the values it always gets after or before those of the path.</summary>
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

    /// <summary>The property of a document that is loaded at run time has its methods where that of compiled code has pointers to functions.</summary>
    internal sealed partial class FunctionPointerPropertyInfo
    {
        private readonly MarkupMember? _get, _set;

        public FunctionPointerPropertyInfo(string name, MarkupMember? get, MarkupMember? set, Type type)
            => (Name, _get, _set, PropertyType, _helperType) = (name, get, set, type, type);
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
