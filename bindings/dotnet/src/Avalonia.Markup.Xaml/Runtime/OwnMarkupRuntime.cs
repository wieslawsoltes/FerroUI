#nullable enable
using System.Diagnostics.CodeAnalysis;
using System.IO;
using System.Text;
using Avalonia.Markup.Xaml.XamlIl.Runtime;

namespace Avalonia.Markup.Xaml
{
    /// <summary>Documents without a compiled form. FerroUI finds the one of a class (<c>x:Class</c>), reads it once for each thread, when an object asks for it, and
    /// sets up every object of the class from what it keeps.</summary>
    internal static class OwnMarkup
    {
        internal const string LoadsMarkupSwitch = "FerroUI.Avalonia.LoadsMarkup";

        /// <summary>Whether <see cref="AvaloniaXamlLoader"/> loads them. A trimmed program without any has the switch off, and then no loader (<c>FerroUILoadsMarkup</c>).</summary>
        [FeatureSwitchDefinition(LoadsMarkupSwitch)]
        public static bool LoadsMarkup => !AppContext.TryGetSwitch(LoadsMarkupSwitch, out bool loads) || loads;

        private static readonly ConditionalWeakTable<object, StrongBox<int>> s_asked = new();

        /// <summary>Sets up an object from the document of its class. False: there is none.</summary>
        public static bool Load(IServiceProvider? services, object root) => MarkupHost.Build(null, null, XamlIlRuntimeHelpers.CreateRootServiceProviderV3(services), root) is true;

        /// <summary>How often an object asked for a document before: where a class it derives from has one as well, the constructor of that asks first.</summary>
        internal static int Asked(object root) => s_asked.GetOrCreateValue(root).Value++;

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
            return (object[])MarkupHost.Build(null, texts.ToString(), [.. given])!;
        }
    }
}
