#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Xml;
using System.Xml.Linq;
using Avalonia.Controls;
using Avalonia.Controls.Primitives;
using Avalonia.Controls.Templates;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Interactivity;
using Avalonia.Markup.Xaml.Converters;
using Avalonia.Markup.Xaml.Diagnostics;
using Avalonia.Markup.Xaml.MarkupExtensions;
using Avalonia.Markup.Xaml.Styling;
using Avalonia.Markup.Xaml.Templates;
using Avalonia.Markup.Xaml.XamlIl.Runtime;
using Avalonia.Media;
using Avalonia.Metadata;
using Avalonia.Platform;
using Avalonia.Styling;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Markup.Xaml
{
    public static partial class AvaloniaXamlLoader
    {
        public static void Load(object obj) => Load(null, obj);

        public static void Load(IServiceProvider? sp, object obj)
        {
            if (obj is null) throw new ArgumentNullException(nameof(obj));
            var t = obj.GetType();
            var asm = t.Assembly;
            var xaml = FindEmbeddedXaml(asm, t);
            if (xaml != null)
            {
                FerroXamlEngine.Populate(xaml, obj, sp, baseUri: new Uri($"avares://{asm.GetName().Name}/"));
            }
        }

        public static object Load(Uri uri, Uri? baseUri = null) => Load(null, uri, baseUri);

        public static object Load(IServiceProvider? sp, Uri uri, Uri? baseUri = null)
        {
            ArgumentNullException.ThrowIfNull(uri);
            if (AssetLoader.GetAssembly(uri, baseUri)?.GetType("CompiledAvaloniaXaml.!XamlLoader") is { } compiled)
            {
                var address = (uri.IsAbsoluteUri || baseUri == null ? uri : new Uri(baseUri, uri)).ToString();
                var built = compiled.GetMethod("TryLoad", new[] { typeof(IServiceProvider), typeof(string) })?.Invoke(null, new object?[] { sp, address });
                if (built != null) return built;
            }
            if (!AssetLoader.Exists(uri, baseUri)) throw new XamlLoadException($"No precompiled XAML found for {uri} (baseUri: {baseUri}), make sure to specify x:Class and include your XAML file as AvaloniaResource");
            using var stream = AssetLoader.Open(uri, baseUri);
            using var reader = new StreamReader(stream);
            var xaml = reader.ReadToEnd();
            return FerroXamlEngine.Parse(xaml, sp, uri.IsAbsoluteUri ? uri : baseUri)
                ?? throw new InvalidOperationException($"Failed to parse XAML from '{uri}'.");
        }

        private static string? FindEmbeddedXaml(Assembly asm, Type type)
        {
            var names = asm.GetManifestResourceNames();
            var simple = type.Name;
            var dotted = type.FullName ?? simple;

            string? match = names.FirstOrDefault(n =>
                n.EndsWith($".{simple}.axaml", StringComparison.OrdinalIgnoreCase)
                || n.EndsWith($".{simple}.xaml", StringComparison.OrdinalIgnoreCase)
                || n.EndsWith($"/{simple}.axaml", StringComparison.OrdinalIgnoreCase)
                || n.EndsWith($"/{simple}.xaml", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, $"{dotted}.axaml", StringComparison.OrdinalIgnoreCase)
                || string.Equals(n, $"{dotted}.xaml", StringComparison.OrdinalIgnoreCase));

            if (match != null)
            {
                using var s = asm.GetManifestResourceStream(match);
                if (s != null)
                {
                    using var sr = new StreamReader(s);
                    return sr.ReadToEnd();
                }
            }

            var relPaths = new[]
            {
                Path.Combine(AppContext.BaseDirectory, simple + ".axaml"),
                Path.Combine(AppContext.BaseDirectory, simple + ".xaml"),
                Path.Combine(AppContext.BaseDirectory, "Views", simple + ".axaml"),
                Path.Combine(AppContext.BaseDirectory, "Views", simple + ".xaml"),
                Path.Combine(AppContext.BaseDirectory, "Pages", simple + ".axaml"),
                Path.Combine(AppContext.BaseDirectory, "Pages", simple + ".xaml"),
            };
            foreach (var p in relPaths)
            {
                if (File.Exists(p)) return File.ReadAllText(p);
            }
            return null;
        }

        internal interface IRuntimeXamlLoader
        {
            object Load(RuntimeXamlLoaderDocument document, RuntimeXamlLoaderConfiguration configuration);
        }
    }

    public partial class RuntimeXamlLoaderDocument
    {
        private readonly Stream? _stream;
        private readonly string? _xaml;

        public RuntimeXamlLoaderDocument(string xaml) : this(null, null, xaml) { }
        public RuntimeXamlLoaderDocument(Stream stream) : this(null, null, stream) { }
        public RuntimeXamlLoaderDocument(Uri? baseUri, string xaml) : this(baseUri, null, xaml) { }
        public RuntimeXamlLoaderDocument(object? rootInstance, string xaml) : this(null, rootInstance, xaml) { }
        public RuntimeXamlLoaderDocument(Uri? baseUri, Stream stream) : this(baseUri, null, stream) { }
        public RuntimeXamlLoaderDocument(object? rootInstance, Stream stream) : this(null, rootInstance, stream) { }

        public RuntimeXamlLoaderDocument(Uri? baseUri, object? rootInstance, string xaml)
        {
            BaseUri = baseUri;
            RootInstance = rootInstance;
            _xaml = xaml;
        }

        public RuntimeXamlLoaderDocument(Uri? baseUri, object? rootInstance, Stream stream)
        {
            BaseUri = baseUri;
            RootInstance = rootInstance;
            _stream = stream;
        }

        protected internal RuntimeXamlLoaderDocument() { }

        public Uri? BaseUri { get; set; }
        public string? Document { get; set; }
        public object? RootInstance { get; set; }
        public IServiceProvider? ServiceProvider { get; set; }
        public Stream XamlStream => _stream ?? new MemoryStream(System.Text.Encoding.UTF8.GetBytes(_xaml ?? string.Empty));

        internal string ReadXamlText()
        {
            if (_xaml != null) return _xaml;
            if (_stream != null)
            {
                if (_stream.CanSeek) _stream.Position = 0;
                using var sr = new StreamReader(_stream, System.Text.Encoding.UTF8, detectEncodingFromByteOrderMarks: true, leaveOpen: true);
                return sr.ReadToEnd();
            }
            return string.Empty;
        }
    }

    public static partial class AvaloniaRuntimeXamlLoader
    {
        public static object Load(RuntimeXamlLoaderDocument document, RuntimeXamlLoaderConfiguration? configuration = null)
        {
            if (document is null) throw new ArgumentNullException(nameof(document));
            var xaml = document.ReadXamlText();
            var cfg = configuration ?? new RuntimeXamlLoaderConfiguration();
            if (document.RootInstance != null)
            {
                FerroXamlEngine.Populate(xaml, document.RootInstance, document.ServiceProvider, document.BaseUri, cfg.LocalAssembly, cfg, document.Document);
                return document.RootInstance;
            }
            return FerroXamlEngine.Parse(xaml, document.ServiceProvider, document.BaseUri, cfg.LocalAssembly, cfg, document.Document)
                ?? throw new XmlException("Failed to parse runtime XAML.");
        }

        public static object Load(string xaml, Assembly? localAssembly = null, object? rootInstance = null, Uri? uri = null, bool designMode = false)
        {
            var cfg = new RuntimeXamlLoaderConfiguration { LocalAssembly = localAssembly, DesignMode = designMode };
            if (rootInstance != null)
            {
                FerroXamlEngine.Populate(xaml, rootInstance, null, uri, localAssembly, cfg);
                return rootInstance;
            }
            return FerroXamlEngine.Parse(xaml, null, uri, localAssembly, cfg)
                ?? throw new XmlException("Failed to parse runtime XAML.");
        }

        public static T Parse<T>(string xaml, Assembly? localAssembly = null)
            => (T)Load(xaml, localAssembly);

        public static object Parse(string xaml, Assembly? localAssembly = null)
            => Load(xaml, localAssembly);
    }

    internal static class FerroXamlEngine
    {
        private static readonly XNamespace XamlNs = "http://schemas.microsoft.com/winfx/2006/xaml";
        private static readonly XNamespace McNs = "http://schemas.openxmlformats.org/markup-compatibility/2006";
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<string, Type?> s_typeCache = new(StringComparer.Ordinal);

        private sealed class ParseContext
        {
            public object? RootOwner;
            public NameScope Scope = new();
            public Uri? BaseUri;
            public Assembly? LocalAsm;
            public bool CreateSourceInfo;
            public string? DocumentPath;
            public Type? DataType;
            public Type? SetterTargetType;
            public Type? TemplateTargetType;
            public bool CompileBindings;
            public StyledElement? Anchor;
            public List<object> ParentStack = new();
            public HashSet<string> IgnorableNamespaces = new(StringComparer.Ordinal);

            public ParseContext CloneForChild(Type? dataTypeOverride = null, bool? compileBindingsOverride = null, StyledElement? anchorOverride = null)
                => new()
                {
                    RootOwner = RootOwner,
                    Scope = Scope,
                    BaseUri = BaseUri,
                    LocalAsm = LocalAsm,
                    CreateSourceInfo = CreateSourceInfo,
                    DocumentPath = DocumentPath,
                    DataType = dataTypeOverride ?? DataType,
                    SetterTargetType = SetterTargetType,
                    TemplateTargetType = TemplateTargetType,
                    CompileBindings = compileBindingsOverride ?? CompileBindings,
                    Anchor = anchorOverride ?? Anchor,
                    ParentStack = new List<object>(ParentStack),
                    IgnorableNamespaces = new HashSet<string>(IgnorableNamespaces, StringComparer.Ordinal),
                };
        }

        private sealed class XamlServiceProvider(
            ParseContext ctx,
            XElement ctxEl,
            object? targetObject,
            object? targetProperty) : IServiceProvider, IProvideValueTarget, IRootObjectProvider, IUriContext, IXamlTypeResolver, IAvaloniaXamlIlParentStackProvider, ISetterTargetTypeProvider
        {
            public object? TargetObject => targetObject;
            public object? TargetProperty => targetProperty;
            public object? RootObject => ctx.RootOwner;
            public object? IntermediateRootObject => ctx.RootOwner;
            public Uri? BaseUri { get => ctx.BaseUri; set => ctx.BaseUri = value; }
            public Type? SetterTargetType => ctx.SetterTargetType;
            public IEnumerable<object> Parents
            {
                get
                {
                    for (int i = ctx.ParentStack.Count - 1; i >= 0; i--)
                        yield return ctx.ParentStack[i];
                }
            }

            public Type Resolve(string qualifiedTypeName)
                => ResolveTypeName(qualifiedTypeName, ctxEl, ctx.LocalAsm)
                    ?? throw new XamlLoadException($"Could not resolve type '{qualifiedTypeName}'.");

            public object? GetService(Type serviceType)
            {
                if (serviceType == typeof(IProvideValueTarget)) return this;
                if (serviceType == typeof(IRootObjectProvider)) return this;
                if (serviceType == typeof(IUriContext)) return this;
                if (serviceType == typeof(IXamlTypeResolver)) return this;
                if (serviceType == typeof(IAvaloniaXamlIlParentStackProvider)) return this;
                if (serviceType == typeof(ISetterTargetTypeProvider)) return this;
                if (serviceType == typeof(INameScope)) return ctx.Scope;
                return null;
            }
        }

        public static object? Parse(
            string xaml,
            IServiceProvider? sp = null,
            Uri? baseUri = null,
            Assembly? localAsm = null,
            RuntimeXamlLoaderConfiguration? config = null,
            string? documentPath = null)
        {
            var doc = XDocument.Parse(xaml, LoadOptions.PreserveWhitespace | LoadOptions.SetLineInfo);
            if (doc.Root == null) return null;

            IDisposable? ringBatch = FerroNative.IsAvailable ? FerroSharedRing.GetOrInit().BeginBatch() : null;
            try
            {
                var ctx = new ParseContext
                {
                    Scope = new NameScope(),
                    BaseUri = baseUri,
                    LocalAsm = localAsm ?? config?.LocalAssembly,
                    CreateSourceInfo = config?.CreateSourceInfo ?? false,
                    DocumentPath = documentPath ?? baseUri?.OriginalString,
                    CompileBindings = config?.UseCompiledBindingsByDefault ?? false,
                };
                var result = MaterializeElement(doc.Root, rootInstance: null, ctx, targetTypeHint: null);
                if (result is StyledElement rse && NameScope.GetNameScope(rse) == null)
                    NameScope.SetNameScope(rse, ctx.Scope);
                ctx.Scope.Complete();
                return result;
            }
            finally
            {
                ringBatch?.Dispose();
            }
        }

        public static void Populate(
            string xaml,
            object target,
            IServiceProvider? sp = null,
            Uri? baseUri = null,
            Assembly? localAsm = null,
            RuntimeXamlLoaderConfiguration? config = null,
            string? documentPath = null)
        {
            var doc = XDocument.Parse(xaml, LoadOptions.PreserveWhitespace | LoadOptions.SetLineInfo);
            if (doc.Root == null) return;

            IDisposable? ringBatch = FerroNative.IsAvailable ? FerroSharedRing.GetOrInit().BeginBatch() : null;
            try
            {
                var ctx = new ParseContext
                {
                    RootOwner = target,
                    Scope = new NameScope(),
                    BaseUri = baseUri,
                    LocalAsm = localAsm ?? config?.LocalAssembly ?? target.GetType().Assembly,
                    CreateSourceInfo = config?.CreateSourceInfo ?? false,
                    DocumentPath = documentPath ?? baseUri?.OriginalString,
                    CompileBindings = config?.UseCompiledBindingsByDefault ?? false,
                };
                if (target is StyledElement se)
                    NameScope.SetNameScope(se, ctx.Scope);
                MaterializeElement(doc.Root, target, ctx, targetTypeHint: null);
                ctx.Scope.Complete();
            }
            finally
            {
                ringBatch?.Dispose();
            }
        }

        private static XamlSourceInfo CreateSourceInfo(XObject xobj, ParseContext ctx)
        {
            var li = (IXmlLineInfo)xobj;
            int line = li.HasLineInfo() ? li.LineNumber : 0;
            int col = li.HasLineInfo() ? li.LinePosition : 0;
            return new XamlSourceInfo(line, col, ctx.DocumentPath);
        }

        private static bool IsIgnorable(XName name, ParseContext ctx)
        {
            var ns = name.NamespaceName;
            if (string.IsNullOrEmpty(ns)) return false;
            if (ns == McNs.NamespaceName) return true;
            if (ns.Contains("schemas.openxmlformats.org", StringComparison.Ordinal)
                || ns.Contains("expression/blend", StringComparison.Ordinal))
                return true;
            return ctx.IgnorableNamespaces.Contains(ns);
        }

        private static void CollectIgnorableNamespaces(XElement el, ParseContext ctx)
        {
            var ign = el.Attribute(McNs + "Ignorable");
            if (ign == null) return;
            foreach (var prefix in ign.Value.Split(' ', StringSplitOptions.RemoveEmptyEntries))
            {
                var ns = el.GetNamespaceOfPrefix(prefix);
                if (ns != null)
                    ctx.IgnorableNamespaces.Add(ns.NamespaceName);
            }
        }

        private static object? MaterializeElement(XElement el, object? rootInstance, ParseContext parentCtx, Type? targetTypeHint, Action<object>? attachToParent = null)
        {
            var ctx = parentCtx.CloneForChild();
            CollectIgnorableNamespaces(el, ctx);

            if (IsIgnorable(el.Name, ctx))
                return null;

            // Handle XAML intrinsics (x:String, x:Int32, x:Double, x:Boolean, x:Decimal, x:Null, x:Type, x:Static)
            if (el.Name.Namespace == XamlNs)
            {
                var intrinsic = TryMaterializeXamlIntrinsic(el, ctx);
                if (intrinsic.Handled) return intrinsic.Value;
            }

            // Read x:DataType, x:SetterTargetType, x:CompileBindings early so child bindings/setters see them
            var dataTypeAttr = el.Attribute(XamlNs + "DataType");
            if (dataTypeAttr != null)
                ctx.DataType = ResolveTypeName(dataTypeAttr.Value.Trim(), el, ctx.LocalAsm);
            var setterTargetAttr = el.Attribute(XamlNs + "SetterTargetType");
            if (setterTargetAttr != null)
            {
                var stVal = EvaluateValue(setterTargetAttr.Value, typeof(Type), el, el, ctx) as Type
                    ?? ResolveTypeName(setterTargetAttr.Value.Trim(), el, ctx.LocalAsm);
                if (stVal != null) ctx.SetterTargetType = stVal;
            }
            var compileAttr = el.Attribute(XamlNs + "CompileBindings");
            if (compileAttr != null && bool.TryParse(compileAttr.Value.Trim(), out var cbVal))
                ctx.CompileBindings = cbVal;

            object? instance = rootInstance;
            Type? resolvedType = instance?.GetType();
            if (instance == null)
            {
                var typeArgsAttr = el.Attribute(XamlNs + "TypeArguments");
                resolvedType = ResolveElementType(el, ctx.LocalAsm, typeArgsAttr?.Value);
                if (resolvedType == null)
                    throw new XmlException($"Unable to resolve XAML type '{el.Name}'.");

                // Special lazy evaluation for options markup extensions used in element syntax
                if (IsOptionsMarkupExtensionType(resolvedType))
                    return EvaluateOptionsMarkupElement(resolvedType, el, ctx, targetTypeHint);

                // Parse primitive / value-type / Color / Thickness / Uri text-content elements directly (e.g. <sys:Double>10</sys:Double>, <Color>Black</Color>)
                if (!el.HasElements && !string.IsNullOrEmpty(el.Value)
                    && (resolvedType.IsValueType || resolvedType == typeof(string) || resolvedType == typeof(Uri))
                    && el.Attributes().All(a => a.IsNamespaceDeclaration || a.Name.Namespace == XamlNs))
                {
                    var converted = ConvertValue(el.Value.Trim(), resolvedType, el, ctx);
                    if (converted != null && resolvedType.IsInstanceOfType(converted))
                    {
                        if (ctx.CreateSourceInfo && !resolvedType.IsValueType && resolvedType != typeof(string))
                            XamlSourceInfo.SetXamlSourceInfo(converted, CreateSourceInfo(el, ctx));
                        return converted;
                    }
                }

                instance = CreateInstance(resolvedType, ctx.BaseUri, el, ctx);
                if (ctx.RootOwner == null) ctx.RootOwner = instance;
                if (instance is StyledElement se && NameScope.GetNameScope(se) == null)
                    NameScope.SetNameScope(se, ctx.Scope);
            }

            if (instance == null) return null;

            if (ctx.CreateSourceInfo && !instance.GetType().IsValueType)
                XamlSourceInfo.SetXamlSourceInfo(instance, CreateSourceInfo(el, ctx));

            if (instance is ISupportInitialize init)
                init.BeginInit();

            // Attach child controls to parent BEFORE setting properties (matches Avalonia XamlX initialization order)
            if (attachToParent != null)
                attachToParent(instance);

            // Assign x:DataType to CLR DataType property when present (DataTemplate, TreeDataTemplate, etc.)
            if (dataTypeAttr != null && ctx.DataType != null)
            {
                var dtProp = instance.GetType().GetProperty("DataType", BindingFlags.Public | BindingFlags.Instance);
                if (dtProp != null && dtProp.CanWrite && dtProp.PropertyType == typeof(Type))
                    dtProp.SetValue(instance, ctx.DataType);
            }

            if (instance is StyledElement anchorSe)
                ctx.Anchor = anchorSe;

            ctx.ParentStack.Add(instance);

            // Check if this is a deferred template element (built-in templates OR custom [TemplateContent] property)
            var templateContentProp = instance.GetType().GetProperties(BindingFlags.Public | BindingFlags.Instance)
                .FirstOrDefault(p => p.GetCustomAttribute<TemplateContentAttribute>() != null);
            bool isTemplateObj = templateContentProp != null
                || instance is DataTemplate or TreeDataTemplate or ControlTemplate or ItemsPanelTemplate or Template;

            // 1. Apply XML attributes (process TargetType/Selector/Name before Property before Value)
            var orderedAttrs = el.Attributes()
                .OrderBy(a => a.Name.LocalName switch
                {
                    "TargetType" or "Selector" or "Name" => 0,
                    "Property" => 1,
                    "Value" => 2,
                    _ => 1,
                });

            foreach (var attr in orderedAttrs)
            {
                if (attr.IsNamespaceDeclaration) continue;
                if (IsIgnorable(attr.Name, ctx)) continue;

                if (attr.Name.Namespace == XamlNs)
                {
                    switch (attr.Name.LocalName)
                    {
                        case "Name":
                            ctx.Scope.Register(attr.Value, instance);
                            if (instance is StyledElement se) se.Name = attr.Value;
                            WireNameField(ctx.RootOwner, attr.Value, instance);
                            break;
                        case "Class":
                        case "Key":
                        case "DataType":
                        case "SetterTargetType":
                        case "CompileBindings":
                        case "Shared":
                        case "TypeArguments":
                            break;
                    }
                    continue;
                }

                if (attr.Name.LocalName == "Name" && instance is StyledElement namedSe)
                {
                    namedSe.Name = attr.Value;
                    ctx.Scope.Register(attr.Value, instance);
                    WireNameField(ctx.RootOwner, attr.Value, instance);
                    continue;
                }

                ApplyAttribute(instance, attr, el, ctx);
            }

            // 2. Apply child elements & text content
            var contentChildren = new List<object>();
            var deferredTemplateElements = new List<XElement>();
            bool attachedDirectChild = false;

            foreach (var node in el.Nodes())
            {
                if (node is XElement childEl)
                {
                    if (IsIgnorable(childEl.Name, ctx)) continue;

                    var localName = childEl.Name.LocalName;
                    int dot = localName.IndexOf('.');
                    if (dot > 0)
                    {
                        var ownerName = localName[..dot];
                        var propName = localName[(dot + 1)..];
                        ApplyPropertyElement(instance, ownerName, propName, childEl, ctx);
                    }
                    else if (isTemplateObj)
                    {
                        deferredTemplateElements.Add(childEl);
                    }
                    else
                    {
                        var keyAttr = childEl.Attribute(XamlNs + "Key");
                        var sharedAttr = childEl.Attribute(XamlNs + "Shared");
                        bool isNotShared = sharedAttr != null && string.Equals(sharedAttr.Value.Trim(), "false", StringComparison.OrdinalIgnoreCase);

                        if (instance is ResourceDictionary rd && keyAttr != null && isNotShared)
                        {
                            var snapCtx = ctx.CloneForChild();
                            var capturedEl = childEl;
                            var keyObj = EvaluateResourceKey(keyAttr.Value, childEl, ctx);
                            rd.AddNotSharedDeferred(keyObj, new FerroDeferredContent(_ => MaterializeElement(capturedEl, null, snapCtx, null)));
                            if (ctx.CreateSourceInfo)
                                XamlSourceInfo.SetXamlSourceInfo(rd, keyObj, CreateSourceInfo(childEl, ctx));
                            continue;
                        }

                        Action<object>? earlyAttach = null;
                        bool earlyAttached = false;
                        if (keyAttr == null)
                        {
                            if (instance is ContentControl parentCc && !attachedDirectChild)
                            {
                                earlyAttach = c =>
                                {
                                    if (c is Control && c is not MarkupExtension)
                                    {
                                        parentCc.Content = c;
                                        earlyAttached = true;
                                        attachedDirectChild = true;
                                    }
                                };
                            }
                            else if (instance is Decorator parentDec && !attachedDirectChild)
                            {
                                earlyAttach = c =>
                                {
                                    if (c is Control ctrl && c is not MarkupExtension)
                                    {
                                        parentDec.Child = ctrl;
                                        earlyAttached = true;
                                        attachedDirectChild = true;
                                    }
                                };
                            }
                            else if (instance is Panel parentPanel)
                            {
                                earlyAttach = c =>
                                {
                                    if (c is Control ctrl && c is not MarkupExtension)
                                    {
                                        parentPanel.Children.Add(ctrl);
                                        earlyAttached = true;
                                    }
                                };
                            }
                        }

                        var childObj = MaterializeElement(childEl, null, ctx, targetTypeHint: null, attachToParent: earlyAttach);
                        if (childObj != null && !earlyAttached)
                        {
                            if (keyAttr != null)
                            {
                                var keyObj = EvaluateResourceKey(keyAttr.Value, childEl, ctx);
                                if (instance is IResourceDictionary rdict)
                                {
                                    rdict[keyObj] = childObj;
                                    if (ctx.CreateSourceInfo)
                                        XamlSourceInfo.SetXamlSourceInfo(rdict, keyObj, CreateSourceInfo(childEl, ctx));
                                }
                                else if (instance is IDictionary dict)
                                {
                                    dict[keyObj] = childObj;
                                }
                            }
                            else
                            {
                                contentChildren.Add(childObj);
                            }
                        }
                    }
                }
                else if (node is XText xt && !string.IsNullOrWhiteSpace(xt.Value))
                {
                    contentChildren.Add(xt.Value.Trim());
                }
            }

            if (isTemplateObj && deferredTemplateElements.Count > 0)
            {
                var templateChildEl = deferredTemplateElements[0];
                var snapCtx = ctx.CloneForChild();
                var tplAttr = templateContentProp?.GetCustomAttribute<TemplateContentAttribute>();
                var declaredResultType = tplAttr?.TemplateResultType;
                Func<IServiceProvider?, object?> factory = sp =>
                {
                    var buildCtx = snapCtx.CloneForChild();
                    buildCtx.Scope = sp?.GetService(typeof(INameScope)) as NameScope ?? new NameScope();
                    var built = MaterializeElement(templateChildEl, null, buildCtx, null);
                    buildCtx.Scope.Complete();
                    if (built != null)
                    {
                        var resType = declaredResultType ?? (built is Control ? typeof(Control) : built.GetType());
                        if (resType.IsInstanceOfType(built))
                        {
                            var trType = typeof(TemplateResult<>).MakeGenericType(resType);
                            return Activator.CreateInstance(trType, built, buildCtx.Scope);
                        }
                    }
                    return built;
                };
                var contentProp = templateContentProp ?? instance.GetType().GetProperty("Content", BindingFlags.Public | BindingFlags.Instance);
                contentProp?.SetValue(instance, new FerroDeferredContent(factory));
            }
            else if (contentChildren.Count > 0)
            {
                AttachContentChildren(instance, contentChildren, el, ctx);
            }

            // Evaluate MarkupExtension element syntax if it wasn't an options extension
            if (instance is MarkupExtension me && rootInstance == null)
            {
                var sp = new XamlServiceProvider(ctx, el, ctx.ParentStack.Count >= 2 ? ctx.ParentStack[^2] : null, null);
                var provided = me.ProvideValue(sp);
                if (ctx.CreateSourceInfo && provided != null)
                    XamlSourceInfo.SetXamlSourceInfo(provided, CreateSourceInfo(el, ctx));
                return provided;
            }

            if (instance is StyleInclude si && si.Source != null)
            {
                var loaded = TryLoadInclude(si.Source, ctx.BaseUri);
                if (loaded is IStyle st) si.LoadedStyle = st;
            }
            else if (instance is ResourceInclude ri && ri.Source != null)
            {
                var loaded = TryLoadInclude(ri.Source, ctx.BaseUri);
                if (loaded is IResourceDictionary rd) ri.LoadedDictionary = rd;
            }

            if (instance is ISupportInitialize init2)
                init2.EndInit();

            return instance;
        }

        private static (bool Handled, object? Value) TryMaterializeXamlIntrinsic(XElement el, ParseContext ctx)
        {
            var text = el.Value;
            return el.Name.LocalName switch
            {
                "String" => (true, text),
                "Int32" => (true, int.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Int64" => (true, long.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Int16" => (true, short.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Byte" => (true, byte.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Single" => (true, float.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Double" => (true, double.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Decimal" => (true, decimal.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Boolean" => (true, bool.Parse(text.Trim())),
                "Char" => (true, text.Length > 0 ? text[0] : '\0'),
                "TimeSpan" => (true, TimeSpan.Parse(text.Trim(), CultureInfo.InvariantCulture)),
                "Uri" => (true, new Uri(text.Trim(), UriKind.RelativeOrAbsolute)),
                "Null" => (true, null),
                "Object" => (true, new object()),
                "Type" => (true, ResolveTypeName(el.Attribute("TypeName")?.Value ?? text.Trim(), el, ctx.LocalAsm)),
                "Static" => (true, ResolveStaticMember(el.Attribute("Member")?.Value ?? text.Trim(), el, ctx.LocalAsm)),
                _ => (false, null),
            };
        }

        private static object EvaluateResourceKey(string rawKey, XElement el, ParseContext ctx)
        {
            var trimmed = rawKey.Trim();
            if (trimmed.StartsWith('{') && trimmed.EndsWith('}'))
            {
                var v = EvaluateValue(trimmed, typeof(object), el, el, ctx);
                if (v != null) return v;
            }
            return rawKey;
        }

        private static object? TryLoadInclude(Uri source, Uri? baseUri)
        {
            try { return AvaloniaXamlLoader.Load(source, baseUri); }
            catch { return null; }
        }

        private static void WireNameField(object? rootOwner, string name, object instance)
        {
            if (rootOwner == null || string.IsNullOrEmpty(name)) return;
            var fi = rootOwner.GetType().GetField(name, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
            if (fi != null && fi.FieldType.IsInstanceOfType(instance))
                fi.SetValue(rootOwner, instance);
        }

        private static void ApplyPropertyElement(object instance, string ownerName, string propName, XElement propEl, ParseContext ctx)
        {
            // Determine target property type for hints (e.g., OptionsMarkupExtension)
            var pi = instance.GetType().GetProperty(propName, BindingFlags.Public | BindingFlags.Instance);
            var attachedProp = pi == null ? FindAttachedProperty(ownerName, propName, propEl, ctx.LocalAsm) : null;
            var targetPropType = pi?.PropertyType ?? attachedProp?.PropertyType;

            var childCtx = ctx;
            if (propName is "Template" or "ItemsPanel")
            {
                childCtx = ctx.CloneForChild();
                childCtx.TemplateTargetType = instance.GetType();
            }

            var items = new List<object?>();
            var keyedItems = new List<(object Key, object? Value, XElement Element, bool NotShared)>();
            bool hasChildElements = false;

            foreach (var child in propEl.Elements())
            {
                if (IsIgnorable(child.Name, childCtx)) continue;
                hasChildElements = true;
                var keyAttr = child.Attribute(XamlNs + "Key");
                var sharedAttr = child.Attribute(XamlNs + "Shared");
                bool isNotShared = sharedAttr != null && string.Equals(sharedAttr.Value.Trim(), "false", StringComparison.OrdinalIgnoreCase);

                if (keyAttr != null)
                {
                    var keyObj = EvaluateResourceKey(keyAttr.Value, child, childCtx);
                    if (isNotShared)
                    {
                        keyedItems.Add((keyObj, null, child, true));
                    }
                    else
                    {
                        var val = MaterializeElement(child, null, childCtx, targetPropType);
                        keyedItems.Add((keyObj, val, child, false));
                    }
                }
                else
                {
                    var val = MaterializeElement(child, null, childCtx, targetPropType);
                    items.Add(val);
                }
            }

            if (!hasChildElements)
            {
                var textVal = propEl.Value;
                if (!string.IsNullOrEmpty(textVal))
                    items.Add(textVal);
            }

            // Handle Resources / ThemeDictionaries / Dictionary properties
            if (pi != null)
            {
                var existing = pi.CanRead ? pi.GetValue(instance) : null;
                if (existing is IResourceDictionary rdict)
                {
                    if (keyedItems.Count == 0 && items.Count == 1 && items[0] is IResourceDictionary explicitRd && pi.CanWrite)
                    {
                        pi.SetValue(instance, explicitRd);
                        return;
                    }
                    foreach (var (k, v, cel, notShared) in keyedItems)
                    {
                        if (notShared && rdict is ResourceDictionary concreteRd)
                        {
                            var snapCtx = ctx.CloneForChild();
                            var captured = cel;
                            concreteRd.AddNotSharedDeferred(k, new FerroDeferredContent(_ => MaterializeElement(captured, null, snapCtx, null)));
                        }
                        else
                        {
                            rdict[k] = v;
                        }
                        if (ctx.CreateSourceInfo)
                            XamlSourceInfo.SetXamlSourceInfo(rdict, k, CreateSourceInfo(cel, ctx));
                    }
                    foreach (var it in items)
                    {
                        if (it is IResourceProvider rp) rdict.MergedDictionaries.Add(rp);
                    }
                    return;
                }
                if (existing is IDictionary<ThemeVariant, IThemeVariantProvider> themeDict)
                {
                    foreach (var (k, v, cel, _) in keyedItems)
                    {
                        var tv = k is ThemeVariant existingTv
                            ? existingTv
                            : ConvertValue(k, typeof(ThemeVariant), cel, ctx) as ThemeVariant ?? ThemeVariant.Default;
                        if (v is IThemeVariantProvider tvp)
                            themeDict[tv] = tvp;
                    }
                    return;
                }
                if (existing is IDictionary dict)
                {
                    var dictIface = existing.GetType().GetInterfaces()
                        .FirstOrDefault(i => i.IsGenericType && i.GetGenericTypeDefinition() == typeof(IDictionary<,>));
                    var keyType = dictIface?.GetGenericArguments()[0];
                    foreach (var (k, v, _, _) in keyedItems)
                    {
                        var convKey = keyType != null && !keyType.IsInstanceOfType(k)
                            ? ConvertValue(k, keyType, propEl, ctx) ?? k
                            : k;
                        dict[convKey] = v;
                    }
                    return;
                }
                if (existing is IList list && !(items.Count == 1 && items[0] is BindingBase))
                {
                    foreach (var it in items)
                    {
                        if (it != null) list.Add(it);
                    }
                    return;
                }
                if (existing != null && !(items.Count == 1 && items[0] is BindingBase))
                {
                    var addMethod = existing.GetType().GetMethod("Add", new[] { items.FirstOrDefault()?.GetType() ?? typeof(object) })
                                    ?? existing.GetType().GetMethods().FirstOrDefault(m => m.Name == "Add" && m.GetParameters().Length == 1);
                    if (addMethod != null && items.Count > 0 && !pi.PropertyType.IsInstanceOfType(items[0]))
                    {
                        foreach (var it in items)
                            if (it != null) addMethod.Invoke(existing, new[] { it });
                        return;
                    }
                }

                if (items.Count == 1)
                {
                    var single = items[0];
                    if (single is BindingBase bb && instance is AvaloniaObject bao)
                    {
                        var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(bao, propName);
                        if (ap != null)
                        {
                            AttachBindingContext(bb, ctx, propEl);
                            bao.Bind(ap, bb);
                            return;
                        }
                    }
                    if (pi.CanWrite)
                    {
                        pi.SetValue(instance, ConvertValue(single, pi.PropertyType, propEl, ctx));
                        return;
                    }
                }
            }

            // Attached property element (e.g., <ToolTip.Tip>Foo</ToolTip.Tip>)
            if (instance is AvaloniaObject ao && items.Count == 1)
            {
                var ap = attachedProp ?? FindAttachedProperty(ownerName, propName, propEl, ctx.LocalAsm);
                if (ap != null)
                {
                    var single = items[0];
                    if (single is BindingBase bb)
                    {
                        AttachBindingContext(bb, ctx, propEl);
                        ao.Bind(ap, bb);
                    }
                    else
                    {
                        ao.SetValue(ap, ConvertValue(single, ap.PropertyType, propEl, ctx));
                    }
                    return;
                }
            }

            if (pi == null && attachedProp == null)
                throw new XmlException($"Could not find property '{ownerName}.{propName}' on '{instance.GetType().Name}'.");
        }

        private static void AttachContentChildren(object instance, List<object> children, XElement el, ParseContext ctx)
        {
            switch (instance)
            {
                case Setter setter:
                {
                    var rawVal = children.Count == 1 ? children[0] : string.Concat(children);
                    if (rawVal is BindingBase sbb)
                    {
                        AttachBindingContext(sbb, ctx, el);
                        setter.Value = sbb;
                    }
                    else if (setter.Property != null)
                    {
                        setter.Value = ConvertValue(rawVal, setter.Property.PropertyType, el, ctx);
                    }
                    else
                    {
                        setter.Value = rawVal;
                    }
                    return;
                }
                case Panel panel:
                    foreach (var c in children)
                        if (c is Control ctrl) panel.Children.Add(ctrl);
                    return;
                case Decorator dec:
                    if (children[0] is Control dc) dec.Child = dc;
                    return;
                case ContentControl cc:
                    cc.Content = children.Count == 1 ? children[0] : string.Concat(children);
                    return;
                case Controls.Presenters.ContentPresenter cp:
                    cp.Content = children.Count == 1 ? children[0] : string.Concat(children);
                    return;
                case ItemsControl ic:
                    foreach (var c in children) ic.Items.Add(c);
                    return;
                case Styles styles:
                    foreach (var c in children)
                        if (c is IStyle st) styles.Add(st);
                    return;
                case StyleBase sb:
                    foreach (var c in children)
                    {
                        if (c is SetterBase setter) sb.Setters.Add(setter);
                        else if (c is IStyle st) sb.Children.Add(st);
                    }
                    return;
                case ResourceDictionary rd:
                    foreach (var c in children)
                        if (c is IResourceProvider rp) rd.MergedDictionaries.Add(rp);
                    return;
                case TextBlock tb:
                {
                    bool hasInline = false;
                    foreach (var c in children)
                    {
                        if (c is Controls.Documents.Inline or Control)
                        {
                            hasInline = true;
                            break;
                        }
                    }
                    if (hasInline)
                    {
                        var inlines = tb.Inlines ??= new Controls.Documents.InlineCollection();
                        foreach (var c in children)
                        {
                            if (c is Controls.Documents.Inline inl) inlines.Add(inl);
                            else if (c is Control ctrl) inlines.Add(new Controls.Documents.InlineUIContainer { Child = ctrl });
                            else if (c != null) inlines.Add(new Controls.Documents.Run(c.ToString()));
                        }
                    }
                    else
                    {
                        tb.Text = string.Concat(children.Select(c => c.ToString()));
                    }
                    return;
                }
                case Controls.Documents.Span span:
                {
                    var inlines = span.Inlines ??= new Controls.Documents.InlineCollection();
                    foreach (var c in children)
                    {
                        if (c is Controls.Documents.Inline inl) inlines.Add(inl);
                        else if (c is Control ctrl) inlines.Add(new Controls.Documents.InlineUIContainer { Child = ctrl });
                        else if (c != null) inlines.Add(new Controls.Documents.Run(c.ToString()));
                    }
                    return;
                }
                case SolidColorBrush scb:
                {
                    var text = string.Concat(children).Trim();
                    if (!string.IsNullOrEmpty(text))
                        scb.Color = Color.Parse(text);
                    return;
                }
                case MultiBinding mb:
                    foreach (var c in children)
                        if (c is BindingBase bb) mb.Bindings.Add(bb);
                    return;
                case PathGeometry pg:
                    pg.Figures ??= new PathFigures();
                    foreach (var c in children)
                        if (c is PathFigure pf) pg.Figures.Add(pf);
                    return;
                case PathFigure pf:
                    pf.Segments ??= new PathSegments();
                    foreach (var c in children)
                        if (c is PathSegment ps) pf.Segments.Add(ps);
                    return;
                case Animation.Animation anim:
                    foreach (var c in children)
                        if (c is Animation.KeyFrame kf) anim.Children.Add(kf);
                    return;
                case Animation.KeyFrame kf:
                    foreach (var c in children)
                        if (c is Animation.IAnimationSetter aSetter) kf.Setters.Add(aSetter);
                    return;
            }

            var t = instance.GetType();
            // Look for [Content] attribute
            var contentAttrProp = t.GetProperties(BindingFlags.Public | BindingFlags.Instance)
                .FirstOrDefault(p => p.GetCustomAttribute<ContentAttribute>() != null);
            if (contentAttrProp != null)
            {
                var existing = contentAttrProp.CanRead ? contentAttrProp.GetValue(instance) : null;
                if (existing is IList list)
                {
                    foreach (var c in children) list.Add(c);
                    return;
                }
                if (contentAttrProp.CanWrite)
                {
                    contentAttrProp.SetValue(instance, ConvertValue(children[0], contentAttrProp.PropertyType, el, ctx));
                    return;
                }
            }

            // Prefer IAddChild<T> matching child runtime type, then non-generic IAddChild
            if (children.Count > 0)
            {
                var ifaces = t.GetInterfaces();
                bool handledAddChild = false;
                foreach (var c in children)
                {
                    if (c == null) continue;
                    var ct = c.GetType();
                    MethodInfo? genericAdd = null;
                    for (int i = 0; i < ifaces.Length; i++)
                    {
                        var iface = ifaces[i];
                        if (iface.IsGenericType && iface.GetGenericTypeDefinition() == typeof(IAddChild<>))
                        {
                            var argT = iface.GetGenericArguments()[0];
                            if (argT.IsAssignableFrom(ct))
                            {
                                genericAdd = iface.GetMethod("AddChild");
                                break;
                            }
                        }
                    }
                    if (genericAdd != null)
                    {
                        genericAdd.Invoke(instance, new[] { c });
                        handledAddChild = true;
                    }
                    else if (instance is IAddChild iac)
                    {
                        iac.AddChild(c);
                        handledAddChild = true;
                    }
                }
                if (handledAddChild)
                    return;
            }

            foreach (var name in new[] { "Content", "Child", "Text" })
            {
                var pi = t.GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
                if (pi != null && pi.CanWrite)
                {
                    pi.SetValue(instance, ConvertValue(children[0], pi.PropertyType, el, ctx));
                    return;
                }
            }
            if (instance is IList ilist)
            {
                foreach (var c in children) ilist.Add(c);
            }
        }

        private static void ApplyAttribute(object instance, XAttribute attr, XElement ctxEl, ParseContext ctx)
        {
            var name = attr.Name.LocalName;
            var rawValue = attr.Value;

            if (name == "Classes" && instance is StyledElement styled)
            {
                foreach (var cls in rawValue.Split(' ', StringSplitOptions.RemoveEmptyEntries))
                    if (!styled.Classes.Contains(cls)) styled.Classes.Add(cls);
                return;
            }

            if (name.StartsWith("Classes.", StringComparison.Ordinal) && instance is StyledElement classTarget)
            {
                var className = name["Classes.".Length..];
                var classProp = StyledElement.GetOrCreateClassProperty(className);
                var val = EvaluateValue(rawValue, typeof(bool), instance, ctxEl, ctx);
                if (val is BindingBase bb)
                {
                    AttachBindingContext(bb, ctx, ctxEl);
                    classTarget.Bind(classProp, bb);
                }
                else
                {
                    classTarget.SetValue(classProp, ConvertValue(val, typeof(bool), ctxEl, ctx));
                }
                return;
            }

            // Style.Selector string parsing
            if (name == "Selector" && instance is Style style)
            {
                style.Selector = ParseSelectorString(rawValue, ctxEl, ctx.LocalAsm);
                if (style.Selector?.TargetType != null)
                    ctx.SetterTargetType = style.Selector.TargetType;
                return;
            }

            // ControlTheme.TargetType / ControlTemplate.TargetType propagation
            if (name == "TargetType" && instance is ControlTheme ct)
            {
                var tt = EvaluateValue(rawValue, typeof(Type), instance, ctxEl, ctx) as Type
                    ?? ResolveTypeName(rawValue.Trim(), ctxEl, ctx.LocalAsm);
                ct.TargetType = tt;
                if (tt != null)
                {
                    ctx.SetterTargetType = tt;
                    ctx.TemplateTargetType = tt;
                }
                return;
            }
            if (name == "TargetType" && instance is ControlTemplate ctmpl)
            {
                var tt = EvaluateValue(rawValue, typeof(Type), instance, ctxEl, ctx) as Type
                    ?? ResolveTypeName(rawValue.Trim(), ctxEl, ctx.LocalAsm);
                ctmpl.TargetType = tt;
                if (tt != null)
                    ctx.TemplateTargetType = tt;
                return;
            }

            // Setter.Property / Setter.Value special resolution
            if (instance is Setter setter)
            {
                if (name == "Property")
                {
                    var conv = new AvaloniaPropertyTypeConverter();
                    var sp = new XamlServiceProvider(ctx, ctxEl, setter, null);
                    var td = new SimpleTypeDescriptorContext(sp);
                    setter.Property = conv.ConvertFrom(td, CultureInfo.InvariantCulture, rawValue) as AvaloniaProperty;
                    return;
                }
                if (name == "Value")
                {
                    var propType = setter.Property?.PropertyType ?? typeof(object);
                    var val = EvaluateValue(rawValue, propType, instance, ctxEl, ctx);
                    if (val is BindingBase bb) AttachBindingContext(bb, ctx, ctxEl);
                    setter.Value = val;
                    return;
                }
            }

            // Attached property OR attached routed event: Owner.Member="..."
            int dot = name.IndexOf('.');
            if (dot > 0)
            {
                var ownerName = name[..dot];
                var memberName = name[(dot + 1)..];
                var ownerType = ResolveOwnerTypeForAttribute(attr, ownerName, ctxEl, ctx.LocalAsm);

                if (ownerType != null)
                {
                    // Check attached RoutedEvent first (e.g., Button.Click="OnClick")
                    if (instance is Interactive inter && ctx.RootOwner != null)
                    {
                        RuntimeHelpers.RunClassConstructor(ownerType.TypeHandle);
                        var evField = ownerType.GetField(memberName + "Event", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
                        if (evField?.GetValue(null) is RoutedEvent re)
                        {
                            WireRoutedEventHandler(inter, re, rawValue, ctx.RootOwner);
                            return;
                        }
                    }

                    // Attached AvaloniaProperty
                    if (instance is AvaloniaObject targetAo)
                    {
                        var ap = AvaloniaPropertyTypeConverter.FindPropertyOnType(ownerType, memberName);
                        if (ap != null)
                        {
                            var val = EvaluateValue(rawValue, ap.PropertyType, instance, ctxEl, ctx);
                            if (val is BindingBase bb)
                            {
                                AttachBindingContext(bb, ctx, ctxEl);
                                if (typeof(BindingBase).IsAssignableFrom(ap.PropertyType))
                                    targetAo.SetValue(ap, bb);
                                else
                                    targetAo.Bind(ap, bb);
                            }
                            else
                            {
                                targetAo.SetValue(ap, ConvertValue(val, ap.PropertyType, ctxEl, ctx));
                            }
                            return;
                        }
                    }
                }
                throw new XmlException($"Could not find attached member '{name}' on '{instance.GetType().Name}'.");
            }

            // Event handler wiring on rootOwner
            var ev = instance.GetType().GetEvent(name, BindingFlags.Public | BindingFlags.Instance);
            if (ev != null)
            {
                if (ctx.RootOwner == null)
                    throw new XmlException($"Cannot bind event '{name}' without a root object.");
                if (instance is Interactive evInter)
                {
                    var reField = instance.GetType().GetField(name + "Event", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
                    if (reField?.GetValue(null) is RoutedEvent routedEv)
                    {
                        WireRoutedEventHandler(evInter, routedEv, rawValue, ctx.RootOwner);
                        return;
                    }
                }
                if (ev.EventHandlerType == null)
                    throw new XmlException($"Event '{name}' has no handler type.");
                var del = CreateEventHandlerDelegate(ctx.RootOwner, rawValue, ev.EventHandlerType)
                    ?? throw new XmlException($"Could not find matching event handler method '{rawValue}' on '{ctx.RootOwner.GetType().Name}' for '{name}'.");
                ev.AddEventHandler(instance, del);
                return;
            }

            // AvaloniaProperty binding or value
            if (instance is AvaloniaObject ao)
            {
                var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(ao, name);
                if (ap != null)
                {
                    var val = EvaluateValue(rawValue, ap.PropertyType, instance, ctxEl, ctx);
                    if (val is BindingBase bb)
                    {
                        AttachBindingContext(bb, ctx, ctxEl);
                        var clrProp = ao.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
                        bool assignDirectly = typeof(BindingBase).IsAssignableFrom(ap.PropertyType)
                            || (clrProp != null && clrProp.IsDefined(typeof(AssignBindingAttribute), true));
                        if (assignDirectly)
                            ao.SetValue(ap, bb);
                        else
                            ao.Bind(ap, bb);
                        return;
                    }
                    ao.SetValue(ap, ConvertValue(val, ap.PropertyType, ctxEl, ctx));
                    return;
                }
            }

            // CLR property fallback
            var pi = instance.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
            if (pi != null && pi.CanWrite)
            {
                var val = EvaluateValue(rawValue, pi.PropertyType, instance, ctxEl, ctx);
                if (val is BindingBase bb && instance is AvaloniaObject bao)
                {
                    var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(bao, name);
                    if (ap != null)
                    {
                        AttachBindingContext(bb, ctx, ctxEl);
                        bao.Bind(ap, bb);
                        return;
                    }
                }
                pi.SetValue(instance, ConvertValue(val, pi.PropertyType, ctxEl, ctx));
                return;
            }
            if (pi != null && pi.CanRead && typeof(Classes).IsAssignableFrom(pi.PropertyType))
            {
                if (pi.GetValue(instance) is Classes cls)
                {
                    foreach (var token in rawValue.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries))
                        cls.Add(token);
                    return;
                }
            }

            throw new XmlException($"Could not find property '{name}' on type '{instance.GetType().Name}'.");
        }

        private static Delegate? CreateEventHandlerDelegate(object rootOwner, string handlerName, Type delegateType)
        {
            var methods = rootOwner.GetType().GetMethods(BindingFlags.Instance | BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic);
            for (int i = 0; i < methods.Length; i++)
            {
                var mi = methods[i];
                if (!string.Equals(mi.Name, handlerName, StringComparison.Ordinal)) continue;
                var del = mi.IsStatic
                    ? Delegate.CreateDelegate(delegateType, mi, throwOnBindFailure: false)
                    : Delegate.CreateDelegate(delegateType, rootOwner, mi, throwOnBindFailure: false);
                if (del != null) return del;
            }
            return null;
        }

        private static void WireRoutedEventHandler(Interactive target, RoutedEvent re, string handlerName, object rootOwner)
        {
            var handlerType = typeof(EventHandler<>).MakeGenericType(re.EventArgsType);
            var del = CreateEventHandlerDelegate(rootOwner, handlerName, typeof(EventHandler<RoutedEventArgs>))
                ?? CreateEventHandlerDelegate(rootOwner, handlerName, handlerType)
                ?? throw new XmlException($"Event handler '{handlerName}' signature does not match '{re.Name}' on '{rootOwner.GetType().Name}'.");
            target.AddHandler(re, del);
        }

        private static void AttachBindingContext(BindingBase bb, ParseContext ctx, XElement ctxEl)
        {
            Func<string, Type?> resolver = name => ResolveTypeName(name, ctxEl, ctx.LocalAsm);
            if (bb is ReflectionBinding rb)
            {
                rb.DefaultAnchor ??= new WeakReference(ctx.Anchor);
                rb.NameScope ??= new(ctx.Scope);
                rb.XamlTypeResolver ??= resolver;
                if (ctx.CompileBindings) rb.IsCompiledMode = true;
            }
            else if (bb is CompiledBinding cb)
            {
                cb.DefaultAnchor ??= new WeakReference(ctx.Anchor);
                cb.NameScope ??= new(ctx.Scope);
                cb.XamlTypeResolver ??= resolver;
            }
        }

        private static object? EvaluateValue(string rawValue, Type targetType, object instance, XElement ctxEl, ParseContext ctx)
        {
            var trimmed = rawValue.Trim();
            if (trimmed.StartsWith('{') && trimmed.EndsWith('}') && !trimmed.StartsWith("{}", StringComparison.Ordinal))
            {
                return ParseMarkupExtension(trimmed[1..^1].Trim(), targetType, instance, ctxEl, ctx);
            }
            if (rawValue.StartsWith("{}", StringComparison.Ordinal))
                rawValue = rawValue[2..];
            if (targetType == typeof(string) || targetType == typeof(object))
                return rawValue;
            return ConvertValue(trimmed, targetType, ctxEl, ctx);
        }

        private static object? ConvertValue(object? val, Type targetType, XElement ctxEl, ParseContext ctx)
        {
            if (val is null) return null;
            if (targetType.IsInstanceOfType(val)) return val;

            if (val is string s)
            {
                if (targetType == typeof(IList<Point>) || targetType == typeof(Points))
                    return PointsListTypeConverter.ParsePoints(s);
                if (targetType == typeof(Geometry))
                    return Geometry.Parse(s);
                if (targetType == typeof(Type))
                    return ResolveTypeName(s.Trim(), ctxEl, ctx.LocalAsm);
                if (targetType == typeof(ThemeVariant))
                {
                    var key = s.Trim();
                    return key switch
                    {
                        "Default" => ThemeVariant.Default,
                        "Light" => ThemeVariant.Light,
                        "Dark" => ThemeVariant.Dark,
                        _ => new ThemeVariant(key, null),
                    };
                }
                if (targetType == typeof(AvaloniaProperty))
                {
                    var conv = new AvaloniaPropertyTypeConverter();
                    var sp = new XamlServiceProvider(ctx, ctxEl, null, null);
                    var td = new SimpleTypeDescriptorContext(sp);
                    return conv.ConvertFrom(td, CultureInfo.InvariantCulture, s);
                }
                if (targetType == typeof(StyleQuery))
                    return new ParsedStyleQuery(s);
                if (targetType == typeof(WindowTransparencyLevel))
                    return ParseTransparencyLevel(s);
                if (targetType == typeof(IReadOnlyList<WindowTransparencyLevel>))
                {
                    var parts = s.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);
                    var list = new WindowTransparencyLevel[parts.Length];
                    for (int i = 0; i < parts.Length; i++)
                        list[i] = ParseTransparencyLevel(parts[i]);
                    return list;
                }
                if (targetType == typeof(IReadOnlyList<string>))
                    return s.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries);

                var tc = TypeDescriptor.GetConverter(targetType);
                if (tc != null && tc.CanConvertFrom(typeof(string)))
                {
                    try { return tc.ConvertFrom(null, CultureInfo.InvariantCulture, s); }
                    catch { }
                }
            }
            return FerroTypeConverter.Convert(val, targetType);
        }

        private sealed class ParsedStyleQuery : StyleQuery
        {
            private readonly string _raw;
            public ParsedStyleQuery(string raw) => _raw = raw;
            public override string ToString(ContainerQuery owner) => _raw;
            public override string ToString() => _raw;
        }

        private static WindowTransparencyLevel ParseTransparencyLevel(string s)
        {
            return s.Trim() switch
            {
                "None" => WindowTransparencyLevel.None,
                "Transparent" => WindowTransparencyLevel.Transparent,
                "Blur" => WindowTransparencyLevel.Blur,
                "AcrylicBlur" => WindowTransparencyLevel.AcrylicBlur,
                "Mica" => WindowTransparencyLevel.Mica,
                _ => WindowTransparencyLevel.None,
            };
        }

        private static object? ParseMarkupExtension(string expr, Type targetType, object instance, XElement ctxEl, ParseContext ctx)
        {
            int space = FindFirstSpaceOutsideBraces(expr);
            string kind = space < 0 ? expr : expr[..space];
            string rest = space < 0 ? string.Empty : expr[(space + 1)..].Trim();

            // Strip Avalonia default xmlns prefix (e.g., av:Binding -> Binding)
            string canonicalKind = kind;
            int kColon = kind.IndexOf(':');
            if (kColon > 0)
            {
                var pfx = kind[..kColon];
                var xns = ctxEl.GetNamespaceOfPrefix(pfx);
                if (xns != null && xns.NamespaceName == "https://github.com/avaloniaui")
                    canonicalKind = kind[(kColon + 1)..];
            }

            switch (canonicalKind)
            {
                case "x:Null":
                    return null;
                case "Binding":
                case "ReflectionBinding":
                case "CompiledBinding":
                    return ParseBindingExtension(canonicalKind, rest, ctxEl, ctx);
                case "TemplateBinding":
                    return ParseTemplateBindingExtension(rest, ctxEl, ctx);
                case "StaticResource":
                {
                    var key = Unquote(rest);
                    var ext = new StaticResourceExtension(key);
                    var sp = new XamlServiceProvider(ctx, ctxEl, instance, null);
                    return ext.ProvideValue(sp);
                }
                case "DynamicResource":
                {
                    var key = Unquote(rest);
                    return new DynamicResourceExtension(key);
                }
                case "RelativeSource":
                    return ParseRelativeSourceExtension(rest, ctxEl, ctx);
                case "x:Type":
                    return ResolveTypeName(rest.Trim(), ctxEl, ctx.LocalAsm);
                case "x:Static":
                    return ResolveStaticMember(rest.Trim(), ctxEl, ctx.LocalAsm);
                default:
                {
                    // Generic / custom MarkupExtension or OptionsMarkupExtension (including open generic `1 definitions)
                    var extType = ResolveTypeName(kind, ctxEl, ctx.LocalAsm)
                        ?? ResolveTypeName(kind + "Extension", ctxEl, ctx.LocalAsm)
                        ?? ResolveTypeName(kind + "`1", ctxEl, ctx.LocalAsm)
                        ?? ResolveTypeName(kind + "Extension`1", ctxEl, ctx.LocalAsm);
                    if (extType != null)
                    {
                        if (IsOptionsMarkupExtensionType(extType))
                            return EvaluateOptionsMarkupInline(extType, rest, targetType, instance, ctxEl, ctx);
                        return EvaluateGenericMarkupExtension(extType, rest, targetType, instance, ctxEl, ctx);
                    }
                    return ConvertValue("{" + expr + "}", targetType, ctxEl, ctx);
                }
            }
        }

        private static bool IsOptionsMarkupExtensionType(Type type)
        {
            if (type.GetMethods(BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance | BindingFlags.FlattenHierarchy)
                    .Any(m => m.Name == "ShouldProvideOption"))
                return true;
            return type.GetProperties(BindingFlags.Public | BindingFlags.Instance)
                .Any(p => p.GetCustomAttribute<MarkupExtensionOptionAttribute>() != null
                       || p.GetCustomAttribute<MarkupExtensionDefaultOptionAttribute>() != null);
        }

        private static bool InvokeShouldProvideOption(Type extType, object? extInstance, object optionValue, IServiceProvider sp)
        {
            var methods = extType.GetMethods(BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance | BindingFlags.FlattenHierarchy)
                .Where(m => m.Name == "ShouldProvideOption");
            foreach (var m in methods)
            {
                object? target = m.IsStatic ? null : (extInstance ?? Activator.CreateInstance(extType));
                var ps = m.GetParameters();
                try
                {
                    if (ps.Length == 1)
                    {
                        var arg = FerroTypeConverter.Convert(optionValue, ps[0].ParameterType);
                        if (m.Invoke(target, new[] { arg }) is bool b) return b;
                    }
                    else if (ps.Length == 2 && typeof(IServiceProvider).IsAssignableFrom(ps[0].ParameterType))
                    {
                        var arg = FerroTypeConverter.Convert(optionValue, ps[1].ParameterType);
                        if (m.Invoke(target, new[] { sp, arg }) is bool b) return b;
                    }
                }
                catch { }
            }
            return false;
        }

        private static object? EvaluateOptionsMarkupInline(Type extType, string rest, Type targetType, object instance, XElement ctxEl, ParseContext ctx)
        {
            var sp = new XamlServiceProvider(ctx, ctxEl, instance, null);
            var parts = string.IsNullOrWhiteSpace(rest) ? new List<string>() : SplitTopLevel(rest, ',');

            string? defaultRaw = null;
            bool hasDefault = false;
            var namedOptions = new List<(PropertyInfo Prop, MarkupExtensionOptionAttribute Attr, string RawVal)>();
            var nonOptionProps = new List<(PropertyInfo Prop, string RawVal)>();
            Type? effectiveType = targetType;

            // Pre-scan x:DataType / x:TypeArguments so open generic extType is closed before property lookup!
            for (int i = 0; i < parts.Count; i++)
            {
                var part = parts[i].Trim();
                int eq = FindTopLevelEquals(part);
                if (eq < 0) continue;
                var k = part[..eq].Trim();
                var v = part[(eq + 1)..].Trim();
                if (k == "x:DataType" || k == "x:TypeArguments")
                {
                    var argT = ResolveTypeName(Unquote(v), ctxEl, ctx.LocalAsm);
                    if (argT != null)
                    {
                        effectiveType = argT;
                        if (extType.IsGenericTypeDefinition && extType.GetGenericArguments().Length == 1)
                            extType = extType.MakeGenericType(argT);
                    }
                }
            }

            for (int i = 0; i < parts.Count; i++)
            {
                var part = parts[i].Trim();
                if (string.IsNullOrEmpty(part)) continue;
                int eq = FindTopLevelEquals(part);
                if (eq < 0)
                {
                    if (i == 0) { defaultRaw = part; hasDefault = true; }
                    continue;
                }
                var k = part[..eq].Trim();
                var v = part[(eq + 1)..].Trim();
                if (k == "x:DataType" || k == "x:TypeArguments")
                    continue;
                var prop = extType.GetProperty(k, BindingFlags.Public | BindingFlags.Instance);
                if (prop == null) continue;
                if (prop.GetCustomAttribute<MarkupExtensionDefaultOptionAttribute>() != null || k == "Default")
                {
                    defaultRaw = v;
                    hasDefault = true;
                }
                else if (prop.GetCustomAttribute<MarkupExtensionOptionAttribute>() is { } optAttr)
                {
                    namedOptions.Add((prop, optAttr, v));
                }
                else if (prop.CanWrite)
                {
                    nonOptionProps.Add((prop, v));
                }
            }

            object? extInstance = null;
            bool needsInstance = nonOptionProps.Count > 0 || extType.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.FlattenHierarchy).Any(m => m.Name == "ShouldProvideOption");
            if (needsInstance && !extType.IsAbstract && !extType.IsGenericTypeDefinition)
            {
                extInstance = Activator.CreateInstance(extType);
                foreach (var (prop, rawVal) in nonOptionProps)
                {
                    var val = EvaluateValue(Unquote(rawVal), prop.PropertyType, extInstance!, ctxEl, ctx);
                    prop.SetValue(extInstance, ConvertValue(val, prop.PropertyType, ctxEl, ctx));
                }
            }

            foreach (var (prop, optAttr, rawVal) in namedOptions.OrderByDescending(x => x.Attr.Priority))
            {
                if (InvokeShouldProvideOption(extType, extInstance, optAttr.Value, sp))
                {
                    var unq = Unquote(rawVal);
                    return EvaluateValue(unq, effectiveType ?? typeof(object), instance, ctxEl, ctx);
                }
            }

            if (hasDefault && defaultRaw != null)
            {
                var unq = Unquote(defaultRaw);
                return EvaluateValue(unq, effectiveType ?? typeof(object), instance, ctxEl, ctx);
            }

            return effectiveType != null && effectiveType.IsValueType && effectiveType != typeof(void)
                ? Activator.CreateInstance(effectiveType)
                : null;
        }

        private static object? EvaluateOptionsMarkupElement(Type extType, XElement el, ParseContext ctx, Type? targetTypeHint)
        {
            var sp = new XamlServiceProvider(ctx, el, ctx.ParentStack.LastOrDefault(), null);
            var effectiveType = targetTypeHint;
            var dtAttr = el.Attribute(XamlNs + "DataType") ?? el.Attribute(XamlNs + "TypeArguments");
            if (dtAttr != null)
            {
                var argT = ResolveTypeName(dtAttr.Value.Trim(), el, ctx.LocalAsm);
                if (argT != null)
                {
                    effectiveType = argT;
                    if (extType.IsGenericTypeDefinition && extType.GetGenericArguments().Length == 1)
                        extType = extType.MakeGenericType(argT);
                }
            }

            // Collect candidate option entries and non-option properties
            var candidates = new List<(object? OptionVal, int Priority, Func<object?> Evaluate)>();
            var nonOptionProps = new List<(PropertyInfo Prop, string RawVal)>();
            Func<object?>? defaultEvaluator = null;

            foreach (var attr in el.Attributes())
            {
                if (attr.IsNamespaceDeclaration || attr.Name.Namespace == XamlNs) continue;
                var prop = extType.GetProperty(attr.Name.LocalName, BindingFlags.Public | BindingFlags.Instance);
                if (prop == null) continue;
                var raw = attr.Value;
                if (prop.GetCustomAttribute<MarkupExtensionDefaultOptionAttribute>() != null || prop.Name == "Default")
                    defaultEvaluator = () => EvaluateValue(raw, effectiveType ?? typeof(object), el, el, ctx);
                else if (prop.GetCustomAttribute<MarkupExtensionOptionAttribute>() is { } optAttr)
                    candidates.Add((optAttr.Value, optAttr.Priority, () => EvaluateValue(raw, effectiveType ?? typeof(object), el, el, ctx)));
                else if (prop.CanWrite)
                    nonOptionProps.Add((prop, raw));
            }

            foreach (var childEl in el.Elements())
            {
                var local = childEl.Name.LocalName;
                int dot = local.IndexOf('.');
                if (dot > 0)
                {
                    var propName = local[(dot + 1)..];
                    var prop = extType.GetProperty(propName, BindingFlags.Public | BindingFlags.Instance);
                    if (prop == null) continue;
                    var captured = childEl;
                    Func<object?> evalChild = () =>
                    {
                        var firstEl = captured.Elements().FirstOrDefault();
                        if (firstEl != null) return MaterializeElement(firstEl, null, ctx, effectiveType);
                        return ConvertValue(captured.Value.Trim(), effectiveType ?? typeof(object), captured, ctx);
                    };
                    if (prop.GetCustomAttribute<MarkupExtensionDefaultOptionAttribute>() != null || prop.Name == "Default")
                        defaultEvaluator = evalChild;
                    else if (prop.GetCustomAttribute<MarkupExtensionOptionAttribute>() is { } optAttr)
                        candidates.Add((optAttr.Value, optAttr.Priority, evalChild));
                }
                else if (local == "On")
                {
                    var optsAttr = childEl.Attribute("Options");
                    var captured = childEl;
                    Func<object?> evalOn = () =>
                    {
                        var contentAttr = captured.Attribute("Content");
                        if (contentAttr != null) return EvaluateValue(contentAttr.Value, effectiveType ?? typeof(object), captured, captured, ctx);
                        var firstEl = captured.Elements().FirstOrDefault();
                        if (firstEl != null) return MaterializeElement(firstEl, null, ctx, effectiveType);
                        return ConvertValue(captured.Value.Trim(), effectiveType ?? typeof(object), captured, ctx);
                    };
                    if (optsAttr == null)
                    {
                        defaultEvaluator = evalOn;
                    }
                    else
                    {
                        foreach (var optToken in optsAttr.Value.Split(',', StringSplitOptions.RemoveEmptyEntries | StringSplitOptions.TrimEntries))
                        {
                            var optProp = extType.GetProperty(optToken, BindingFlags.Public | BindingFlags.Instance | BindingFlags.IgnoreCase);
                            var optAttr = optProp?.GetCustomAttribute<MarkupExtensionOptionAttribute>();
                            candidates.Add((optAttr != null ? optAttr.Value : optToken, optAttr?.Priority ?? 0, evalOn));
                        }
                    }
                }
                else
                {
                    // Direct child element inside options extension represents [Content] Default value
                    var captured = childEl;
                    defaultEvaluator = () => MaterializeElement(captured, null, ctx, effectiveType);
                }
            }

            object? extInstance = null;
            bool needsInstance = nonOptionProps.Count > 0 || extType.GetMethods(BindingFlags.Public | BindingFlags.Instance | BindingFlags.FlattenHierarchy).Any(m => m.Name == "ShouldProvideOption");
            if (needsInstance && !extType.IsAbstract && !extType.IsGenericTypeDefinition)
            {
                extInstance = Activator.CreateInstance(extType);
                foreach (var (prop, rawVal) in nonOptionProps)
                {
                    var val = EvaluateValue(rawVal, prop.PropertyType, extInstance!, el, ctx);
                    prop.SetValue(extInstance, ConvertValue(val, prop.PropertyType, el, ctx));
                }
            }

            foreach (var c in candidates.OrderByDescending(x => x.Priority))
            {
                if (c.OptionVal != null && InvokeShouldProvideOption(extType, extInstance, c.OptionVal, sp))
                    return c.Evaluate();
            }

            if (defaultEvaluator != null)
                return defaultEvaluator();

            return effectiveType != null && effectiveType.IsValueType && effectiveType != typeof(void)
                ? Activator.CreateInstance(effectiveType)
                : null;
        }

        private static object? EvaluateGenericMarkupExtension(Type extType, string rest, Type targetType, object instance, XElement ctxEl, ParseContext ctx)
        {
            var parts = string.IsNullOrWhiteSpace(rest) ? new List<string>() : SplitTopLevel(rest, ',');
            var positional = new List<string>();
            var named = new List<(string Key, string Val)>();

            for (int i = 0; i < parts.Count; i++)
            {
                var part = parts[i].Trim();
                if (string.IsNullOrEmpty(part)) continue;
                int eq = FindTopLevelEquals(part);
                if (eq < 0) positional.Add(part);
                else named.Add((part[..eq].Trim(), part[(eq + 1)..].Trim()));
            }

            object? extObj = null;
            if (positional.Count > 0)
            {
                var ctor = extType.GetConstructors()
                    .FirstOrDefault(c => c.GetParameters().Length == positional.Count);
                if (ctor != null)
                {
                    var ps = ctor.GetParameters();
                    var args = new object?[ps.Length];
                    for (int i = 0; i < ps.Length; i++)
                        args[i] = EvaluateValue(Unquote(positional[i]), ps[i].ParameterType, instance, ctxEl, ctx);
                    extObj = ctor.Invoke(args);
                }
            }
            extObj ??= Activator.CreateInstance(extType);
            if (extObj == null) return null;

            foreach (var (k, v) in named)
            {
                var pi = extType.GetProperty(k, BindingFlags.Public | BindingFlags.Instance);
                if (pi != null && pi.CanWrite)
                {
                    var val = EvaluateValue(Unquote(v), pi.PropertyType, extObj, ctxEl, ctx);
                    pi.SetValue(extObj, ConvertValue(val, pi.PropertyType, ctxEl, ctx));
                }
            }

            var sp = new XamlServiceProvider(ctx, ctxEl, instance, null);
            var provideWithSp = extType.GetMethod("ProvideValue", new[] { typeof(IServiceProvider) });
            if (provideWithSp != null) return provideWithSp.Invoke(extObj, new object?[] { sp });
            var provideNoArg = extType.GetMethod("ProvideValue", Type.EmptyTypes);
            if (provideNoArg != null) return provideNoArg.Invoke(extObj, null);
            return extObj;
        }

        private static BindingBase ParseBindingExtension(string kind, string rest, XElement ctxEl, ParseContext ctx)
        {
            var b = new ReflectionBinding();
            bool isCompiled = kind == "CompiledBinding" || (kind == "Binding" && ctx.CompileBindings);
            b.IsCompiledMode = isCompiled;

            if (!string.IsNullOrWhiteSpace(rest))
            {
                var parts = SplitTopLevel(rest, ',');
                for (int i = 0; i < parts.Count; i++)
                {
                    var part = parts[i].Trim();
                    int eq = FindTopLevelEquals(part);
                    if (eq < 0)
                    {
                        if (i == 0) b.Path = Unquote(part);
                        continue;
                    }
                    var k = part[..eq].Trim();
                    var rawV = part[(eq + 1)..].Trim();
                    var v = Unquote(rawV);
                    switch (k)
                    {
                        case "Path": b.Path = v; break;
                        case "Mode": if (Enum.TryParse<BindingMode>(v, true, out var m)) b.Mode = m; break;
                        case "Priority": if (Enum.TryParse<BindingPriority>(v, true, out var pr)) b.Priority = pr; break;
                        case "ElementName": b.ElementName = v; break;
                        case "StringFormat": b.StringFormat = v; break;
                        case "FallbackValue": b.FallbackValue = EvaluateValue(rawV, typeof(object), b, ctxEl, ctx); break;
                        case "TargetNullValue": b.TargetNullValue = EvaluateValue(rawV, typeof(object), b, ctxEl, ctx); break;
                        case "Converter": b.Converter = EvaluateValue(rawV, typeof(IValueConverter), b, ctxEl, ctx) as IValueConverter; break;
                        case "ConverterParameter": b.ConverterParameter = EvaluateValue(rawV, typeof(object), b, ctxEl, ctx); break;
                        case "ConverterCulture": b.ConverterCulture = EvaluateValue(rawV, typeof(CultureInfo), b, ctxEl, ctx) as CultureInfo ?? CultureInfo.GetCultureInfo(v); break;
                        case "Source": b.Source = EvaluateValue(rawV, typeof(object), b, ctxEl, ctx); break;
                        case "RelativeSource":
                            b.RelativeSource = EvaluateValue(rawV, typeof(RelativeSource), b, ctxEl, ctx) as RelativeSource;
                            break;
                    }
                }
            }

            if (isCompiled && ctx.DataType != null && !string.IsNullOrEmpty(b.Path))
                ValidateCompiledBindingPath(b.Path, ctx.DataType);

            AttachBindingContext(b, ctx, ctxEl);
            return b;
        }

        private static void ValidateCompiledBindingPath(string path, Type dataType)
        {
            // Validate compiled binding rules (e.g. cannot access Nullable<T>.Value or .HasValue through '?.')
            if (!path.Contains("?.")) return;
            var curType = dataType;
            int i = 0;
            bool prevNullCond = false;
            while (i < path.Length)
            {
                if (path[i] == '?')
                {
                    prevNullCond = true;
                    i++;
                    if (i < path.Length && path[i] == '.') i++;
                    continue;
                }
                if (path[i] == '.') { i++; continue; }
                if (path[i] == '(')
                {
                    int depth = 0;
                    while (i < path.Length)
                    {
                        if (path[i] == '(') depth++;
                        else if (path[i] == ')') { depth--; if (depth == 0) { i++; break; } }
                        i++;
                    }
                    prevNullCond = false;
                    continue;
                }
                int start = i;
                while (i < path.Length && path[i] != '.' && path[i] != '?' && path[i] != '^') i++;
                var seg = path[start..i].Trim();
                if (i < path.Length && path[i] == '^') i++;
                if (string.IsNullOrEmpty(seg)) continue;

                var underlying = Nullable.GetUnderlyingType(curType);
                if (underlying != null && prevNullCond)
                {
                    if (seg is "Value" or "HasValue")
                    {
                        // Check if the underlying struct ITSELF defines a member named Value/HasValue
                        if (underlying.GetProperty(seg, BindingFlags.Public | BindingFlags.Instance) == null
                            && underlying.GetField(seg, BindingFlags.Public | BindingFlags.Instance) == null)
                        {
                            throw new XmlException($"Cannot access Nullable<{underlying.Name}>.{seg} via null-conditional operator in compiled binding path '{path}'.");
                        }
                    }
                    curType = underlying;
                }

                var pi = curType.GetProperty(seg, BindingFlags.Public | BindingFlags.Instance);
                if (pi != null) { curType = pi.PropertyType; prevNullCond = false; continue; }
                var fi = curType.GetField(seg, BindingFlags.Public | BindingFlags.Instance);
                if (fi != null) { curType = fi.FieldType; prevNullCond = false; continue; }
                break;
            }
        }

        private static TemplateBinding ParseTemplateBindingExtension(string rest, XElement ctxEl, ParseContext ctx)
        {
            var tb = new TemplateBinding();
            if (string.IsNullOrWhiteSpace(rest)) return tb;
            var parts = SplitTopLevel(rest, ',');
            for (int i = 0; i < parts.Count; i++)
            {
                var part = parts[i].Trim();
                int eq = FindTopLevelEquals(part);
                if (eq < 0 && i == 0)
                {
                    tb.Property = ResolveTemplateBindingProperty(Unquote(part), ctxEl, ctx);
                    continue;
                }
                if (eq < 0) continue;
                var k = part[..eq].Trim();
                var rawV = part[(eq + 1)..].Trim();
                var v = Unquote(rawV);
                switch (k)
                {
                    case "Property": tb.Property = ResolveTemplateBindingProperty(v, ctxEl, ctx); break;
                    case "Mode": if (Enum.TryParse<BindingMode>(v, true, out var m)) tb.Mode = m; break;
                    case "Converter": tb.Converter = EvaluateValue(rawV, typeof(IValueConverter), tb, ctxEl, ctx) as IValueConverter; break;
                    case "ConverterParameter": tb.ConverterParameter = EvaluateValue(rawV, typeof(object), tb, ctxEl, ctx); break;
                    case "ConverterCulture": tb.ConverterCulture = EvaluateValue(rawV, typeof(CultureInfo), tb, ctxEl, ctx) as CultureInfo ?? CultureInfo.GetCultureInfo(v); break;
                    case "StringFormat": tb.StringFormat = v; break;
                }
            }
            return tb;
        }

        private static AvaloniaProperty? ResolveTemplateBindingProperty(string name, XElement ctxEl, ParseContext ctx)
        {
            if (ctx.TemplateTargetType != null)
            {
                var found = AvaloniaPropertyTypeConverter.FindPropertyOnType(ctx.TemplateTargetType, name);
                if (found != null) return found;
            }
            var conv = new AvaloniaPropertyTypeConverter();
            var sp = new XamlServiceProvider(ctx, ctxEl, null, null);
            try { return conv.ConvertFrom(new SimpleTypeDescriptorContext(sp), CultureInfo.InvariantCulture, name) as AvaloniaProperty; }
            catch
            {
                return AvaloniaPropertyRegistry.Instance.FindRegistered(typeof(Control), name);
            }
        }

        private static RelativeSource ParseRelativeSourceExtension(string rest, XElement ctxEl, ParseContext ctx)
        {
            var rs = new RelativeSource(RelativeSourceMode.FindAncestor) { AncestorLevel = 1 };
            if (string.IsNullOrWhiteSpace(rest)) return rs;
            var parts = SplitTopLevel(rest, ',');
            for (int i = 0; i < parts.Count; i++)
            {
                var part = parts[i].Trim();
                int eq = FindTopLevelEquals(part);
                if (eq < 0 && i == 0)
                {
                    if (Enum.TryParse<RelativeSourceMode>(Unquote(part), true, out var mode))
                        rs.Mode = mode;
                    continue;
                }
                if (eq < 0) continue;
                var k = part[..eq].Trim();
                var rawV = part[(eq + 1)..].Trim();
                var v = Unquote(rawV);
                switch (k)
                {
                    case "Mode": if (Enum.TryParse<RelativeSourceMode>(v, true, out var m)) rs.Mode = m; break;
                    case "AncestorType": rs.AncestorType = EvaluateValue(rawV, typeof(Type), rs, ctxEl, ctx) as Type ?? ResolveTypeName(v, ctxEl, ctx.LocalAsm); break;
                    case "AncestorLevel": if (int.TryParse(v, NumberStyles.Integer, CultureInfo.InvariantCulture, out var lvl)) rs.AncestorLevel = lvl; break;
                    case "Tree": if (Enum.TryParse<TreeType>(v, true, out var tr)) rs.Tree = tr; break;
                }
            }
            return rs;
        }

        internal static Selector? ParseSelectorString(string text, XElement ctxEl, Assembly? localAsm)
        {
            if (string.IsNullOrWhiteSpace(text)) return null;
            // Handle comma-separated OR selectors
            var orParts = SplitTopLevel(text, ',');
            if (orParts.Count > 1)
            {
                var subs = orParts.Select(p => ParseSingleSelector(p.Trim(), ctxEl, localAsm)).Where(s => s != null).Cast<Selector>().ToArray();
                return subs.Length > 0 ? Selectors.Or(subs) : null;
            }
            return ParseSingleSelector(text.Trim(), ctxEl, localAsm);
        }

        private static Selector? ParseSingleSelector(string s, XElement ctxEl, Assembly? localAsm)
        {
            Selector? cur = null;
            int i = 0;
            bool nextChild = false;
            bool nextDescendant = false;
            bool nextTemplate = false;

            while (i < s.Length)
            {
                if (char.IsWhiteSpace(s[i]))
                {
                    while (i < s.Length && char.IsWhiteSpace(s[i])) i++;
                    if (i < s.Length && s[i] != '>' && s[i] != '/')
                        nextDescendant = true;
                    continue;
                }
                if (s[i] == '>')
                {
                    nextChild = true;
                    nextDescendant = false;
                    i++;
                    while (i < s.Length && char.IsWhiteSpace(s[i])) i++;
                    continue;
                }
                if (s.AsSpan(i).StartsWith("/template/", StringComparison.Ordinal))
                {
                    nextTemplate = true;
                    nextChild = false;
                    nextDescendant = false;
                    i += 10;
                    while (i < s.Length && char.IsWhiteSpace(s[i])) i++;
                    continue;
                }

                if (nextChild && cur != null) { cur = cur.Child(); nextChild = false; }
                else if (nextDescendant && cur != null) { cur = cur.Descendant(); nextDescendant = false; }
                else if (nextTemplate && cur != null) { cur = cur.Template(); nextTemplate = false; }

                if (s[i] == '^')
                {
                    cur = cur.Nesting();
                    i++;
                    continue;
                }
                if (s[i] == '.')
                {
                    i++;
                    int start = i;
                    while (i < s.Length && !char.IsWhiteSpace(s[i]) && s[i] is not ('.' or ':' or '#' or '[' or '>' or '/')) i++;
                    cur = cur.Class(s[start..i]);
                    continue;
                }
                if (s[i] == ':')
                {
                    int start = i;
                    i++;
                    while (i < s.Length && !char.IsWhiteSpace(s[i]) && s[i] is not ('.' or ':' or '#' or '[' or '>' or '/' or '(')) i++;
                    var pseudo = s[start..i];
                    if (i < s.Length && s[i] == '(')
                    {
                        int depth = 1;
                        int argStart = i + 1;
                        i++;
                        while (i < s.Length && depth > 0)
                        {
                            if (s[i] == '(') depth++;
                            else if (s[i] == ')') depth--;
                            i++;
                        }
                        var arg = (depth == 0 ? s[argStart..(i - 1)] : s[argStart..]).Trim();
                        if (string.Equals(pseudo, ":is", StringComparison.OrdinalIgnoreCase))
                        {
                            var t = ResolveTypeName(arg.Replace('|', ':'), ctxEl, localAsm);
                            if (t != null) cur = cur.Is(t);
                        }
                        else if (string.Equals(pseudo, ":not", StringComparison.OrdinalIgnoreCase))
                        {
                            var inner = ParseSelectorString(arg, ctxEl, localAsm);
                            if (inner != null) cur = cur.Not(inner);
                        }
                        else if (string.Equals(pseudo, ":nth-child", StringComparison.OrdinalIgnoreCase))
                        {
                            if (TryParseNthExpression(arg, out int step, out int offset))
                                cur = cur.NthChild(step, offset);
                        }
                        else if (string.Equals(pseudo, ":nth-last-child", StringComparison.OrdinalIgnoreCase))
                        {
                            if (TryParseNthExpression(arg, out int step, out int offset))
                                cur = cur.NthLastChild(step, offset);
                        }
                        else
                        {
                            cur = cur.Class($"{pseudo}({arg})");
                        }
                    }
                    else
                    {
                        cur = cur.Class(pseudo);
                    }
                    continue;
                }
                if (s[i] == '#')
                {
                    i++;
                    int start = i;
                    while (i < s.Length && !char.IsWhiteSpace(s[i]) && s[i] is not ('.' or ':' or '#' or '[' or '>' or '/')) i++;
                    cur = cur.Name(s[start..i]);
                    continue;
                }
                if (s[i] == '[')
                {
                    int close = s.IndexOf(']', i + 1);
                    if (close > i)
                    {
                        var inside = s[(i + 1)..close].Trim();
                        int eq = inside.IndexOf('=');
                        if (eq > 0)
                        {
                            var pName = inside[..eq].Trim();
                            var pVal = Unquote(inside[(eq + 1)..].Trim());
                            var targetType = cur?.TargetType ?? typeof(Control);
                            var ap = AvaloniaPropertyTypeConverter.FindPropertyOnType(targetType, pName);
                            if (ap != null)
                                cur = cur.PropertyEquals(ap, FerroTypeConverter.Convert(pVal, ap.PropertyType));
                        }
                        i = close + 1;
                        continue;
                    }
                }
                // Type name (possibly with prefix: local|Button or :is(Control))
                int tStart = i;
                while (i < s.Length && !char.IsWhiteSpace(s[i]) && s[i] is not ('.' or ':' or '#' or '[' or '>' or '/')) i++;
                var typeTok = s[tStart..i].Replace('|', ':');
                if (!string.IsNullOrEmpty(typeTok))
                {
                    var t = ResolveTypeName(typeTok, ctxEl, localAsm);
                    if (t != null)
                        cur = cur.OfType(t);
                }
            }
            return cur;
        }

        private static string Unquote(string s)
        {
            var t = s.Trim();
            if (t.Length >= 2 && ((t[0] == '\'' && t[^1] == '\'') || (t[0] == '"' && t[^1] == '"')))
                return t[1..^1];
            return t;
        }

        private static int FindFirstSpaceOutsideBraces(string s)
        {
            int depth = 0;
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '{') depth++;
                else if (c == '}') depth--;
                else if (char.IsWhiteSpace(c) && depth == 0) return i;
            }
            return -1;
        }

        private static int FindTopLevelEquals(string s)
        {
            int depth = 0;
            bool inSingle = false, inDouble = false;
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '\'' && !inDouble) inSingle = !inSingle;
                else if (c == '"' && !inSingle) inDouble = !inDouble;
                else if (!inSingle && !inDouble)
                {
                    if (c == '{') depth++;
                    else if (c == '}') depth--;
                    else if (c == '=' && depth == 0) return i;
                }
            }
            return -1;
        }

        private static List<string> SplitTopLevel(string s, char sep)
        {
            var res = new List<string>();
            int depth = 0, start = 0;
            bool inSingle = false, inDouble = false;
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '\\' && i + 1 < s.Length) { i++; continue; }
                if (c == '\'' && !inDouble) inSingle = !inSingle;
                else if (c == '"' && !inSingle) inDouble = !inDouble;
                else if (!inSingle && !inDouble)
                {
                    if (c == '{' || c == '(' || c == '[') depth++;
                    else if (c == '}' || c == ')' || c == ']') depth--;
                    else if (c == sep && depth == 0) { res.Add(s[start..i]); start = i + 1; }
                }
            }
            res.Add(s[start..]);
            return res;
        }

        private static object? ResolveStaticMember(string expr, XElement ctxEl, Assembly? localAsm)
        {
            int dot = expr.LastIndexOf('.');
            if (dot <= 0) return null;
            var typeName = expr[..dot];
            var member = expr[(dot + 1)..];
            var t = ResolveTypeName(typeName, ctxEl, localAsm);
            if (t == null) return null;
            var pi = t.GetProperty(member, BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
            if (pi != null) return pi.GetValue(null);
            var fi = t.GetField(member, BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
            if (fi != null) return fi.GetValue(null);
            return null;
        }

        private static Type? ResolveOwnerTypeForAttribute(XAttribute attr, string ownerName, XElement ctxEl, Assembly? localAsm)
        {
            if (attr.Name.Namespace != XNamespace.None)
                return ResolveClrType(attr.Name.NamespaceName, ownerName, localAsm);
            return ResolveTypeName(ownerName, ctxEl, localAsm);
        }

        private static AvaloniaProperty? FindAttachedProperty(string ownerName, string propName, XElement ctxEl, Assembly? localAsm)
        {
            var ownerType = ctxEl.Name.Namespace != XNamespace.None && ctxEl.Name.NamespaceName.StartsWith("clr-namespace:", StringComparison.Ordinal)
                ? ResolveClrType(ctxEl.Name.NamespaceName, ownerName, localAsm) ?? FindTypeByShortName(ownerName, localAsm)
                : ResolveTypeName(ownerName, ctxEl, localAsm);
            if (ownerType == null) return null;
            return AvaloniaPropertyTypeConverter.FindPropertyOnType(ownerType, propName);
        }

        private static Type? ResolveElementType(XElement el, Assembly? localAsm, string? typeArgsStr = null)
        {
            var ns = el.Name.NamespaceName;
            var local = el.Name.LocalName;
            if (!string.IsNullOrWhiteSpace(typeArgsStr))
            {
                var argNames = SplitTopLevel(typeArgsStr, ',').Select(a => a.Trim()).Where(a => a.Length > 0).ToArray();
                if (argNames.Length > 0)
                {
                    var genDef = ResolveClrType(ns, $"{local}`{argNames.Length}", localAsm)
                        ?? ResolveClrType(ns, $"{local}Extension`{argNames.Length}", localAsm);
                    if (genDef != null && genDef.IsGenericTypeDefinition)
                    {
                        var argTypes = argNames.Select(a => ResolveTypeName(a, el, localAsm)).ToArray();
                        if (argTypes.All(t => t != null))
                            return genDef.MakeGenericType(argTypes!);
                    }
                }
            }
            return ResolveClrType(ns, local, localAsm)
                ?? ResolveClrType(ns, local + "Extension", localAsm)
                ?? ResolveClrType(ns, local + "`1", localAsm);
        }

        private static Type? ResolveClrType(string ns, string local, Assembly? localAsm)
        {
            if (ns == "https://github.com/avaloniaui" && local == "Binding")
                return typeof(ReflectionBinding);
            if (ns == XamlNs.NamespaceName)
            {
                return local switch
                {
                    "String" => typeof(string),
                    "Int32" => typeof(int),
                    "Int64" => typeof(long),
                    "Double" => typeof(double),
                    "Single" => typeof(float),
                    "Boolean" => typeof(bool),
                    "Decimal" => typeof(decimal),
                    "Object" => typeof(object),
                    _ => FindTypeByShortName(local, localAsm),
                };
            }
            if (ns.StartsWith("clr-namespace:", StringComparison.Ordinal))
            {
                var spec = ns["clr-namespace:".Length..];
                var parts = spec.Split(';');
                var clrNs = parts[0].Trim();
                var asmPart = parts.FirstOrDefault(p => p.StartsWith("assembly=", StringComparison.Ordinal));
                var asmName = asmPart?["assembly=".Length..].Trim();
                var full = string.IsNullOrEmpty(clrNs) ? local : $"{clrNs}.{local}";
                var targetAsm = !string.IsNullOrEmpty(asmName)
                    ? AppDomain.CurrentDomain.GetAssemblies().FirstOrDefault(a => string.Equals(a.GetName().Name, asmName, StringComparison.OrdinalIgnoreCase))
                    : localAsm;
                return targetAsm?.GetType(full) ?? FindTypeByFullName(full);
            }
            if (ns.StartsWith("using:", StringComparison.Ordinal))
            {
                var clrNs = ns["using:".Length..].Trim();
                return FindTypeByFullName($"{clrNs}.{local}");
            }
            return FindTypeByShortName(local, localAsm);
        }

        internal static Type? ResolveTypeName(string prefixed, XElement ctxEl, Assembly? localAsm)
        {
            var trimmed = prefixed.Trim();
            int colon = trimmed.IndexOf(':');
            if (colon > 0)
            {
                var prefix = trimmed[..colon];
                var local = trimmed[(colon + 1)..];
                var xns = ctxEl.GetNamespaceOfPrefix(prefix);
                if (xns != null) return ResolveClrType(xns.NamespaceName, local, localAsm);
                return FindTypeByShortName(local, localAsm);
            }
            return FindTypeByShortName(trimmed, localAsm);
        }

        private static Type? FindTypeByFullName(string fullName)
        {
            if (s_typeCache.TryGetValue(fullName, out var cached)) return cached;
            foreach (var asm in AppDomain.CurrentDomain.GetAssemblies())
            {
                var t = asm.GetType(fullName, throwOnError: false);
                if (t != null) { s_typeCache[fullName] = t; return t; }
            }
            s_typeCache[fullName] = null;
            return null;
        }

        internal static Type? FindTypeByShortNamePublic(string shortName, Assembly? localAsm)
            => FindTypeByShortName(shortName, localAsm);

        private static Type? FindTypeByShortName(string shortName, Assembly? localAsm)
        {
            var key = $"short:{localAsm?.GetName().Name}:{shortName}";
            if (s_typeCache.TryGetValue(key, out var cached)) return cached;

            string[] preferredNamespaces =
            [
                "Avalonia.Controls",
                "Avalonia.Controls.Primitives",
                "Avalonia.Controls.Presenters",
                "Avalonia.Controls.Shapes",
                "Avalonia.Controls.Documents",
                "Avalonia.Layout",
                "Avalonia.Styling",
                "Avalonia.Media",
                "Avalonia.Data",
                "Avalonia.Data.Converters",
                "Avalonia.Markup.Xaml.Styling",
                "Avalonia.Markup.Xaml.Templates",
                "Avalonia.Markup.Xaml.MarkupExtensions",
                "Avalonia.Themes.Fluent",
                "Avalonia.Themes.Simple",
                "Avalonia.Animation",
                "Avalonia.Input",
                "Avalonia.Input.GestureRecognizers",
                "Avalonia",
            ];

            var asms = AppDomain.CurrentDomain.GetAssemblies()
                .Where(a => !a.IsDynamic)
                .OrderByDescending(a => a == localAsm)
                .ThenByDescending(a => a.GetName().Name?.StartsWith("Avalonia", StringComparison.Ordinal) == true)
                .ToList();

            Type? Search(IList<Assembly> list)
            {
                foreach (var ns in preferredNamespaces)
                {
                    var fn = $"{ns}.{shortName}";
                    for (int i = 0; i < list.Count; i++)
                    {
                        var t = list[i].GetType(fn, throwOnError: false);
                        if (t != null) return t;
                    }
                }
                for (int i = 0; i < list.Count; i++)
                {
                    Type[] types;
                    try { types = list[i].GetExportedTypes(); } catch { continue; }
                    for (int j = 0; j < types.Length; j++)
                    {
                        if (types[j].Name == shortName) return types[j];
                    }
                }
                return null;
            }

            var found = Search(asms);
            if (found != null)
            {
                s_typeCache[key] = found;
                return found;
            }

            // Lazily load known Avalonia satellite assemblies and referenced assemblies not yet loaded by CLR
            var loadedNames = new HashSet<string>(asms.Select(a => a.GetName().Name ?? ""), StringComparer.OrdinalIgnoreCase);
            var newlyLoaded = new List<Assembly>();
            string[] knownSatellites =
            [
                "Avalonia.Themes.Fluent",
                "Avalonia.Themes.Simple",
                "Avalonia.Controls.ColorPicker",
                "Avalonia.Fonts.Inter",
                "FerroUI.Avalonia.Themes.Extras",
            ];
            var candidates = new List<AssemblyName>();
            foreach (var s in knownSatellites)
                candidates.Add(new AssemblyName(s));
            if (localAsm != null)
            {
                try { candidates.AddRange(localAsm.GetReferencedAssemblies()); } catch { }
            }
            var entry = Assembly.GetEntryAssembly();
            if (entry != null && entry != localAsm)
            {
                try { candidates.AddRange(entry.GetReferencedAssemblies()); } catch { }
            }

            foreach (var cand in candidates)
            {
                if (string.IsNullOrEmpty(cand.Name) || !loadedNames.Add(cand.Name)) continue;
                try
                {
                    var loaded = Assembly.Load(cand);
                    newlyLoaded.Add(loaded);
                }
                catch { }
            }

            if (newlyLoaded.Count > 0)
            {
                found = Search(newlyLoaded);
                if (found != null)
                {
                    s_typeCache[key] = found;
                    return found;
                }
            }

            return null;
        }

        private static object? CreateInstance(Type type, Uri? baseUri, XElement el, ParseContext ctx)
        {
            var ctor = type.GetConstructor(Type.EmptyTypes);
            if (ctor != null) return ctor.Invoke(null);
            var uriCtor = type.GetConstructor(new[] { typeof(Uri) });
            if (uriCtor != null) return uriCtor.Invoke(new object?[] { baseUri });
            var spCtor = type.GetConstructor(new[] { typeof(IServiceProvider) });
            if (spCtor != null) return spCtor.Invoke(new object?[] { new XamlServiceProvider(ctx, el, null, null) });
            return Activator.CreateInstance(type, nonPublic: true);
        }

        private static bool TryParseNthExpression(string expr, out int step, out int offset)
        {
            step = 0;
            offset = 0;
            var s = expr.Replace(" ", "").ToLowerInvariant();
            if (string.IsNullOrEmpty(s)) return false;
            if (s == "odd") { step = 2; offset = 1; return true; }
            if (s == "even") { step = 2; offset = 0; return true; }
            int nIdx = s.IndexOf('n');
            if (nIdx < 0)
            {
                return int.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture, out offset);
            }
            var aStr = s[..nIdx];
            var bStr = s[(nIdx + 1)..];
            step = aStr switch
            {
                "" or "+" => 1,
                "-" => -1,
                _ => int.TryParse(aStr, NumberStyles.Integer, CultureInfo.InvariantCulture, out var a) ? a : 0,
            };
            if (!string.IsNullOrEmpty(bStr))
                int.TryParse(bStr, NumberStyles.Integer, CultureInfo.InvariantCulture, out offset);
            return true;
        }

        private sealed class SimpleTypeDescriptorContext(IServiceProvider sp) : ITypeDescriptorContext
        {
            public IContainer? Container => null;
            public object? Instance => null;
            public PropertyDescriptor? PropertyDescriptor => null;
            public object? GetService(Type serviceType) => sp.GetService(serviceType);
            public void OnComponentChanged() { }
            public bool OnComponentChanging() => true;
        }
    }
}

namespace Avalonia.Markup.Xaml.Styling
{
    /// <summary>The styles of another file, loaded when something asks for them.</summary>
    public partial class StyleInclude
    {
        private readonly Uri? _baseUri;
        private IStyle[]? _loaded;
        private bool _isLoading;
        private IResourceHost? _owner;

        public StyleInclude(Uri? baseUri) => _baseUri = baseUri;
        public StyleInclude(IServiceProvider? serviceProvider) : this((serviceProvider?.GetService(typeof(IUriContext)) as IUriContext)?.BaseUri) { }

        internal IStyle? LoadedStyle { get => _loaded?[0]; set => _loaded = value != null ? [value] : null; }
        public Uri? Source { get; set; }
        public IStyle Loaded => Styles[0];
        IReadOnlyList<IStyle> IStyle.Children => Styles;

        private IStyle[] Styles
        {
            get
            {
                if (_loaded != null) return _loaded;
                if (_isLoading) throw new InvalidOperationException($"The style {Source} includes itself.");
                _isLoading = true;
                try { _loaded = [(IStyle)AvaloniaXamlLoader.Load(Source ?? throw new InvalidOperationException("StyleInclude.Source must be set."), _baseUri)]; }
                finally { _isLoading = false; }
                return _loaded;
            }
        }

        private IResourceProvider? Provider => _isLoading ? null : Loaded as IResourceProvider;

        public IResourceHost? Owner => _owner;
        public event EventHandler? OwnerChanged;
        bool IResourceNode.HasResources => Provider?.HasResources == true;
        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            _owner = owner;
            Provider?.AddOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (!ReferenceEquals(_owner, owner)) return;
            _owner = null;
            Provider?.RemoveOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            value = null;
            return Provider?.TryGetResource(key, theme, out value) == true;
        }
    }

    /// <summary>The resources of another file, loaded when something asks for them.</summary>
    public partial class ResourceInclude
    {
        private readonly Uri? _baseUri;
        private bool _isLoading;
        private IResourceHost? _owner;

        public ResourceInclude(Uri? baseUri) => _baseUri = baseUri;
        public ResourceInclude(IServiceProvider? serviceProvider) : this((serviceProvider?.GetService(typeof(IUriContext)) as IUriContext)?.BaseUri) { }

        internal IResourceDictionary? LoadedDictionary { get; set; }
        public Uri? Source { get; set; }

        public IResourceDictionary Loaded
        {
            get
            {
                if (LoadedDictionary != null) return LoadedDictionary;
                if (_isLoading) throw new InvalidOperationException($"The dictionary {Source} includes itself.");
                _isLoading = true;
                try { return LoadedDictionary = (IResourceDictionary)AvaloniaXamlLoader.Load(Source ?? throw new InvalidOperationException("ResourceInclude.Source must be set."), _baseUri); }
                finally { _isLoading = false; }
            }
        }

        private IResourceProvider? Provider => _isLoading ? null : Loaded;

        public IResourceHost? Owner => _owner;
        public event EventHandler? OwnerChanged;
        bool IResourceNode.HasResources => Provider?.HasResources == true;
        ThemeVariant? IThemeVariantProvider.Key { get; set; }

        void IResourceProvider.AddOwner(IResourceHost owner)
        {
            _owner = owner;
            Provider?.AddOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        void IResourceProvider.RemoveOwner(IResourceHost owner)
        {
            if (!ReferenceEquals(_owner, owner)) return;
            _owner = null;
            Provider?.RemoveOwner(owner);
            OwnerChanged?.Invoke(this, EventArgs.Empty);
        }

        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            value = null;
            return Provider?.TryGetResource(key, theme, out value) == true;
        }
    }

    public partial class MergeResourceInclude
    {
        public MergeResourceInclude(Uri? baseUri) : base(baseUri) { }
        public MergeResourceInclude(IServiceProvider? serviceProvider) : base(serviceProvider) { }
    }
}

namespace Avalonia.Markup.Xaml
{
    internal interface ISetterTargetTypeProvider
    {
        Type? SetterTargetType { get; }
    }

    internal sealed class FerroDeferredContent(Func<IServiceProvider?, object?> build) : IDeferredContent
    {
        public object Build(IServiceProvider? serviceProvider) => build(serviceProvider)!;
    }
}

