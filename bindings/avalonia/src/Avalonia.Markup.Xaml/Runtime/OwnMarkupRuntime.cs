#nullable enable
using System.Diagnostics.CodeAnalysis;
using System.IO;
using System.Reflection.Metadata;
using System.Text;
using System.Threading;
using System.Xml;
using Avalonia.Markup.Xaml.XamlIl.Runtime;
using Avalonia.Platform.Internal;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml
{
    /// <summary>Documents without a compiled form. FerroUI reads the one of a class (<c>x:Class</c>) once for each thread, when an object asks for it, and sets
    /// up every object of the class from what it keeps.</summary>
    internal static unsafe class OwnMarkup
    {
        internal const string LoadsMarkupSwitch = "FerroUI.Avalonia.LoadsMarkup";

        /// <summary>Whether <see cref="AvaloniaXamlLoader"/> loads them. A trimmed program without any has the switch off, and then no loader (<c>FerroUILoadsMarkup</c>).</summary>
        [FeatureSwitchDefinition(LoadsMarkupSwitch)]
        public static bool LoadsMarkup => !AppContext.TryGetSwitch(LoadsMarkupSwitch, out bool loads) || loads;

        private static readonly ConditionalWeakTable<Assembly, (string Path, IAssetDescriptor Text, Lazy<string?> Class)[]> s_documents = new();
        private static readonly ConditionalWeakTable<object, StrongBox<int>> s_loads = new();
        [ThreadStatic] private static Dictionary<Type, Lazy<MarkupContent>[]>? s_contents;
        [ThreadStatic] private static (Type? Of, MarkupContent? By) s_next;

        /// <summary>Sets up an object from the document of its class. Where a class it derives from has one as well, that one's constructor asks first. False: there is none.</summary>
        public static bool Load(IServiceProvider? services, object root)
        {
            if (FerroNative.IsLinked) throw NoMetadata();
            var (type, all) = (root.GetType(), Contents(root.GetType()));
            if (all.Length == 0) return false;
            int at = all.Length == 1 ? 0 : Math.Min(s_loads.GetOrCreateValue(root).Value++, all.Length - 1);
            MarkupContent? given = null;
            if (at == all.Length - 1 && s_next.Of == type) (given, s_next) = (s_next.By, default);
            (given ?? all[at].Value).Populate(root, XamlIlRuntimeHelpers.CreateRootServiceProviderV3(services));
            return true;
        }

        /// <summary>Makes the object of a class with a document, for which FerroUI has <paramref name="content"/> in its place: the constructor gets that when it asks
        /// for the document, and the object when it did not ask. Null: the class has no document.</summary>
        internal static object? Make(Type type, MarkupContent content, IServiceProvider services)
        {
            if (Contents(type).Length == Contents(type.BaseType).Length) return null;
            var before = s_next;
            s_next = (type, content);
            try
            {
                var made = Activator.CreateInstance(type, BindingFlags.Public | BindingFlags.Instance | BindingFlags.DoNotWrapExceptions, null, type.GetConstructor([]) == null ? [services] : [], null)!;
                if (s_next.Of != null) content.Populate(made);
                return made;
            }
            finally { s_next = before; }
        }

        /// <summary>The documents of the classes a class derives from, and its own after them.</summary>
        private static Lazy<MarkupContent>[] Contents(Type? type)
        {
            if (type == null) return [];
            if ((s_contents ??= []).TryGetValue(type, out var all)) return all;
            var documents = s_documents.GetValue(type.Assembly, Documents);
            // Most are in a file with the name of the class: the others are not opened then.
            var own = documents.Where(one => Path.GetFileNameWithoutExtension(one.Path) == type.Name).Concat(documents).FirstOrDefault(one => one.Class.Value == type.FullName);
            all = Contents(type.BaseType);
            return s_contents[type] = own.Text == null ? all : [.. all, new(() => Read(type, own.Path, own.Text), LazyThreadSafetyMode.PublicationOnly)];
        }

        private static (string, IAssetDescriptor, Lazy<string?>)[] Documents(Assembly assembly) => assembly.IsDynamic ? [] :
            [.. new AssemblyDescriptor(assembly).AvaloniaResources!.Where(static one => one.Key.EndsWith("xaml", StringComparison.OrdinalIgnoreCase)).Select(static one => (one.Key, one.Value, new Lazy<string?>(() =>
            {
                using var reader = XmlReader.Create(one.Value.GetStream());
                reader.MoveToContent();
                return reader.GetAttribute("Class", "http://schemas.microsoft.com/winfx/2006/xaml");
            })))];

        /// <summary>Has FerroUI read a document for objects of a class: a type in the place of the object is that.</summary>
        private static MarkupContent Read(Type type, string path, IAssetDescriptor text)
        {
            using var stream = text.GetStream();
            var document = new RuntimeXamlLoaderDocument(new Uri($"avares://{type.Assembly.GetName().Name}{path}"), type, stream);
            return (MarkupContent)Load(document, new RuntimeXamlLoaderConfiguration { LocalAssembly = type.Assembly });
        }

        internal static object Load(RuntimeXamlLoaderDocument document, RuntimeXamlLoaderConfiguration configuration) => LoadGroup([document], configuration)[0];

        /// <summary>Loads documents, which may include each other. U+001F, which no document can have, is between the texts.</summary>
        internal static IReadOnlyList<object> LoadGroup(IReadOnlyCollection<RuntimeXamlLoaderDocument> documents, RuntimeXamlLoaderConfiguration configuration)
        {
            // First, and here: the linker leaves the loader out of a program with the library in it.
            if (FerroNative.IsLinked || !typeof(object).Assembly.TryGetRawMetadata(out _, out _)) throw NoMetadata();
            if (documents.Count == 0) return [];
            StringBuilder texts = new(configuration.LocalAssembly?.GetName().Name);
            List<object?> given = [configuration.DiagnosticHandler, configuration.UseCompiledBindingsByDefault, configuration.DesignMode, configuration.CreateSourceInfo];
            foreach (var document in documents)
            {
                using var reader = new StreamReader(document.XamlStream);
                texts.Append('\u001f').Append(reader.ReadToEnd()).Append('\u001f').Append(document.Document).Append('\u001f').Append(document.BaseUri);
                given.AddRange(XamlIlRuntimeHelpers.CreateRootServiceProviderV3(document.ServiceProvider), document.RootInstance);
            }
            return (object[])MarkupHost.Build(null, texts.ToString(), [.. given])!;
        }

        private static XamlLoadException NoMetadata() => new("A program that is compiled ahead of time has no metadata to load a document with: compile its documents with it (docs/avalonia-build-configuration.md).");
    }
}
