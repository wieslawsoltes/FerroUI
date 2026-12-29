using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Text;
using System.Text.RegularExpressions;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Entry point for the FerroUI.DotNet projection and C ABI binding generator:
/// 1. Reads a configurable projection profile (`--profile`, default `bindings/dotnet/projection.json`)
///    controlling target packages, assemblies, namespaces, type prefixes, resource conventions, and signing keys.
/// 2. Reads `bindings/model/ferroui-api.json`, the full C ABI model, and `bindings/dotnet/model/ferroui-crates.json`.
/// 3. Generates complete C# partial API files, assembly metadata, ABI tables, and optional standalone project trees
///    (`--emit-projects --out <dir>`) merged with the handcrafted Runtime Kernel.
/// </summary>
internal static partial class Program
{
    private static Regex UsedNamespaceRegex(string rootNamespace)
        => new($@"^using (?:static )?(?:global::)?({Regex.Escape(rootNamespace)}[\w.]*);\n", RegexOptions.Multiline);

    /// <summary>The functions written in place whose members the package has: an internal constructor nobody calls is not in it.</summary>
    private static IEnumerable<string> Computed(string directory, AbiBinder binder, ProjectionProfile profile)
    {
        static string Plain(string written) => written.Replace("FerroAbi.CheckArgument(", "FerroAbi.Check(", StringComparison.Ordinal);
        var code = Plain(string.Concat(Directory.GetFiles(directory, "*.g.cs").Select(File.ReadAllText)));
        return binder.Computed.Where(one => code.Contains(Plain(ProjectionRewriter.Rewrite(one.Value, profile)), StringComparison.Ordinal)).Select(static one => one.Key);
    }

    private static int Main(string[] args)
    {
        string? referenceDir = null;
        string? sourceDir = null;
        string? repoRoot = null;
        string? profilePath = null;
        string? outDir = null;
        bool emitProjects = false;
        string? skiaDll = null;
        bool checkOnly = false;
        bool cratesOnly = false;
        bool factsOnly = Environment.GetEnvironmentVariable("FACTS") == "1";
        string? attributesOf = null;
        string? fullModel = null;
        bool reportOnly = false;
        string? linkedReport = Environment.GetEnvironmentVariable("LINKED");

        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--reference":
                case "--upstream": referenceDir = args[++i]; break;
                case "--source": sourceDir = args[++i]; break;
                case "--repo": repoRoot = args[++i]; break;
                case "--profile": profilePath = args[++i]; break;
                case "--out": outDir = args[++i]; break;
                case "--emit-projects": emitProjects = true; break;
                case "--skia": skiaDll = args[++i]; break;
                case "--check": checkOnly = true; break;
                case "--crates-only": cratesOnly = true; break;
                case "--facts": factsOnly = true; break;
                case "--full-model": fullModel = args[++i]; break;
                case "--bind-report": fullModel = args[++i]; reportOnly = true; break;
                case "--check-attributes": attributesOf = args[++i]; break;
                case "--check-references": return ReferenceCheck.Run(args[++i], referenceDir);
                default:
                    Console.Error.WriteLine($"Unknown argument: {args[i]}");
                    return 2;
            }
        }

        repoRoot ??= FindRepoRoot(AppContext.BaseDirectory);
        var dotnetRoot = Path.Combine(repoRoot, "bindings", "dotnet");
        var repoProfilePath = Path.Combine(dotnetRoot, "projection.json");
        var repoProfile = File.Exists(repoProfilePath) ? ProjectionProfile.Load(repoProfilePath) : new ProjectionProfile { BaseDirectory = dotnetRoot };
        var profile = profilePath is not null ? ProjectionProfile.Load(profilePath) : repoProfile;
        ProjectionProfile.Current = profile;

        var outputRoot = outDir is not null ? Path.GetFullPath(outDir) : dotnetRoot;
        bool isExternalOut = !string.Equals(Path.GetFullPath(outputRoot), Path.GetFullPath(dotnetRoot), StringComparison.OrdinalIgnoreCase);

        var factsPath = Path.Combine(dotnetRoot, "model", "properties.json");
        if (factsOnly)
        {
            var factsDlls = CollectAssemblies(Path.GetFullPath(referenceDir!));
            var coreDirF = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
            using var probeMlc = new MetadataLoadContext(new PathAssemblyResolver(Directory.GetFiles(coreDirF, "*.dll").Concat(factsDlls.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            profile.DetectSource(factsDlls, probeMlc);

            var known = PropertyFacts.Load(factsPath);
            var read = In("en-US").Without(In("pl-PL"));
            File.WriteAllText(factsPath, read.ToJson());
            File.WriteAllText(Path.Combine(dotnetRoot, "tests", $"{profile.Target.SupportPrefix}.Tests", "fresh.json"), read.FreshToJson());
            Console.WriteLine($"{read.Properties.Count} properties, {read.Overrides.Sum(o => o.Value.Count)} overridden defaults, {read.Unknown.Count} not known: {factsPath}");
            return 0;

            PropertyFacts In(string culture)
            {
                System.Globalization.CultureInfo.CurrentCulture = System.Globalization.CultureInfo.GetCultureInfo(culture);
                return PropertyFacts.Read(Path.GetFullPath(referenceDir!), profile.SourceAssemblies, known);
            }
        }

        if (attributesOf != null)
        {
            var (reference, ours) = (CollectAssemblies(Path.GetFullPath(referenceDir!)), CollectAssemblies(Path.GetFullPath(attributesOf)));
            var framework = Directory.GetFiles(Path.GetDirectoryName(typeof(object).Assembly.Location)!, "*.dll");
            using var first = new MetadataLoadContext(new PathAssemblyResolver(framework.Concat(reference.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            using var second = new MetadataLoadContext(new PathAssemblyResolver(framework.Concat(ours.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            profile.DetectSource(reference, first);
            int missing = 0;
            foreach (var suffix in profile.Assemblies)
            {
                var srcName = profile.SourceAssembly(suffix);
                var dstName = profile.TargetAssembly(suffix);
                if (reference.TryGetValue(srcName, out var one) && ours.TryGetValue(dstName, out var other))
                    missing += AttributeCheck.Run(first.LoadFromAssemblyPath(one), second.LoadFromAssemblyPath(other));
            }
            Console.WriteLine($"{missing} attributes are missing.");
            return missing == 0 ? 0 : 1;
        }

        var facts = PropertyFacts.Load(factsPath);

        if (cratesOnly)
        {
            var cratesIn = Path.Combine(dotnetRoot, "model", "ferroui-crates.json");
            var cratesOutOnly = Path.Combine(outputRoot, "src", $"{profile.Target.SupportPrefix}.Crates", "Generated", "FerroCrates.g.cs");
            int cratesStale = 0;
            if (!checkOnly)
            {
                CrateCatalogEmitter.Emit(cratesIn, cratesOutOnly, profile);
                Console.WriteLine($"Generated {cratesOutOnly}");
            }
            else
            {
                var tmp = Path.GetTempFileName();
                CrateCatalogEmitter.Emit(cratesIn, tmp, profile);
                var expected = File.ReadAllText(tmp);
                File.Delete(tmp);
                WriteOrCheck(cratesOutOnly, expected, true, ref cratesStale);
                if (cratesStale > 0) return 1;
            }
            return 0;
        }

        if (skiaDll is not null)
        {
            return GenerateSkiaSharp(repoRoot, skiaDll, profile, checkOnly);
        }

        if (referenceDir is null)
        {
            Console.Error.WriteLine("Usage: FerroUI.DotNet.Generator --reference <metadata-dlls-dir> [--profile <projection.json>] [--source <reference-src-dir>] [--repo <root>] [--full-model <api.json>] [--emit-projects --out <dir>] [--check] | --skia <SkiaSharp.dll> | --crates-only [--repo <root>] [--check]");
            return 2;
        }

        var modelPath = Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json");
        var cratesJson = Path.Combine(dotnetRoot, "model", "ferroui-crates.json");

        var ferroModel = FerroApiModel.Load(modelPath);
        ferroModel.ReadParts(File.ReadAllText(Path.Combine(dotnetRoot, "native", "src", "class_parts.rs")));
        int staleCount = 0;

        // 1. Load reference metadata assemblies and auto-detect source identity
        var refDlls = CollectAssemblies(referenceDir);
        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");

        // Probe base assembly to discover source prefix, root namespace, base object prefix, and reference public key.
        string detectedRoot;
        byte[] refPublicKey;
        using (var probeMlc = new MetadataLoadContext(new PathAssemblyResolver(coreDlls.Concat(refDlls.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib"))
        {
            profile.DetectSource(refDlls, probeMlc);
            repoProfile.DetectSource(refDlls, probeMlc);
            detectedRoot = profile.Source.AssemblyPrefix;
            refPublicKey = refDlls.TryGetValue($"{detectedRoot}.Base", out var baseDllPath) ? ReadAssemblyPublicKey(baseDllPath) : [];
        }

        var referenceSource = ResolveReferenceSourceDir(repoRoot, sourceDir, detectedRoot);
        if (referenceSource is not null && refPublicKey.Length > 0)
            SourceAssembly.AddMissing(refDlls, referenceSource, refPublicKey, profile);

        var resolver = new PathAssemblyResolver(coreDlls.Concat(refDlls.Values).Distinct(StringComparer.OrdinalIgnoreCase));
        using var mlc = new MetadataLoadContext(resolver, "System.Private.CoreLib");

        // Collect all projected API identifier names from reference metadata so cross-profile rewrites stay 100% exact.
        var loadedRefAsms = profile.SourceAssemblies.Where(refDlls.ContainsKey).Select(n => mlc.LoadFromAssemblyPath(refDlls[n])).ToList();
        profile.CollectProjectedApiIdentifiers(loadedRefAsms);
        repoProfile.CollectProjectedApiIdentifiers(loadedRefAsms);

        // If requested, emit complete standalone project workspace (solution, csprojs, props/targets, projected runtime kernel, signing keys)
        if (emitProjects)
        {
            ProjectFileEmitter.EmitWorkspace(repoRoot, repoProfile, profile, outputRoot);
            Console.WriteLine($"Emitted project workspace for profile '{profile.Target.AssemblyPrefix}' into {outputRoot}");
        }

        // 2. Emit FerroPublicKeys.g.cs (public key blobs for InternalsVisibleTo)
        var keysOut = Path.Combine(outputRoot, "src", $"{profile.Target.SupportPrefix}.Interop", "Generated", $"{profile.Target.PublicKeysClass}.g.cs");
        var keysSb = new StringBuilder();
        keysSb.AppendLine("// <auto-generated/>");
        keysSb.AppendLine($"namespace {profile.Target.InteropNamespace};");
        keysSb.AppendLine();
        keysSb.AppendLine($"public static class {profile.Target.PublicKeysClass}");
        keysSb.AppendLine("{");
        var primaryHex = profile.ReadSigningKeyHex("", dotnetRoot) ?? "";
        keysSb.AppendLine($"    public const string {profile.Target.PublicKeyConst} = \"{primaryHex}\";");
        foreach (var (suffix, _) in profile.Target.SigningKeyOverrides.OrderBy(static kv => kv.Key, StringComparer.Ordinal))
        {
            var overrideHex = profile.ReadSigningKeyHex(suffix, dotnetRoot) ?? primaryHex;
            var constName = suffix.Replace(".", "", StringComparison.Ordinal);
            keysSb.AppendLine($"    public const string {constName} = \"{overrideHex}\";");
        }
        keysSb.AppendLine("}");
        WriteOrCheck(keysOut, keysSb.ToString(), checkOnly, ref staleCount);

        // 3. Emit FerroCrates.g.cs
        var cratesOut = Path.Combine(outputRoot, "src", $"{profile.Target.SupportPrefix}.Crates", "Generated", "FerroCrates.g.cs");
        if (!checkOnly)
        {
            CrateCatalogEmitter.Emit(cratesJson, cratesOut, profile);
        }
        else
        {
            var tmp = Path.GetTempFileName();
            CrateCatalogEmitter.Emit(cratesJson, tmp, profile);
            var expected = File.ReadAllText(tmp);
            File.Delete(tmp);
            WriteOrCheck(cratesOut, expected, true, ref staleCount);
        }

        PlainCode.Context = mlc;
        var abi = fullModel != null ? AbiModel.Load(fullModel, repoRoot, BindReport.Crates) : null;
        var binders = new List<(string SourceAssembly, string TargetAssembly, string Directory, AbiBinder Binder)>();
        var bindTable = BindTable.Load(Path.Combine(dotnetRoot, "bind.json"), repoProfile);
        if (reportOnly) return BindReport.Run(abi!, repoRoot, loadedRefAsms);

        var guesses = new List<string>();
        var links = LinkedSource.Load(Path.Combine(dotnetRoot, "links.props"), Path.Combine(dotnetRoot, "whole.props"), referenceSource ?? "", repoProfile);
        var originals = new OriginalSource(Path.Combine(dotnetRoot, "originals.json"), referenceSource ?? "");
        var words = links.Words(dotnetRoot, repoProfile);
        foreach (Match code in Regex.Matches(File.ReadAllText(Path.Combine(dotnetRoot, "bind.json")), @": ""((?:=>|\{)(?:[^""\\]|\\.)*)""")) LinkedSource.Add(words, code.Groups[1].Value);
        foreach (var from in facts.Properties.Values.Select(static fact => fact.From).Concat(facts.Events.Values.Select(static fact => fact.From))) if (from != null) words.Add(from[(from.LastIndexOf('.') + 1)..]);
        var needed = new NeededSource(links.Needed, referenceSource ?? "", words);

        // Peer numbers from Controls runtime
        var peers = new RuntimeKernelIndex(repoProfile);
        peers.Add(Path.Combine(dotnetRoot, "src", repoProfile.TargetAssembly("Controls"), "Runtime", "Peers.g.cs"));
        int totalTypes = 0, totalMembers = 0, totalAssemblies = 0;

        // Scan existing handcrafted runtime files per assembly, mapping target names back to source metadata keys.
        var before = new List<(string Suffix, string SourceName, string TargetName, string Dll, Assembly Assembly, RuntimeKernelIndex Kernel)>();
        foreach (var suffix in profile.Assemblies)
        {
            var srcAsmName = profile.SourceAssembly(suffix);
            var repoAsmName = repoProfile.TargetAssembly(suffix);
            var dstAsmName = profile.TargetAssembly(suffix);
            var windowing = bindTable.Windowing.TryGetValue(srcAsmName, out var platforms) ? WindowingEmitter.Emit(platforms, profile) : null;
            if (windowing != null)
                WriteOrCheck(Path.Combine(outputRoot, "src", dstAsmName, "Generated", "Windowing.g.cs"), ProjectionRewriter.Rewrite(windowing, profile), checkOnly, ref staleCount);
            if (!refDlls.TryGetValue(srcAsmName, out var dllPath))
            {
                Console.WriteLine($"[SKIP] Reference assembly not found: {srcAsmName}");
                continue;
            }
            var kernel = RuntimeKernelIndex.ScanDirectory(Path.Combine(dotnetRoot, "src", repoAsmName, "Runtime"), repoProfile);
            if (windowing != null) kernel.Add(Microsoft.CodeAnalysis.CSharp.SyntaxFactory.ParseCompilationUnit(windowing));
            links.Declare(srcAsmName, kernel);
            var asm = mlc.LoadFromAssemblyPath(dllPath);
            needed.Give(srcAsmName, originals.Read(srcAsmName, kernel), kernel);
            before.Add((suffix, srcAsmName, dstAsmName, dllPath, asm, kernel));
        }

        needed.Namespaces = new(coreDlls, refDlls.Values, before.Select(static one => one.Kernel));

        // Fixed-point extraction of needed reference source members
        var written = new List<(RuntimeKernelIndex Kernel, ShimEmitter Emitter, string Types)>();
        int rounds = 0;
        var clock = System.Diagnostics.Stopwatch.StartNew();
        do
        {
            needed.IsChanged = false;
            rounds++;
            written.Clear();
            ShimEmitter.Restart();
            foreach (var (suffix, srcAsmName, _, _, asm, scanned) in before)
            {
                var kernel = scanned.Copy();
                var parts = needed.Declare(srcAsmName, kernel, key => asm.GetType(key) is not { } type ? "it is not in the package" : ShimEmitter.IsBaseObject(type) ? "a class of the property system" : null);
                var emitter = new ShimEmitter(srcAsmName, ferroModel, kernel, facts, bindTable, profile) { Library = Path.Combine(dotnetRoot, "native", "src"), Named = needed.Words, PeerNumbers = peers, Parts = parts, Mixed = needed.Mixed(srcAsmName) };
                if (abi != null) emitter.Bind(new AbiBinder(abi, emitter.FormatType, bindTable, profile));
                written.Add((kernel, emitter, emitter.EmitAssemblyTypes(asm)));
                needed.Take(srcAsmName, emitter);
            }
            if (!needed.IsChanged)
                foreach (var ((_, srcAsmName, _, _, asm, _), (_, emitter, _)) in before.Zip(written)) needed.Leave(srcAsmName, emitter, asm);
        }
        while (needed.IsChanged);
        Console.WriteLine($"The members of the reference source are known after {rounds} rounds, {clock.Elapsed.TotalSeconds:0.0} s.");

        var usedRegex = UsedNamespaceRegex(profile.Source.RootNamespace);
        var spaces = new HashSet<string>(StringComparer.Ordinal);
        foreach (var ((suffix, srcAsmName, dstAsmName, dllPath, asm, _), (kernel, emitter, types)) in before.Zip(written))
        {
            var genDir = Path.Combine(outputRoot, "src", dstAsmName, "Generated");
            foreach (var name in asm.GetExportedTypes().Select(static type => type.FullName!.Replace('+', '.')).Concat(kernel.DeclaredTypes)) spaces.UnionWith([name, name.LastIndexOf('.') is > 0 and var end ? name[..end] : name]);
            var space = "";
            foreach (Match head in Regex.Matches(types, @"^(?:namespace ([\w.]+)|    [\w ]*\b(?:class|struct|interface|enum) (\w+))", RegexOptions.Multiline))
                spaces.Add(head.Groups[1].Success ? space = head.Groups[1].Value : $"{space}.{head.Groups[2].Value}");

            // Members taken from reference source + whole-file projections
            var taken = needed.Write(srcAsmName)
                .Select(one => (Name: one.Name.Replace(profile.Source.TypePrefix, profile.Target.TypePrefix, StringComparison.Ordinal),
                                Code: ProjectionRewriter.Rewrite(usedRegex.Replace(one.Code, use => spaces.Contains(use.Groups[1].Value) ? use.Value : ""), profile))).ToList();
            foreach (var wholeRel in links.WholeFilesOf(srcAsmName))
            {
                var wholePath = Path.Combine(referenceSource ?? "", wholeRel);
                var outName = Path.GetFileNameWithoutExtension(wholeRel) + ".g.cs";
                var header = $"// <auto-generated>What the generator does not write of {wholeRel}</auto-generated>\n#nullable enable\n#pragma warning disable\n";
                var wholeCode = header + ProjectionRewriter.Rewrite(File.ReadAllText(wholePath), profile);
                taken.Add((outName, wholeCode));
            }
            foreach (var (name, code) in taken) WriteOrCheck(Path.Combine(genDir, "Originals", name), code, checkOnly, ref staleCount);
            foreach (var left in Directory.Exists(Path.Combine(genDir, "Originals")) ? Directory.GetFiles(Path.Combine(genDir, "Originals")) : [])
                if (!taken.Exists(one => one.Name == Path.GetFileName(left)))
                    if (checkOnly) staleCount++; else File.Delete(left);

            var fwds = ReadForwardedTypes(dllPath);
            var attrCode = ProjectionRewriter.Rewrite(emitter.EmitAssemblyAttributes(asm, fwds), profile);
            var typesCode = types;
            if (HasElements(suffix) && emitter.Binder is { } elements) typesCode = ElementBinder.Fill(typesCode, asm, elements, abi!, emitter.FormatType, bindTable, facts, profile);
            else typesCode = ElementBinder.WithAccessors(typesCode);
            typesCode = ElementBinder.WithoutSetters(typesCode, facts);
            var starts = emitter.EmitStarts(asm);
            if (suffix is "Base" or "Controls" or "Controls.ColorPicker" && emitter.Binder is { } forms)
            {
                var declared = new DeclaredProperties(File.ReadAllText(Path.Combine(dotnetRoot, "src", repoProfile.TargetAssembly("Base"), "Runtime", "ValueKinds.g.cs")),
                    name => before.Select(one => one.Assembly.GetType(name)).FirstOrDefault(static found => found != null), forms.Same, emitter.FormatType, profile);
                (typesCode, starts) = (declared.Write(typesCode), starts is null ? null : declared.Write(starts));
            }

            typesCode = ProjectionRewriter.Rewrite(typesCode, profile);
            if (starts != null) starts = ProjectionRewriter.Rewrite(starts, profile);

            WriteOrCheck(Path.Combine(genDir, "AssemblyInfo.g.cs"), attrCode, checkOnly, ref staleCount);
            WriteOrCheck(Path.Combine(genDir, $"{dstAsmName}.g.cs"), typesCode, checkOnly, ref staleCount);
            if (suffix is "Base" or "Controls" or "Controls.ColorPicker" && emitter.Binder is { } known)
                WriteOrCheck(Path.Combine(genDir, "FerroClasses.g.cs"), ProjectionRewriter.Rewrite(ElementBinder.EmitClasses(asm, known, ferroModel, emitter.FormatType, kernel.LinkedTypes, profile), profile), checkOnly, ref staleCount);
            if (starts != null) WriteOrCheck(Path.Combine(genDir, "Starts.g.cs"), starts, checkOnly, ref staleCount);

            emitter.Binder?.Used.UnionWith(bindTable.Calls.GetValueOrDefault(srcAsmName, []));
            if (emitter.Binder is { Used.Count: > 0 } binder) binders.Add((srcAsmName, dstAsmName, genDir, binder));
            totalAssemblies++;
            totalTypes += emitter.EmittedTypes;
            totalMembers += emitter.EmittedMembers;
            guesses.AddRange(emitter.Guessed);
            if (emitter.Binder?.InPlaceMembers > 0) Console.WriteLine($"{dstAsmName}: {emitter.Binder.InPlaceMembers} members are written in place");
            if (emitter.PlainMembers > 0) Console.WriteLine($"{dstAsmName}: {emitter.PlainMembers} members are plain");
            Console.WriteLine($"Generated {dstAsmName,-32} types={emitter.EmittedTypes,4} members={emitter.EmittedMembers,5} fwds={fwds.Count,2}");
        }

        if (linkedReport != null) File.WriteAllLines(linkedReport, needed.Report().Append("").Concat(needed.Members()));
        if (!checkOnly && abi != null && !isExternalOut)
        {
            ShimEmitter.Restart();
            ByHand.Write(Path.Combine(dotnetRoot, "tools", $"{repoProfile.Target.SupportPrefix}.Generator", "obj", "by-hand.txt"), before.Zip(written, (one, by) =>
            {
                var members = new ByHand(Path.Combine(dotnetRoot, "src", repoProfile.TargetAssembly(one.Suffix), "Runtime"), repoProfile);
                var other = new ShimEmitter(one.SourceName, ferroModel, members.Without(by.Kernel), facts, bindTable, profile) { Library = by.Emitter.Library, Named = by.Emitter.Named, PeerNumbers = peers, Parts = by.Emitter.Parts, Mixed = by.Emitter.Mixed };
                var functions = new AbiBinder(abi, other.FormatType, bindTable, profile);
                other.Bind(functions);
                var code = other.EmitAssemblyTypes(one.Assembly);
                if (HasElements(one.Suffix)) code = ElementBinder.Fill(code, one.Assembly, functions, abi, other.FormatType, bindTable, facts, profile);
                return members.Report(one.TargetName, code, other.Guessed.Concat(other.Unsure).Concat(functions.Unbound));
            }));
        }
        if (Environment.GetEnvironmentVariable("GUESSED") is { } guessed) File.WriteAllLines(guessed, guesses);

        if (binders.Count > 0)
        {
            var kernelBinder = new AbiBinder(abi!, static t => t.FullName!, bindTable, profile);
            kernelBinder.Used.UnionWith(bindTable.Kernel);
            var enums = refDlls.Values.Where(p => profile.SourceAssemblies.Contains(Path.GetFileNameWithoutExtension(p))).SelectMany(p => mlc.LoadFromAssemblyPath(p).GetExportedTypes())
                .Where(t => t.IsEnum && kernelBinder.Same(t)).Select(t => MapEnumName(t.FullName!, profile)).Distinct().Order(StringComparer.Ordinal);
            WriteOrCheck(Path.Combine(outputRoot, "src", $"{profile.Target.SupportPrefix}.Interop", "Generated", "FerroEnums.g.cs"), $$"""
                // <auto-generated/>
                namespace {{profile.Target.InteropNamespace}};

                /// <summary>The enumerations whose members have the same numbers in FerroUI.</summary>
                public static class FerroEnums
                {
                    private static readonly global::System.Collections.Generic.HashSet<string> s_same = new(global::System.StringComparer.Ordinal)
                    {
                {{string.Concat(enums.Select(static e => $"        \"{e}\",\n"))}}    };

                    public static bool AreSame(string name) => s_same.Contains(name);
                }

                """, checkOnly, ref staleCount);
            var interopAsm = $"{profile.Target.SupportPrefix}.Interop";
            binders.Add((interopAsm, interopAsm, Path.Combine(outputRoot, "src", interopAsm, "Generated"), kernelBinder));
            var table = binders.SelectMany(static b => b.Binder.Used).Distinct().Order(StringComparer.Ordinal).ToArray();
            if (Environment.GetEnvironmentVariable("TABLE") is { Length: > 0 } built && File.ReadLines(built).Where(static line => line.StartsWith("    Bound(", StringComparison.Ordinal)).Select(static line => line[(line.LastIndexOf("::", StringComparison.Ordinal) + 2)..line.IndexOf(" as ", StringComparison.Ordinal)]).ToArray() is var known)
            {
                if (table.Except(known).ToArray() is { Length: > 0 } others) Console.WriteLine($"not bound: the library does not have {string.Join(", ", others)}");
                else table = known;
            }
            var (order, takes) = binders[0].Binder.Fingerprint(table);
            foreach (var (_, targetAsm, directory, binder) in binders)
                WriteOrCheck(Path.Combine(directory, "FerroAbi.g.cs"), ProjectionRewriter.Rewrite(binder.EmitFunctions(ShimEmitter.AbiSpace(targetAsm, profile), binder.Used, table, order ^ takes), profile), checkOnly, ref staleCount);
            if (!isExternalOut)
            {
                WriteOrCheck(Path.Combine(dotnetRoot, "native", "src", "bound.rs"), binders[0].Binder.EmitTable(table, order, takes), checkOnly, ref staleCount);
                WriteOrCheck(Path.Combine(dotnetRoot, "native", "src", "computed.txt"), "The functions of the C ABI whose bodies .NET has. The library keeps them for the own tests of .NET, which ask both the same.\nGenerated by FerroUI.DotNet.Generator; do not edit.\n\n"
                    + string.Concat(binders.Where(static b => b.Binder.Computed.Count > 0).SelectMany(b => Computed(b.Directory, b.Binder, profile)).Distinct().Order(StringComparer.Ordinal).Select(static name => name + "\n")), checkOnly, ref staleCount);
            }
            foreach (var line in binders.SelectMany(static b => b.Binder.Unbound)) Console.WriteLine($"not bound: {line}");
            Console.WriteLine($"{table.Length} functions of the C ABI are called.");
        }

        Console.WriteLine($"\nSummary: {totalAssemblies} assemblies, {totalTypes} types, {totalMembers} members generated.");
        if (checkOnly && staleCount > 0)
        {
            Console.Error.WriteLine($"FAILED: {staleCount} generated files are out of date.");
            return 1;
        }
        return 0;
    }

    private static string MapEnumName(string fullName, ProjectionProfile profile)
    {
        if (profile.IsIdentity) return fullName;
        var s = fullName;
        if (s.StartsWith(profile.Source.RootNamespace + ".", StringComparison.Ordinal))
            s = profile.Target.RootNamespace + s[profile.Source.RootNamespace.Length..];
        if (profile.Source.TypePrefix != profile.Target.TypePrefix)
            s = s.Replace(profile.Source.TypePrefix, profile.Target.TypePrefix, StringComparison.Ordinal);
        return s;
    }

    private static string FindRepoRoot(string start)
    {
        for (var dir = new DirectoryInfo(start); dir is not null; dir = dir.Parent)
            if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "bindings", "dotnet")))
                return dir.FullName;
        return Path.GetFullPath(Path.Combine(start, "..", "..", "..", "..", "..", "..", ".."));
    }

    private static string? ResolveReferenceSourceDir(string repoRoot, string? explicitDir, string detectedRoot)
    {
        if (!string.IsNullOrWhiteSpace(explicitDir))
            return Path.GetFullPath(explicitDir);
        var thirdParty = Path.Combine(repoRoot, "third_party");
        if (Directory.Exists(thirdParty))
        {
            foreach (var dir in Directory.GetDirectories(thirdParty))
            {
                var src = Path.Combine(dir, "src");
                if (Directory.Exists(Path.Combine(src, $"{detectedRoot}.Base")))
                    return src;
            }
        }
        return null;
    }

    private static byte[] ReadAssemblyPublicKey(string dllPath)
    {
        using var fs = File.OpenRead(dllPath);
        using var pe = new PEReader(fs);
        if (!pe.HasMetadata) return [];
        var mr = pe.GetMetadataReader();
        var blob = mr.GetAssemblyDefinition().PublicKey;
        return blob.IsNil ? [] : mr.GetBlobBytes(blob);
    }

    /// <summary>Whether an assembly suffix has classes whose values are those of FerroUI.</summary>
    private static bool HasElements(string suffix) => suffix is "Base" or "Controls" or "Controls.ColorPicker" or "Themes.Fluent";

    private static int GenerateSkiaSharp(string repoRoot, string skiaDll, ProjectionProfile profile, bool checkOnly)
    {
        var skiaRoot = Path.Combine(repoRoot, "bindings", "skia");
        var dotnetRoot = Path.Combine(repoRoot, "bindings", "dotnet");
        var pkHex = profile.ReadSigningKeyHex("Skia", dotnetRoot) ?? "";

        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");
        var resolver = new PathAssemblyResolver(coreDlls.Append(skiaDll).Distinct(StringComparer.OrdinalIgnoreCase));
        using var mlc = new MetadataLoadContext(resolver, "System.Private.CoreLib");

        var projDir = Path.Combine(skiaRoot, "src", "SkiaSharp");
        var runtimeDir = Path.Combine(projDir, "Runtime");
        var kernel = RuntimeKernelIndex.ScanDirectory(runtimeDir, profile: null, "FERRO_SKIA_V4");
        var modelPath = Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json");
        var ferroModel = FerroApiModel.Load(modelPath);

        var asm = mlc.LoadFromAssemblyPath(skiaDll);
        var emitter = new ShimEmitter("SkiaSharp", ferroModel, kernel, new PropertyFacts(), new BindTable(), profile);
        var typesCode = emitter.EmitAssemblyTypes(asm);

        var attrSb = new StringBuilder();
        attrSb.AppendLine("// <auto-generated>");
        attrSb.AppendLine("// Generated by FerroUI.DotNet.Generator for SkiaSharp (SkiaSharp v3 3.119.4 + v4 4.159.0 + Graphite 100% API surface).");
        attrSb.AppendLine("// </auto-generated>");
        attrSb.AppendLine("#pragma warning disable");
        attrSb.AppendLine();
        var skiaFriend = profile.TargetAssembly("Skia");
        if (!string.IsNullOrEmpty(pkHex))
            attrSb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.InternalsVisibleTo(\"{skiaFriend}, PublicKey={pkHex}\")]");
        else
            attrSb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.InternalsVisibleTo(\"{skiaFriend}\")]");

        int staleCount = 0;
        var genDir = Path.Combine(projDir, "Generated");
        WriteOrCheck(Path.Combine(genDir, "AssemblyInfo.g.cs"), attrSb.ToString(), checkOnly, ref staleCount);
        WriteOrCheck(Path.Combine(genDir, "SkiaSharp.g.cs"), typesCode, checkOnly, ref staleCount);

        Console.WriteLine($"Generated {"SkiaSharp",-32} types={emitter.EmittedTypes,4} members={emitter.EmittedMembers,5}");
        if (checkOnly && staleCount > 0)
        {
            Console.Error.WriteLine($"FAILED: {staleCount} generated SkiaSharp files are out of date.");
            return 1;
        }
        return 0;
    }

    /// <summary>A member with room for a text on its stack need not clear that: what crosses is written before it is read, or its call fails.</summary>
    private static readonly Regex s_withRoom = new(@"^( +)((?:public|internal|protected|private) [^\n]*stackalloc byte\[256\])", RegexOptions.Multiline);

    private static void WriteOrCheck(string path, string content, bool checkOnly, ref int staleCount)
    {
        content = s_withRoom.Replace(content, "$1[global::System.Runtime.CompilerServices.SkipLocalsInit] $2");
        if (checkOnly)
        {
            if (!File.Exists(path) || File.ReadAllText(path) != content)
            {
                Console.Error.WriteLine($"Stale: {path}");
                staleCount++;
            }
            return;
        }
        Directory.CreateDirectory(Path.GetDirectoryName(path)!);
        File.WriteAllText(path, content);
    }

    private static Dictionary<string, string> CollectAssemblies(string rootDir)
    {
        var map = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var dll in Directory.GetFiles(rootDir, "*.dll", SearchOption.AllDirectories).OrderBy(x => x))
        {
            var name = Path.GetFileNameWithoutExtension(dll);
            if (!map.ContainsKey(name) || dll.Contains("/lib/", StringComparison.Ordinal))
                map[name] = dll;
        }
        return map;
    }

    private static List<string> ReadForwardedTypes(string dllPath)
    {
        var list = new List<string>();
        using var fs = File.OpenRead(dllPath);
        using var pe = new PEReader(fs);
        var mr = pe.GetMetadataReader();
        foreach (var eh in mr.ExportedTypes)
        {
            var et = mr.GetExportedType(eh);
            if (et.IsForwarder)
            {
                var ns = mr.GetString(et.Namespace);
                var name = mr.GetString(et.Name);
                list.Add(string.IsNullOrEmpty(ns) ? name : $"{ns}.{name}");
            }
        }
        return list;
    }
}
