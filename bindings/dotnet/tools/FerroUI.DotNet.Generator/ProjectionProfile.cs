using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Configurable naming, packaging, resource, and signing identity for a generated .NET UI projection.
/// </summary>
internal sealed class ProjectionIdentity
{
    [JsonPropertyName("root_namespace")]
    public string RootNamespace { get; set; } = "FerroUI";

    [JsonPropertyName("assembly_prefix")]
    public string AssemblyPrefix { get; set; } = "FerroUI";

    [JsonPropertyName("support_prefix")]
    public string SupportPrefix { get; set; } = "FerroUI.DotNet";

    [JsonPropertyName("package_prefix")]
    public string PackagePrefix { get; set; } = "FerroUI.DotNet";

    [JsonPropertyName("solution_name")]
    public string SolutionName { get; set; } = "FerroUI.DotNet.slnx";

    [JsonPropertyName("type_prefix")]
    public string TypePrefix { get; set; } = "Ferro";

    [JsonPropertyName("assembly_version")]
    public string AssemblyVersion { get; set; } = "0.7.0.0";

    [JsonPropertyName("package_version")]
    public string PackageVersion { get; set; } = "0.7.0-preview.1";

    [JsonPropertyName("xml_namespace")]
    public string XmlNamespace { get; set; } = "https://github.com/ferroui";

    [JsonPropertyName("asset_scheme")]
    public string AssetScheme { get; set; } = "ferres";

    [JsonPropertyName("resources_blob")]
    public string ResourcesBlob { get; set; } = "!FerroResources";

    [JsonPropertyName("xaml_extension")]
    public string XamlExtension { get; set; } = ".axaml";

    [JsonPropertyName("resource_item")]
    public string ResourceItem { get; set; } = "FerroResource";

    [JsonPropertyName("compiled_xaml_namespace")]
    public string CompiledXamlNamespace { get; set; } = "CompiledFerroXaml";

    [JsonPropertyName("remote_protocol_define")]
    public string RemoteProtocolDefine { get; set; } = "FERRO_REMOTE_PROTOCOL";

    [JsonPropertyName("env_prefix")]
    public string EnvPrefix { get; set; } = "FERROUI_";

    [JsonPropertyName("native_library")]
    public string NativeLibrary { get; set; } = "ferroui_dotnet";

    [JsonPropertyName("native_symbol_prefix")]
    public string NativeSymbolPrefix { get; set; } = "ferro_dotnet_";

    [JsonPropertyName("abi_namespace_prefix")]
    public string AbiNamespacePrefix { get; set; } = "FerroUI.Abi";

    [JsonPropertyName("signing_key")]
    public string? SigningKey { get; set; } = "keys/FerroUIPublicKey.snk";

    [JsonPropertyName("signing_key_overrides")]
    public Dictionary<string, string> SigningKeyOverrides { get; set; } = new(StringComparer.Ordinal);

    [JsonPropertyName("public_keys_class")]
    public string PublicKeysClass { get; set; } = "FerroPublicKeys";

    [JsonPropertyName("public_key_const")]
    public string PublicKeyConst { get; set; } = "Primary";

    [JsonPropertyName("assembly_version_overrides")]
    public Dictionary<string, string> AssemblyVersionOverrides { get; set; } = new(StringComparer.Ordinal);

    [JsonPropertyName("extra_friend_assemblies")]
    public string[] ExtraFriendAssemblies { get; set; } = ["Controls.DataGrid"];

    [JsonPropertyName("exact_identifier_renames")]
    public Dictionary<string, string> ExactIdentifierRenames { get; set; } = new(StringComparer.Ordinal);

    public string AssemblyName(string suffix) => string.IsNullOrEmpty(suffix) ? AssemblyPrefix : $"{AssemblyPrefix}.{suffix}";
    public string Namespace(string sub) => string.IsNullOrEmpty(sub) ? RootNamespace : $"{RootNamespace}.{sub}";
    public string BaseObjectFullName => $"{RootNamespace}.{TypePrefix}Object";
    public string PropertyFullName => $"{RootNamespace}.{TypePrefix}Property";
    public string PropertyRegistryFullName => $"{RootNamespace}.{TypePrefix}PropertyRegistry";
    public string ListFullName => $"{RootNamespace}.Collections.{TypePrefix}List`1";
    public string LocatorFullName => $"{RootNamespace}.{TypePrefix}Locator";
    public string XamlLoaderFullName => $"{RootNamespace}.Markup.Xaml.{TypePrefix}XamlLoader";
    public string InteropNamespace => $"{SupportPrefix}.Interop";
    public string GeneratedNamespace => $"{SupportPrefix}.Generated";
    public string CratesNamespace => $"{SupportPrefix}.Crates";
    public string BackendsNamespace => $"{SupportPrefix}.Backends";
    public string ThemesExtrasNamespace => $"{SupportPrefix}.Themes";
    public string AbiStem => AssemblyPrefix.Replace('.', '_');
    public string SupportAbiStem => SupportPrefix.Replace('.', '_');

    public string? SigningKeyFor(string suffix)
        => SigningKeyOverrides.TryGetValue(suffix, out var specific) ? specific : SigningKey;

    public string AssemblyVersionFor(string suffix)
        => AssemblyVersionOverrides.TryGetValue(suffix, out var specific) ? specific : AssemblyVersion;
}

/// <summary>
/// Loaded projection profile pairing detected reference-metadata identity (<see cref="Source"/>)
/// with the configured output identity (<see cref="Target"/>).
/// </summary>
internal sealed class ProjectionProfile
{
    private static readonly JsonSerializerOptions s_json = new()
    {
        PropertyNameCaseInsensitive = true,
        ReadCommentHandling = JsonCommentHandling.Skip,
        AllowTrailingCommas = true,
    };

    [JsonPropertyName("schema_version")]
    public int SchemaVersion { get; set; } = 1;

    [JsonPropertyName("description")]
    public string Description { get; set; } = "";

    [JsonPropertyName("source")]
    public ProjectionIdentity? ConfiguredSource { get; set; }

    [JsonPropertyName("target")]
    public ProjectionIdentity Target { get; set; } = new();

    [JsonPropertyName("assemblies")]
    public string[] Assemblies { get; set; } =
    [
        "MicroCom",
        "Remote.Protocol",
        "Base",
        "Controls",
        "Markup",
        "Markup.Xaml",
        "Dialogs",
        "DesignerSupport",
        "Metal",
        "OpenGL",
        "Vulkan",
        "",
        "HarfBuzz",
        "Skia",
        "FreeDesktop",
        "FreeDesktop.AtSpi",
        "X11",
        "Wayland",
        "Win32.Automation",
        "Win32",
        "Native",
        "Desktop",
        "Headless",
        "LinuxFramebuffer",
        "Browser",
        "Themes.Fluent",
        "Themes.Simple",
        "Fonts.Inter",
        "Controls.ColorPicker",
    ];

    /// <summary>Active profile for the current generator run.</summary>
    public static ProjectionProfile Current { get; set; } = new();

    /// <summary>Source identity discovered from reference metadata (or configured explicitly).</summary>
    [JsonIgnore]
    public ProjectionIdentity Source { get; private set; } = new();

    /// <summary>Directory containing the profile JSON file, used for resolving relative signing key paths.</summary>
    [JsonIgnore]
    public string BaseDirectory { get; set; } = "";

    /// <summary>Projected UI API identifier stems discovered from reference metadata (stripped of Source.TypePrefix).</summary>
    [JsonIgnore]
    public HashSet<string> ProjectedApiSuffixes { get; } = new(StringComparer.Ordinal);

    /// <summary>Whether the source and target identities are identical (no symbol renaming needed).</summary>
    [JsonIgnore]
    public bool IsIdentity =>
        Source.RootNamespace == Target.RootNamespace
        && Source.AssemblyPrefix == Target.AssemblyPrefix
        && Source.TypePrefix == Target.TypePrefix
        && Source.XmlNamespace == Target.XmlNamespace
        && Source.AssetScheme == Target.AssetScheme
        && Source.ResourcesBlob == Target.ResourcesBlob;

    public static ProjectionProfile Load(string path)
    {
        var full = Path.GetFullPath(path);
        var profile = JsonSerializer.Deserialize<ProjectionProfile>(File.ReadAllText(full), s_json)
            ?? throw new InvalidDataException($"Could not parse projection profile: {full}");
        profile.BaseDirectory = Path.GetDirectoryName(full)!;
        profile.Source = profile.ConfiguredSource ?? new ProjectionIdentity
        {
            RootNamespace = profile.Target.RootNamespace,
            AssemblyPrefix = profile.Target.AssemblyPrefix,
            SupportPrefix = profile.Target.SupportPrefix,
            PackagePrefix = profile.Target.PackagePrefix,
            TypePrefix = profile.Target.TypePrefix,
            XmlNamespace = profile.Target.XmlNamespace,
            AssetScheme = profile.Target.AssetScheme,
            ResourcesBlob = profile.Target.ResourcesBlob,
            CompiledXamlNamespace = profile.Target.CompiledXamlNamespace,
            ResourceItem = profile.Target.ResourceItem,
            RemoteProtocolDefine = profile.Target.RemoteProtocolDefine,
            EnvPrefix = profile.Target.EnvPrefix,
            NativeLibrary = profile.Target.NativeLibrary,
            NativeSymbolPrefix = profile.Target.NativeSymbolPrefix,
            AbiNamespacePrefix = profile.Target.AbiNamespacePrefix,
        };
        return profile;
    }

    /// <summary>
    /// Auto-detects the source metadata identity (assembly prefix, root namespace, base object prefix,
    /// XML namespace, asset scheme, and resource markers) directly from the loaded reference assemblies.
    /// </summary>
    public void DetectSource(IReadOnlyDictionary<string, string> refDlls, MetadataLoadContext mlc)
    {
        if (ConfiguredSource is not null)
        {
            Source = ConfiguredSource;
            return;
        }

        var baseEntry = refDlls.FirstOrDefault(static kv => kv.Key.EndsWith(".Base", StringComparison.Ordinal));
        if (string.IsNullOrEmpty(baseEntry.Key))
            return;

        var root = baseEntry.Key[..^".Base".Length];
        var baseAsm = mlc.LoadFromAssemblyPath(baseEntry.Value);
        var styled = baseAsm.GetType($"{root}.StyledElement");
        var baseObjName = styled?.BaseType?.Name ?? $"{root}Object";
        var typePrefix = baseObjName.EndsWith("Object", StringComparison.Ordinal) ? baseObjName[..^"Object".Length] : root;

        string xmlNs = Target.XmlNamespace;
        foreach (var ca in baseAsm.GetCustomAttributesData())
        {
            if (ca.AttributeType.Name == "XmlnsDefinitionAttribute" && ca.ConstructorArguments.Count > 0 && ca.ConstructorArguments[0].Value is string uri && !string.IsNullOrEmpty(uri))
            {
                xmlNs = uri;
                break;
            }
        }

        string assetScheme = DetectAssetScheme(refDlls, root) ?? Target.AssetScheme;
        string upper = typePrefix.ToUpperInvariant();

        Source = new ProjectionIdentity
        {
            RootNamespace = root,
            AssemblyPrefix = root,
            SupportPrefix = Target.SupportPrefix,
            PackagePrefix = root,
            TypePrefix = typePrefix,
            XmlNamespace = xmlNs,
            AssetScheme = assetScheme,
            ResourcesBlob = $"!{typePrefix}Resources",
            XamlExtension = ".axaml",
            ResourceItem = $"{typePrefix}Resource",
            CompiledXamlNamespace = $"Compiled{typePrefix}Xaml",
            RemoteProtocolDefine = $"{upper}_REMOTE_PROTOCOL",
            EnvPrefix = $"{upper}_",
            NativeLibrary = Target.NativeLibrary,
            NativeSymbolPrefix = Target.NativeSymbolPrefix,
            AbiNamespacePrefix = Target.AbiNamespacePrefix,
        };
    }

    /// <summary>Records all API identifier stems from reference metadata that carry Source.TypePrefix so cross-profile rewrites stay exact.</summary>
    public void CollectProjectedApiIdentifiers(IEnumerable<Assembly> assemblies)
    {
        var prefix = Source.TypePrefix;
        if (string.IsNullOrEmpty(prefix)) return;

        void Record(string name)
        {
            var clean = name.Split('`')[0];
            if (clean.Contains(prefix, StringComparison.Ordinal))
                ProjectedApiSuffixes.Add(clean);
        }

        foreach (var asm in assemblies)
        {
            Type[] types;
            try { types = asm.GetTypes(); }
            catch (ReflectionTypeLoadException ex) { types = ex.Types.Where(static t => t != null).ToArray()!; }
            foreach (var t in types)
            {
                Record(t.Name);
                const BindingFlags Flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
                foreach (var m in t.GetMembers(Flags)) Record(m.Name);
            }
        }
    }

    private static string? DetectAssetScheme(IReadOnlyDictionary<string, string> refDlls, string root)
    {
        foreach (var key in new[] { $"{root}.Fonts.Inter", $"{root}.Base" })
        {
            if (!refDlls.TryGetValue(key, out var dllPath) || !File.Exists(dllPath)) continue;
            using var fs = File.OpenRead(dllPath);
            using var pe = new PEReader(fs);
            if (!pe.HasMetadata) continue;
            var reader = pe.GetMetadataReader();
            var needle = $"://{root}.";
            // Walk the #US heap safely by checking valid UserStringHandle offsets via IL ldstr tokens or direct heap scan.
            foreach (var handle in reader.MethodDefinitions)
            {
                var method = reader.GetMethodDefinition(handle);
                if (method.RelativeVirtualAddress == 0) continue;
                var body = pe.GetMethodBody(method.RelativeVirtualAddress);
                var il = body.GetILBytes();
                if (il is null) continue;
                for (int i = 0; i + 4 < il.Length; i++)
                {
                    if (il[i] == 0x72) // ldstr
                    {
                        int token = BitConverter.ToInt32(il, i + 1);
                        if ((token >>> 24) == 0x70)
                        {
                            try
                            {
                                var s = reader.GetUserString(System.Reflection.Metadata.Ecma335.MetadataTokens.UserStringHandle(token & 0x00FFFFFF));
                                var idx = s.IndexOf(needle, StringComparison.Ordinal);
                                if (idx > 0 && s[..idx].All(char.IsAsciiLetterLower))
                                    return s[..idx];
                            }
                            catch { }
                        }
                    }
                }
            }
        }
        return null;
    }

    public string SourceAssembly(string suffix) => Source.AssemblyName(suffix);
    public string TargetAssembly(string suffix) => Target.AssemblyName(suffix);
    public string[] SourceAssemblies => Assemblies.Select(SourceAssembly).ToArray();
    public string[] TargetAssemblies => Assemblies.Select(TargetAssembly).ToArray();

    public string SuffixOfSourceAssembly(string sourceAsm)
        => sourceAsm == Source.AssemblyPrefix ? "" : sourceAsm.StartsWith(Source.AssemblyPrefix + ".", StringComparison.Ordinal) ? sourceAsm[(Source.AssemblyPrefix.Length + 1)..] : sourceAsm;

    public string MapAssemblyToTarget(string sourceAsm)
    {
        if (sourceAsm == Source.AssemblyPrefix) return Target.AssemblyPrefix;
        if (sourceAsm.StartsWith(Source.AssemblyPrefix + ".", StringComparison.Ordinal))
            return Target.AssemblyPrefix + sourceAsm[Source.AssemblyPrefix.Length..];
        if (sourceAsm.StartsWith(Source.SupportPrefix + ".", StringComparison.Ordinal))
            return Target.SupportPrefix + sourceAsm[Source.SupportPrefix.Length..];
        return sourceAsm;
    }

    public string MapAssemblyToSource(string targetAsm)
    {
        if (targetAsm == Target.AssemblyPrefix) return Source.AssemblyPrefix;
        if (targetAsm.StartsWith(Target.SupportPrefix + ".", StringComparison.Ordinal))
            return targetAsm;
        if (targetAsm.StartsWith(Target.AssemblyPrefix + ".", StringComparison.Ordinal))
            return Source.AssemblyPrefix + targetAsm[Target.AssemblyPrefix.Length..];
        return targetAsm;
    }

    public bool IsSourceNamespace(string? ns)
        => ns is not null && (ns == Source.RootNamespace || ns.StartsWith(Source.RootNamespace + ".", StringComparison.Ordinal));

    /// <summary>Maps a target-profile runtime type/member key back to the source metadata key for RuntimeKernelIndex matching.</summary>
    public string MapTypeKeyToSource(string targetKey)
    {
        if (IsIdentity) return targetKey;
        var sep = targetKey.IndexOf("::", StringComparison.Ordinal);
        if (sep >= 0)
            return MapTypeNameToSource(targetKey[..sep]) + "::" + MapMemberPartToSource(targetKey[(sep + 2)..]);
        return MapTypeNameToSource(targetKey);
    }

    public string MapTypeNameToSource(string typeName)
    {
        if (IsIdentity || string.IsNullOrEmpty(typeName)) return typeName;
        var mapped = typeName;
        if (mapped == Target.RootNamespace)
            mapped = Source.RootNamespace;
        else if (mapped.StartsWith(Target.RootNamespace + ".", StringComparison.Ordinal)
                 && !mapped.StartsWith(Target.SupportPrefix + ".", StringComparison.Ordinal)
                 && !mapped.StartsWith(Target.AbiNamespacePrefix + ".", StringComparison.Ordinal))
            mapped = Source.RootNamespace + mapped[Target.RootNamespace.Length..];

        // Map individual type segments (dot or + separated) whose names match Target.TypePrefix -> Source.TypePrefix
        var parts = mapped.Split('.');
        for (int i = 0; i < parts.Length; i++)
        {
            var nested = parts[i].Split('+');
            for (int j = 0; j < nested.Length; j++)
            {
                var arityIdx = nested[j].IndexOf('`');
                var stem = arityIdx >= 0 ? nested[j][..arityIdx] : nested[j];
                var tail = arityIdx >= 0 ? nested[j][arityIdx..] : "";
                nested[j] = MapApiIdentToSource(stem) + tail;
            }
            parts[i] = string.Join('+', nested);
        }
        return string.Join('.', parts);
    }

    private string MapMemberPartToSource(string part)
    {
        // Format examples: M:Name`0(Type1,Type2), P:Name, E:Name, F:Name, V:Name, .ctor(Type1)
        var paren = part.IndexOf('(');
        if (paren < 0)
        {
            var colon = part.IndexOf(':');
            if (colon >= 0) return part[..(colon + 1)] + MapApiIdentToSource(part[(colon + 1)..]);
            return MapApiIdentToSource(part);
        }
        var head = part[..paren];
        var close = part.LastIndexOf(')');
        var paramList = close > paren ? part[(paren + 1)..close] : "";
        var colonIdx = head.IndexOf(':');
        if (colonIdx >= 0)
        {
            var arityIdx = head.IndexOf('`', colonIdx + 1);
            var mName = arityIdx >= 0 ? head[(colonIdx + 1)..arityIdx] : head[(colonIdx + 1)..];
            var mTail = arityIdx >= 0 ? head[arityIdx..] : "";
            head = head[..(colonIdx + 1)] + MapApiIdentToSource(mName) + mTail;
        }
        if (string.IsNullOrEmpty(paramList)) return $"{head}()";
        var mappedParams = string.Join(",", paramList.Split(',').Select(MapSimpleParamTypeToSource));
        return $"{head}({mappedParams})";
    }

    private string MapSimpleParamTypeToSource(string paramType)
    {
        // Parameter types in RuntimeKernelIndex are normalized simple names (possibly with [] / ? / generics).
        var suffix = "";
        var core = paramType;
        while (core.EndsWith("[]", StringComparison.Ordinal) || core.EndsWith("?", StringComparison.Ordinal) || core.EndsWith("&", StringComparison.Ordinal) || core.EndsWith("*", StringComparison.Ordinal))
        {
            if (core.EndsWith("[]", StringComparison.Ordinal)) { suffix = "[]" + suffix; core = core[..^2]; }
            else { suffix = core[^1] + suffix; core = core[..^1]; }
        }
        var lt = core.IndexOf('<');
        if (lt >= 0 && core.EndsWith('>'))
        {
            var outer = MapApiIdentToSource(core[..lt]);
            var inner = string.Join(",", SplitGenericArgs(core[(lt + 1)..^1]).Select(MapSimpleParamTypeToSource));
            return $"{outer}<{inner}>{suffix}";
        }
        return MapApiIdentToSource(core) + suffix;
    }

    private static IEnumerable<string> SplitGenericArgs(string text)
    {
        int depth = 0, start = 0;
        for (int i = 0; i < text.Length; i++)
        {
            if (text[i] == '<') depth++;
            else if (text[i] == '>') depth--;
            else if (text[i] == ',' && depth == 0) { yield return text[start..i]; start = i + 1; }
        }
        yield return text[start..];
    }

    public string MapApiIdentToSource(string ident)
    {
        if (IsIdentity || string.IsNullOrEmpty(ident)) return ident;
        if (ident == Target.RootNamespace) return Source.RootNamespace;
        if (ident.Contains(Target.TypePrefix, StringComparison.Ordinal))
        {
            var candidate = ident.Replace(Target.TypePrefix, Source.TypePrefix, StringComparison.Ordinal);
            if (ProjectedApiSuffixes.Count == 0 || ProjectedApiSuffixes.Contains(candidate))
                return candidate;
        }
        var lowerTarget = Target.TypePrefix.ToLowerInvariant();
        var lowerSource = Source.TypePrefix.ToLowerInvariant();
        if (ident.Contains(lowerTarget, StringComparison.Ordinal))
        {
            var candidate = ident.Replace(lowerTarget, lowerSource, StringComparison.Ordinal);
            if (ProjectedApiSuffixes.Count == 0 || ProjectedApiSuffixes.Contains(candidate)
                || ident == lowerTarget + "Object" || ident == lowerTarget + "Property" || ident == lowerTarget + "Context" || ident == lowerTarget)
                return candidate;
        }
        return ident;
    }

    public string? ResolveSigningKeyPath(string suffix, string dotnetRoot)
    {
        var rel = Target.SigningKeyFor(suffix);
        if (string.IsNullOrWhiteSpace(rel)) return null;
        if (Path.IsPathRooted(rel)) return rel;
        var besideProfile = Path.Combine(BaseDirectory, rel);
        if (File.Exists(besideProfile)) return besideProfile;
        return Path.Combine(dotnetRoot, rel);
    }

    public string? ReadSigningKeyHex(string suffix, string dotnetRoot)
    {
        var path = ResolveSigningKeyPath(suffix, dotnetRoot);
        if (path is null || !File.Exists(path)) return null;
        return Convert.ToHexString(File.ReadAllBytes(path)).ToLowerInvariant();
    }
}
