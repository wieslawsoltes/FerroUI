#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Xml;
using System.Xml.Linq;
using Avalonia.Controls;
using Avalonia.Data;
using Avalonia.Data.Converters;
using Avalonia.Markup.Xaml.Styling;
using Avalonia.Media;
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

            // Fallback: check adjacent file on disk (useful during development & ControlCatalog validation)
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
    }

    public static partial class AvaloniaRuntimeXamlLoader
    {
        public static object Load(string xaml, Assembly? localAssembly = null, object? rootInstance = null, Uri? uri = null, bool designMode = false)
        {
            if (rootInstance != null)
            {
                FerroXamlEngine.Populate(xaml, rootInstance, null, uri, localAssembly);
                return rootInstance;
            }
            return FerroXamlEngine.Parse(xaml, null, uri, localAssembly)
                ?? throw new InvalidOperationException("Failed to parse runtime XAML.");
        }

        public static T Parse<T>(string xaml, Assembly? localAssembly = null)
            => (T)Load(xaml, localAssembly);

        public static object Parse(string xaml, Assembly? localAssembly = null)
            => Load(xaml, localAssembly);
    }

    /// <summary>
    /// Real Avalonia XAML parser & object graph materializer batched inside FerroUI's
    /// shared-memory command ring (`FerroSharedRing.BeginBatch()`).
    /// Supports x:Class, x:Name, NameScope, property elements, attached properties,
    /// {Binding}, {CompiledBinding}, {TemplateBinding}, {StaticResource}, {DynamicResource},
    /// {x:Static}, {x:Type}, {x:Null}, Styles, Setters, ResourceDictionaries, StyleInclude,
    /// ResourceInclude, and event wiring.
    /// </summary>
    internal static class FerroXamlEngine
    {
        private static readonly XNamespace XamlNs = "http://schemas.microsoft.com/winfx/2006/xaml";
        private static readonly System.Collections.Concurrent.ConcurrentDictionary<string, Type?> s_typeCache = new(StringComparer.Ordinal);

        public static object? Parse(string xaml, IServiceProvider? sp = null, Uri? baseUri = null, Assembly? localAsm = null)
        {
            var doc = XDocument.Parse(xaml, LoadOptions.PreserveWhitespace);
            if (doc.Root == null) return null;

            IDisposable? ringBatch = FerroNative.IsAvailable ? FerroSharedRing.GetOrInit().BeginBatch() : null;
            try
            {
                var scope = new NameScope();
                return MaterializeElement(doc.Root, rootInstance: null, rootOwner: null, scope, baseUri, localAsm);
            }
            finally
            {
                ringBatch?.Dispose();
            }
        }

        public static void Populate(string xaml, object target, IServiceProvider? sp = null, Uri? baseUri = null, Assembly? localAsm = null)
        {
            var doc = XDocument.Parse(xaml, LoadOptions.PreserveWhitespace);
            if (doc.Root == null) return;

            IDisposable? ringBatch = FerroNative.IsAvailable ? FerroSharedRing.GetOrInit().BeginBatch() : null;
            try
            {
                var scope = new NameScope();
                if (target is StyledElement se)
                    NameScope.SetNameScope(se, scope);
                MaterializeElement(doc.Root, target, target, scope, baseUri, localAsm ?? target.GetType().Assembly);
                scope.Complete();
            }
            finally
            {
                ringBatch?.Dispose();
            }
        }

        private static object? MaterializeElement(XElement el, object? rootInstance, object? rootOwner, NameScope scope, Uri? baseUri, Assembly? localAsm)
        {
            object? instance = rootInstance;
            if (instance == null)
            {
                var type = ResolveElementType(el, localAsm);
                if (type == null) return null;
                instance = CreateInstance(type, baseUri);
                rootOwner ??= instance;
                if (instance is StyledElement se && NameScope.GetNameScope(se) == null)
                    NameScope.SetNameScope(se, scope);
            }

            if (instance is System.ComponentModel.ISupportInitialize init)
                init.BeginInit();

            // 1. Apply XML attributes
            foreach (var attr in el.Attributes())
            {
                if (attr.IsNamespaceDeclaration) continue;
                if (attr.Name.Namespace == XamlNs)
                {
                    if (attr.Name.LocalName == "Name")
                    {
                        scope.Register(attr.Value, instance);
                        if (instance is StyledElement se) se.Name = attr.Value;
                        WireNameField(rootOwner, attr.Value, instance);
                    }
                    continue;
                }
                if (attr.Name.NamespaceName.Contains("schemas.openxmlformats.org", StringComparison.Ordinal)
                    || attr.Name.NamespaceName.Contains("expression/blend", StringComparison.Ordinal))
                    continue;

                if (attr.Name.LocalName == "Name" && instance is StyledElement namedSe)
                {
                    namedSe.Name = attr.Value;
                    scope.Register(attr.Value, instance);
                    WireNameField(rootOwner, attr.Value, instance);
                    continue;
                }

                ApplyAttribute(instance, attr.Name.LocalName, attr.Value, rootOwner, scope, el, baseUri, localAsm);
            }

            // 2. Apply child elements & text content
            var contentChildren = new List<object>();
            foreach (var node in el.Nodes())
            {
                if (node is XElement childEl)
                {
                    var localName = childEl.Name.LocalName;
                    int dot = localName.IndexOf('.');
                    if (dot > 0)
                    {
                        var ownerName = localName[..dot];
                        var propName = localName[(dot + 1)..];
                        ApplyPropertyElement(instance, ownerName, propName, childEl, rootOwner, scope, baseUri, localAsm);
                    }
                    else
                    {
                        var childObj = MaterializeElement(childEl, null, rootOwner, scope, baseUri, localAsm);
                        if (childObj != null) contentChildren.Add(childObj);
                    }
                }
                else if (node is XText xt && !string.IsNullOrWhiteSpace(xt.Value))
                {
                    contentChildren.Add(xt.Value.Trim());
                }
            }

            if (contentChildren.Count > 0)
                AttachContentChildren(instance, contentChildren);

            if (instance is StyleInclude si && si.Source != null)
            {
                var loaded = TryLoadInclude(si.Source, baseUri);
                if (loaded is IStyle st) si.LoadedStyle = st;
            }
            else if (instance is ResourceInclude ri && ri.Source != null)
            {
                var loaded = TryLoadInclude(ri.Source, baseUri);
                if (loaded is IResourceDictionary rd) ri.LoadedDictionary = rd;
            }

            if (instance is System.ComponentModel.ISupportInitialize init2)
                init2.EndInit();

            return instance;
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

        private static void ApplyPropertyElement(object instance, string ownerName, string propName, XElement propEl, object? rootOwner, NameScope scope, Uri? baseUri, Assembly? localAsm)
        {
            var items = new List<object>();
            foreach (var child in propEl.Elements())
            {
                var keyAttr = child.Attribute(XamlNs + "Key");
                var val = MaterializeElement(child, null, rootOwner, scope, baseUri, localAsm);
                if (val != null)
                {
                    if (keyAttr != null)
                        items.Add(new KeyValuePair<object, object>(keyAttr.Value, val));
                    else
                        items.Add(val);
                }
            }

            // Check collection property on target
            var pi = instance.GetType().GetProperty(propName, BindingFlags.Public | BindingFlags.Instance);
            if (pi != null)
            {
                var existing = pi.CanRead ? pi.GetValue(instance) : null;
                if (existing is IDictionary dict)
                {
                    foreach (var it in items)
                    {
                        if (it is KeyValuePair<object, object> kv) dict[kv.Key] = kv.Value;
                    }
                    return;
                }
                if (existing is IResourceDictionary rdict)
                {
                    foreach (var it in items)
                    {
                        if (it is KeyValuePair<object, object> kv) rdict[kv.Key] = kv.Value;
                        else if (it is IResourceProvider rp) rdict.MergedDictionaries.Add(rp);
                    }
                    return;
                }
                if (existing is IList list)
                {
                    foreach (var it in items) list.Add(it);
                    return;
                }
                if (existing != null)
                {
                    var addMethod = existing.GetType().GetMethod("Add", new[] { items.FirstOrDefault()?.GetType() ?? typeof(object) })
                                    ?? existing.GetType().GetMethods().FirstOrDefault(m => m.Name == "Add" && m.GetParameters().Length == 1);
                    if (addMethod != null)
                    {
                        foreach (var it in items) addMethod.Invoke(existing, new[] { it });
                        return;
                    }
                }
                if (pi.CanWrite && items.Count == 1)
                {
                    pi.SetValue(instance, FerroTypeConverter.Convert(items[0], pi.PropertyType));
                    return;
                }
            }

            // Fallback: attached property element
            if (instance is AvaloniaObject ao && items.Count == 1)
            {
                var ap = FindAttachedProperty(ownerName, propName, localAsm);
                if (ap != null) ao.SetValue(ap, items[0]);
            }
        }

        private static void AttachContentChildren(object instance, List<object> children)
        {
            switch (instance)
            {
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
                case ItemsControl ic:
                    foreach (var c in children) ic.Items.Add(c);
                    return;
                case Styles styles:
                    foreach (var c in children)
                        if (c is IStyle st) styles.Add(st);
                    return;
                case ResourceDictionary rd:
                    foreach (var c in children)
                        if (c is IResourceProvider rp) rd.MergedDictionaries.Add(rp);
                    return;
                case TextBlock tb:
                    tb.Text = string.Concat(children.Select(c => c.ToString()));
                    return;
            }

            // Generic fallback: look for Children, Items, Content, Child, or Add()
            var t = instance.GetType();
            foreach (var name in new[] { "Content", "Child", "Text" })
            {
                var pi = t.GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
                if (pi != null && pi.CanWrite)
                {
                    pi.SetValue(instance, FerroTypeConverter.Convert(children[0], pi.PropertyType));
                    return;
                }
            }
            if (instance is IList list)
            {
                foreach (var c in children) list.Add(c);
            }
        }

        private static void ApplyAttribute(object instance, string name, string rawValue, object? rootOwner, NameScope scope, XElement ctxEl, Uri? baseUri, Assembly? localAsm)
        {
            if (name == "Classes" && instance is StyledElement styled)
            {
                foreach (var cls in rawValue.Split(' ', StringSplitOptions.RemoveEmptyEntries))
                    styled.Classes.Add(cls);
                return;
            }

            // Attached property syntax: Grid.Row="1"
            int dot = name.IndexOf('.');
            if (dot > 0 && instance is AvaloniaObject targetAo)
            {
                var ownerName = name[..dot];
                var propName = name[(dot + 1)..];
                var ap = FindAttachedProperty(ownerName, propName, localAsm);
                if (ap != null)
                {
                    var val = EvaluateValue(rawValue, ap.PropertyType, instance, scope, ctxEl, localAsm);
                    if (val is BindingBase bb) targetAo.Bind(ap, bb);
                    else targetAo.SetValue(ap, val);
                }
                return;
            }

            // Event handler wiring on rootOwner
            var ev = instance.GetType().GetEvent(name, BindingFlags.Public | BindingFlags.Instance);
            if (ev != null && rootOwner != null)
            {
                var handlerMethod = rootOwner.GetType().GetMethod(rawValue, BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
                if (handlerMethod != null && ev.EventHandlerType != null)
                {
                    var del = Delegate.CreateDelegate(ev.EventHandlerType, rootOwner, handlerMethod, throwOnBindFailure: false);
                    if (del != null) ev.AddEventHandler(instance, del);
                }
                return;
            }

            // AvaloniaProperty binding or value
            if (instance is AvaloniaObject ao)
            {
                var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(ao, name);
                if (ap != null)
                {
                    var val = EvaluateValue(rawValue, ap.PropertyType, instance, scope, ctxEl, localAsm);
                    if (val is BindingBase bb)
                    {
                        ao.Bind(ap, bb);
                        return;
                    }
                    ao.SetValue(ap, val);
                    return;
                }
            }

            // CLR property fallback
            var pi = instance.GetType().GetProperty(name, BindingFlags.Public | BindingFlags.Instance);
            if (pi != null && pi.CanWrite)
            {
                var val = EvaluateValue(rawValue, pi.PropertyType, instance, scope, ctxEl, localAsm);
                if (val is BindingBase bb && instance is AvaloniaObject bao)
                {
                    var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(bao, name);
                    if (ap != null) { bao.Bind(ap, bb); return; }
                }
                pi.SetValue(instance, FerroTypeConverter.Convert(val, pi.PropertyType));
            }
        }

        private static object? EvaluateValue(string rawValue, Type targetType, object instance, NameScope scope, XElement ctxEl, Assembly? localAsm)
        {
            var trimmed = rawValue.Trim();
            if (trimmed.StartsWith('{') && trimmed.EndsWith('}') && !trimmed.StartsWith("{}", StringComparison.Ordinal))
            {
                return ParseMarkupExtension(trimmed[1..^1].Trim(), targetType, instance, scope, ctxEl, localAsm);
            }
            if (trimmed.StartsWith("{}", StringComparison.Ordinal))
                trimmed = trimmed[2..];
            return FerroTypeConverter.Convert(trimmed, targetType);
        }

        private static object? ParseMarkupExtension(string expr, Type targetType, object instance, NameScope scope, XElement ctxEl, Assembly? localAsm)
        {
            int space = expr.IndexOf(' ');
            string kind = space < 0 ? expr : expr[..space];
            string rest = space < 0 ? string.Empty : expr[(space + 1)..].Trim();

            switch (kind)
            {
                case "x:Null":
                    return null;
                case "Binding":
                case "ReflectionBinding":
                case "CompiledBinding":
                    return ParseBindingExtension(rest, localAsm);
                case "TemplateBinding":
                {
                    var ap = AvaloniaPropertyRegistry.Instance.FindRegistered(typeof(Control), rest);
                    return new TemplateBinding(ap!);
                }
                case "StaticResource":
                case "DynamicResource":
                {
                    var key = rest.Trim('\'', '"');
                    if (instance is StyledElement se && se.TryFindResource(key, null, out var found))
                        return found;
                    if (FerroAppResourceRegistry.TryGetGlobalResource(key, null, out found))
                        return found;
                    return AvaloniaProperty.UnsetValue;
                }
                case "x:Type":
                    return ResolveTypeName(rest.Trim(), ctxEl, localAsm);
                case "x:Static":
                    return ResolveStaticMember(rest.Trim(), ctxEl, localAsm);
                default:
                    return rawValueFallback(expr, targetType);
            }
        }

        private static object? rawValueFallback(string expr, Type targetType) => FerroTypeConverter.Convert("{" + expr + "}", targetType);

        private static ReflectionBinding ParseBindingExtension(string rest, Assembly? localAsm)
        {
            var b = new ReflectionBinding();
            if (string.IsNullOrWhiteSpace(rest)) return b;

            var parts = SplitTopLevel(rest, ',');
            for (int i = 0; i < parts.Count; i++)
            {
                var part = parts[i].Trim();
                int eq = part.IndexOf('=');
                if (eq < 0)
                {
                    if (i == 0) b.Path = part;
                    continue;
                }
                var k = part[..eq].Trim();
                var v = part[(eq + 1)..].Trim().Trim('\'', '"');
                switch (k)
                {
                    case "Path": b.Path = v; break;
                    case "Mode": if (Enum.TryParse<BindingMode>(v, true, out var m)) b.Mode = m; break;
                    case "ElementName": b.ElementName = v; break;
                    case "StringFormat": b.StringFormat = v; break;
                    case "FallbackValue": b.FallbackValue = v; break;
                    case "TargetNullValue": b.TargetNullValue = v; break;
                    case "ConverterParameter": b.ConverterParameter = v; break;
                    case "RelativeSource":
                        if (v.Contains("Self", StringComparison.OrdinalIgnoreCase)) b.RelativeSource = new RelativeSource(RelativeSourceMode.Self);
                        else if (v.Contains("TemplatedParent", StringComparison.OrdinalIgnoreCase)) b.RelativeSource = new RelativeSource(RelativeSourceMode.TemplatedParent);
                        else b.RelativeSource = new RelativeSource(RelativeSourceMode.FindAncestor);
                        break;
                }
            }
            return b;
        }

        private static List<string> SplitTopLevel(string s, char sep)
        {
            var res = new List<string>();
            int depth = 0, start = 0;
            bool inQuotes = false;
            for (int i = 0; i < s.Length; i++)
            {
                char c = s[i];
                if (c == '\'' || c == '"') inQuotes = !inQuotes;
                else if (!inQuotes)
                {
                    if (c == '{') depth++;
                    else if (c == '}') depth--;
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
            var pi = t.GetProperty(member, BindingFlags.Public | BindingFlags.Static);
            if (pi != null) return pi.GetValue(null);
            var fi = t.GetField(member, BindingFlags.Public | BindingFlags.Static);
            if (fi != null) return fi.GetValue(null);
            return null;
        }

        private static AvaloniaProperty? FindAttachedProperty(string ownerName, string propName, Assembly? localAsm)
        {
            var ownerType = FindTypeByShortName(ownerName, localAsm);
            if (ownerType == null) return null;
            System.Runtime.CompilerServices.RuntimeHelpers.RunClassConstructor(ownerType.TypeHandle);
            var fi = ownerType.GetField(propName + "Property", BindingFlags.Public | BindingFlags.Static | BindingFlags.FlattenHierarchy);
            return fi?.GetValue(null) as AvaloniaProperty;
        }

        private static Type? ResolveElementType(XElement el, Assembly? localAsm)
        {
            var ns = el.Name.NamespaceName;
            var local = el.Name.LocalName;
            if (ns.StartsWith("clr-namespace:", StringComparison.Ordinal))
            {
                var spec = ns["clr-namespace:".Length..];
                var parts = spec.Split(';');
                var clrNs = parts[0].Trim();
                var asmPart = parts.FirstOrDefault(p => p.StartsWith("assembly=", StringComparison.Ordinal));
                var asmName = asmPart?["assembly=".Length..].Trim();
                var full = $"{clrNs}.{local}";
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

        private static Type? ResolveTypeName(string prefixed, XElement ctxEl, Assembly? localAsm)
        {
            int colon = prefixed.IndexOf(':');
            if (colon > 0)
            {
                var prefix = prefixed[..colon];
                var local = prefixed[(colon + 1)..];
                var xns = ctxEl.GetNamespaceOfPrefix(prefix);
                if (xns != null) return ResolveElementType(new XElement(xns + local), localAsm);
                return FindTypeByShortName(local, localAsm);
            }
            return FindTypeByShortName(prefixed, localAsm);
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

        private static Type? FindTypeByShortName(string shortName, Assembly? localAsm)
        {
            var key = $"short:{localAsm?.GetName().Name}:{shortName}";
            if (s_typeCache.TryGetValue(key, out var cached)) return cached;

            string[] preferredNamespaces =
            [
                "Avalonia.Controls",
                "Avalonia.Controls.Primitives",
                "Avalonia.Controls.Shapes",
                "Avalonia.Controls.Documents",
                "Avalonia.Layout",
                "Avalonia.Styling",
                "Avalonia.Media",
                "Avalonia.Data",
                "Avalonia.Data.Converters",
                "Avalonia.Markup.Xaml.Styling",
                "Avalonia.Markup.Xaml.Templates",
                "Avalonia.Themes.Fluent",
                "Avalonia.Themes.Simple",
                "Avalonia.Animation",
                "Avalonia",
            ];

            var asms = AppDomain.CurrentDomain.GetAssemblies()
                .Where(a => !a.IsDynamic)
                .OrderByDescending(a => a == localAsm)
                .ThenByDescending(a => a.GetName().Name?.StartsWith("Avalonia", StringComparison.Ordinal) == true)
                .ToArray();

            foreach (var ns in preferredNamespaces)
            {
                var fn = $"{ns}.{shortName}";
                foreach (var a in asms)
                {
                    var t = a.GetType(fn, throwOnError: false);
                    if (t != null) { s_typeCache[key] = t; return t; }
                }
            }

            foreach (var a in asms)
            {
                Type[] types;
                try { types = a.GetExportedTypes(); } catch { continue; }
                var t = types.FirstOrDefault(x => x.Name == shortName);
                if (t != null) { s_typeCache[key] = t; return t; }
            }

            s_typeCache[key] = null;
            return null;
        }

        private static object? CreateInstance(Type type, Uri? baseUri)
        {
            var ctor = type.GetConstructor(Type.EmptyTypes);
            if (ctor != null) return ctor.Invoke(null);
            var uriCtor = type.GetConstructor(new[] { typeof(Uri) });
            if (uriCtor != null) return uriCtor.Invoke(new object?[] { baseUri });
            var spCtor = type.GetConstructor(new[] { typeof(IServiceProvider) });
            if (spCtor != null) return spCtor.Invoke(new object?[] { null });
            return Activator.CreateInstance(type, nonPublic: true);
        }
    }
}

namespace Avalonia.Markup.Xaml.Styling
{
    public partial class StyleInclude
    {
        internal IStyle? LoadedStyle { get; set; }
        public StyleInclude(Uri? baseUri) { }
        public StyleInclude(IServiceProvider? serviceProvider) { }
        public Uri? Source { get; set; }
        public IStyle Loaded => LoadedStyle ?? new Style();
    }

    public partial class ResourceInclude
    {
        internal IResourceDictionary? LoadedDictionary { get; set; }
        public ResourceInclude(Uri? baseUri) { }
        public ResourceInclude(IServiceProvider? serviceProvider) { }
        public Uri? Source { get; set; }
        public IResourceDictionary Loaded => LoadedDictionary ?? new ResourceDictionary();
        public bool TryGetResource(object key, ThemeVariant? theme, out object? value)
        {
            if (LoadedDictionary != null) return LoadedDictionary.TryGetResource(key, theme, out value);
            value = null;
            return false;
        }
    }
}
