using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;

namespace FerroUI.Avalonia.Generator;

/// <summary>
/// Entry point for the FerroUI.DotNet automatic 100% API shim generator:
/// 1. Reads `bindings/model/ferroui-api.json`; its numbers (`FerroIds.g.cs`) are written by `scripts/generate_dotnet_ids.py`.
/// 2. Generates `FerroCrates.g.cs` from `bindings/dotnet/model/ferroui-crates.json` (all 184 FerroUI crates).
/// 3. Generates 100.00% public & protected C# API shim partial files + assembly metadata for every
///    Avalonia 12.2.1 assembly, merging cleanly with handcrafted Runtime Kernel files.
/// </summary>
internal static partial class Program
{
    [System.Text.RegularExpressions.GeneratedRegex(@"^using (?:static )?(?:global::)?(Avalonia[\w.]*);\n", System.Text.RegularExpressions.RegexOptions.Multiline)]
    private static partial System.Text.RegularExpressions.Regex Used();

    /// <summary>The functions written in place whose members the package has: an internal constructor nobody calls is not in it.</summary>
    private static IEnumerable<string> Computed(string directory, AbiBinder binder)
    {
        // A constructor says of a refusal that it is one of its arguments.
        static string Plain(string written) => written.Replace("FerroAbi.CheckArgument(", "FerroAbi.Check(", StringComparison.Ordinal);
        var code = Plain(string.Concat(Directory.GetFiles(directory, "*.g.cs").Select(File.ReadAllText)));
        return binder.Computed.Where(one => code.Contains(Plain(one.Value), StringComparison.Ordinal)).Select(static one => one.Key);
    }

    private static readonly string[] TargetAssemblies =
    [
        "Avalonia.MicroCom",
        "Avalonia.Remote.Protocol",
        "Avalonia.Base",
        "Avalonia.Controls",
        "Avalonia.Markup",
        "Avalonia.Markup.Xaml",
        "Avalonia.Dialogs",
        "Avalonia.DesignerSupport",
        "Avalonia.Metal",
        "Avalonia.OpenGL",
        "Avalonia.Vulkan",
        "Avalonia",
        "Avalonia.HarfBuzz",
        "Avalonia.Skia",
        "Avalonia.FreeDesktop",
        "Avalonia.FreeDesktop.AtSpi",
        "Avalonia.X11",
        "Avalonia.Wayland",
        "Avalonia.Win32.Automation",
        "Avalonia.Win32",
        "Avalonia.Native",
        "Avalonia.Desktop",
        "Avalonia.Headless",
        "Avalonia.LinuxFramebuffer",
        "Avalonia.Browser",
        "Avalonia.Themes.Fluent",
        "Avalonia.Themes.Simple",
        "Avalonia.Fonts.Inter",
        "Avalonia.Controls.ColorPicker",
    ];

    private static int Main(string[] args)
    {
        string? upstreamDir = null;
        string? repoRoot = null;
        string? skiaDll = null;
        bool checkOnly = false;
        bool cratesOnly = false;
        bool factsOnly = Environment.GetEnvironmentVariable("FACTS") == "1";
        string? attributesOf = null;
        string? fullModel = null;
        bool reportOnly = false;
        // For each file of the original how many lines are taken of it, and what the generator would have to know instead.
        string? linkedReport = Environment.GetEnvironmentVariable("LINKED");

        for (int i = 0; i < args.Length; i++)
        {
            switch (args[i])
            {
                case "--upstream": upstreamDir = args[++i]; break;
                case "--repo": repoRoot = args[++i]; break;
                case "--skia": skiaDll = args[++i]; break;
                case "--check": checkOnly = true; break;
                case "--crates-only": cratesOnly = true; break;
                case "--facts": factsOnly = true; break;
                case "--full-model": fullModel = args[++i]; break;
                case "--bind-report": fullModel = args[++i]; reportOnly = true; break;
                case "--check-attributes": attributesOf = args[++i]; break;
                case "--check-references": return ReferenceCheck.Run(args[++i], upstreamDir);
                default:
                    Console.Error.WriteLine($"Unknown argument: {args[i]}");
                    return 2;
            }
        }

        repoRoot ??= Path.GetFullPath(Path.Combine(AppContext.BaseDirectory, "..", "..", "..", "..", "..", ".."));

        var factsPath = Path.Combine(repoRoot, "bindings", "dotnet", "model", "avalonia-properties.json");
        if (factsOnly)
        {
            var known = PropertyFacts.Load(factsPath);
            var read = In("en-US").Without(In("pl-PL"));
            File.WriteAllText(factsPath, read.ToJson());
            File.WriteAllText(Path.Combine(repoRoot, "bindings", "dotnet", "tests", "FerroUI.Avalonia.Tests", "fresh.json"), read.FreshToJson());
            Console.WriteLine($"{read.Properties.Count} properties, {read.Overrides.Sum(o => o.Value.Count)} overridden defaults, {read.Unknown.Count} not known: {factsPath}");
            return 0;

            PropertyFacts In(string culture)
            {
                System.Globalization.CultureInfo.CurrentCulture = System.Globalization.CultureInfo.GetCultureInfo(culture);
                return PropertyFacts.Read(Path.GetFullPath(upstreamDir!), TargetAssemblies, known);
            }
        }
        if (attributesOf != null)
        {
            var (official, ours) = (CollectAssemblies(Path.GetFullPath(upstreamDir!)), CollectAssemblies(Path.GetFullPath(attributesOf)));
            var framework = Directory.GetFiles(Path.GetDirectoryName(typeof(object).Assembly.Location)!, "*.dll");
            using var first = new MetadataLoadContext(new PathAssemblyResolver(framework.Concat(official.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            using var second = new MetadataLoadContext(new PathAssemblyResolver(framework.Concat(ours.Values).Distinct(StringComparer.OrdinalIgnoreCase)), "System.Private.CoreLib");
            int missing = 0;
            foreach (var name in TargetAssemblies)
                if (official.TryGetValue(name, out var one) && ours.TryGetValue(name, out var other))
                    missing += AttributeCheck.Run(first.LoadFromAssemblyPath(one), second.LoadFromAssemblyPath(other));
            Console.WriteLine($"{missing} attributes are missing.");
            return missing == 0 ? 0 : 1;
        }
        var facts = PropertyFacts.Load(factsPath);

        if (cratesOnly)
        {
            var avRoot = Path.Combine(repoRoot, "bindings", "dotnet");
            var cratesIn = Path.Combine(avRoot, "model", "ferroui-crates.json");
            var cratesOutOnly = Path.Combine(avRoot, "src", "FerroUI.Avalonia.Crates", "Generated", "FerroCrates.g.cs");
            int cratesStale = 0;
            if (!checkOnly)
            {
                CrateCatalogEmitter.Emit(cratesIn, cratesOutOnly);
                Console.WriteLine($"Generated {cratesOutOnly}");
            }
            else
            {
                var tmp = Path.GetTempFileName();
                CrateCatalogEmitter.Emit(cratesIn, tmp);
                var expected = File.ReadAllText(tmp);
                File.Delete(tmp);
                WriteOrCheck(cratesOutOnly, expected, true, ref cratesStale);
                if (cratesStale > 0) return 1;
            }
            return 0;
        }

        if (skiaDll is not null)
        {
            return GenerateSkiaSharp(repoRoot, skiaDll, checkOnly);
        }

        if (upstreamDir is null)
        {
            Console.Error.WriteLine("Usage: FerroUI.Avalonia.Generator --upstream <avalonia-dlls-dir> [--repo <ferroui-root>] [--check] | --skia <SkiaSharp.dll> | --crates-only [--repo <ferroui-root>] [--check]");
            return 2;
        }

        var avaloniaRoot = Path.Combine(repoRoot, "bindings", "dotnet");
        var modelPath = Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json");
        var cratesJson = Path.Combine(avaloniaRoot, "model", "ferroui-crates.json");

        var ferroModel = FerroApiModel.Load(modelPath);
        ferroModel.ReadParts(File.ReadAllText(Path.Combine(avaloniaRoot, "native", "src", "class_parts.rs")));
        int staleCount = 0;

        // 2. Emit FerroPublicKeys.g.cs (exact hex public key blobs for InternalsVisibleTo)
        var keysOut = Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Interop", "Generated", "FerroPublicKeys.g.cs");
        var pkHex = Convert.ToHexString(File.ReadAllBytes(Path.Combine(avaloniaRoot, "keys", "AvaloniaPublicKey.snk"))).ToLowerInvariant();
        var rpHex = Convert.ToHexString(File.ReadAllBytes(Path.Combine(avaloniaRoot, "keys", "AvaloniaRemoteProtocolPublicKey.snk"))).ToLowerInvariant();
        var keysCode = $$"""
            // <auto-generated/>
            namespace FerroUI.Avalonia.Interop;

            public static class FerroPublicKeys
            {
                public const string Avalonia = "{{pkHex}}";
                public const string AvaloniaRemoteProtocol = "{{rpHex}}";
            }
            """;
        WriteOrCheck(keysOut, keysCode + "\n", checkOnly, ref staleCount);

        // 3. Emit FerroCrates.g.cs (all 184 FerroUI crates)
        var cratesOut = Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Crates", "Generated", "FerroCrates.g.cs");
        if (!checkOnly)
        {
            CrateCatalogEmitter.Emit(cratesJson, cratesOut);
        }
        else
        {
            var tmp = Path.GetTempFileName();
            CrateCatalogEmitter.Emit(cratesJson, tmp);
            var expected = File.ReadAllText(tmp);
            File.Delete(tmp);
            WriteOrCheck(cratesOut, expected, true, ref staleCount);
        }

        // 4. Load upstream Avalonia 12.2.1 assemblies via MetadataLoadContext
        var upstreamDlls = CollectAssemblies(upstreamDir);
        SourceAssembly.AddMissing(upstreamDlls, Path.Combine(repoRoot, "third_party", "Avalonia", "src"), File.ReadAllBytes(Path.Combine(avaloniaRoot, "keys", "AvaloniaPublicKey.snk")));
        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");
        var resolver = new PathAssemblyResolver(coreDlls.Concat(upstreamDlls.Values).Distinct(StringComparer.OrdinalIgnoreCase));
        using var mlc = new MetadataLoadContext(resolver, "System.Private.CoreLib");

        PlainCode.Context = mlc;
        var abi = fullModel != null ? AbiModel.Load(fullModel, repoRoot, BindReport.Crates) : null;
        var binders = new List<(string Assembly, string Directory, AbiBinder Binder)>();
        var bindTable = BindTable.Load(Path.Combine(avaloniaRoot, "bind.json"));
        if (reportOnly) return BindReport.Run(abi!, repoRoot, TargetAssemblies.Where(upstreamDlls.ContainsKey).Select(n => mlc.LoadFromAssemblyPath(upstreamDlls[n])).ToList());

        var guesses = new List<string>();
        var upstreamSource = Path.Combine(repoRoot, "third_party", "Avalonia", "src");
        var links = LinkedSource.Load(Path.Combine(avaloniaRoot, "links.props"), Path.Combine(avaloniaRoot, "whole.props"), upstreamSource);
        var originals = new OriginalSource(Path.Combine(avaloniaRoot, "originals.json"), upstreamSource);
        var words = links.Words(avaloniaRoot);
        // The table writes code too.
        foreach (System.Text.RegularExpressions.Match code in System.Text.RegularExpressions.Regex.Matches(File.ReadAllText(Path.Combine(avaloniaRoot, "bind.json")), @": ""((?:=>|\{)(?:[^""\\]|\\.)*)""")) LinkedSource.Add(words, code.Groups[1].Value);
        foreach (var from in facts.Properties.Values.Select(static fact => fact.From).Concat(facts.Events.Values.Select(static fact => fact.From))) if (from != null) words.Add(from[(from.LastIndexOf('.') + 1)..]);
        var needed = new NeededSource(links.Needed, upstreamSource, words);
        // The numbers of the peers and of their members, which the packages with peers of their own need too.
        var peers = new RuntimeKernelIndex();
        peers.Add(Path.Combine(avaloniaRoot, "src", "Avalonia.Controls", "Runtime", "Peers.g.cs"));
        int totalTypes = 0, totalMembers = 0, totalAssemblies = 0;

        // What exists before the generator, by assembly.
        var before = new List<(string Name, string Dll, Assembly Assembly, RuntimeKernelIndex Kernel)>();
        foreach (var asmName in TargetAssemblies)
        {
            var windowing = bindTable.Windowing.TryGetValue(asmName, out var platforms) ? WindowingEmitter.Emit(platforms) : null;
            if (windowing != null) WriteOrCheck(Path.Combine(avaloniaRoot, "src", asmName, "Generated", "Windowing.g.cs"), windowing, checkOnly, ref staleCount);
            if (!upstreamDlls.TryGetValue(asmName, out var dllPath))
            {
                Console.WriteLine($"[SKIP] Upstream assembly not found: {asmName}");
                continue;
            }
            var kernel = RuntimeKernelIndex.ScanDirectory(Path.Combine(avaloniaRoot, "src", asmName, "Runtime"));
            if (windowing != null) kernel.Add(Microsoft.CodeAnalysis.CSharp.SyntaxFactory.ParseCompilationUnit(windowing));
            links.Declare(asmName, kernel);
            var asm = mlc.LoadFromAssemblyPath(dllPath);
            needed.Give(asmName, originals.Read(asmName, kernel), kernel);
            before.Add((asmName, dllPath, asm, kernel));
        }

        needed.Namespaces = new(coreDlls, upstreamDlls.Values, before.Select(static one => one.Kernel));

        // What the generator does not know is taken from the source, which may name something else it does not know.
        var written = new List<(RuntimeKernelIndex Kernel, ShimEmitter Emitter, string Types)>();
        int rounds = 0;
        var clock = System.Diagnostics.Stopwatch.StartNew();
        do
        {
            needed.IsChanged = false;
            rounds++;
            written.Clear();
            ShimEmitter.Restart();
            foreach (var (asmName, _, asm, scanned) in before)
            {
                var kernel = scanned.Copy();
                var parts = needed.Declare(asmName, kernel, key => asm.GetType(key) is not { } type ? "it is not in the package" : ShimEmitter.IsAvaloniaObject(type) ? "a class of the property system" : null);
                var emitter = new ShimEmitter(asmName, ferroModel, kernel, facts, bindTable) { Library = Path.Combine(avaloniaRoot, "native", "src"), Named = needed.Words, PeerNumbers = peers, Parts = parts, Mixed = needed.Mixed(asmName) };
                if (abi != null) emitter.Bind(new AbiBinder(abi, emitter.FormatType, bindTable));
                written.Add((kernel, emitter, emitter.EmitAssemblyTypes(asm)));
                needed.Take(asmName, emitter);
            }
            // What the generator writes as it is does not come from the originals either.
            if (!needed.IsChanged)
                foreach (var ((asmName, _, asm, _), (_, emitter, _)) in before.Zip(written)) needed.Leave(asmName, emitter, asm);
        }
        while (needed.IsChanged);
        Console.WriteLine($"The members of the original are known after {rounds} rounds, {clock.Elapsed.TotalSeconds:0.0} s.");

        var spaces = new HashSet<string>(StringComparer.Ordinal);
        foreach (var ((asmName, dllPath, asm, _), (kernel, emitter, types)) in before.Zip(written))
        {
            var genDir = Path.Combine(avaloniaRoot, "src", asmName, "Generated");
            foreach (var name in asm.GetExportedTypes().Select(static type => type.FullName!.Replace('+', '.')).Concat(kernel.DeclaredTypes)) spaces.UnionWith([name, name.LastIndexOf('.') is > 0 and var end ? name[..end] : name]);
            var space = "";
            foreach (System.Text.RegularExpressions.Match head in System.Text.RegularExpressions.Regex.Matches(types, @"^(?:namespace ([\w.]+)|    [\w ]*\b(?:class|struct|interface|enum) (\w+))", System.Text.RegularExpressions.RegexOptions.Multiline))
                spaces.Add(head.Groups[1].Success ? space = head.Groups[1].Value : $"{space}.{head.Groups[2].Value}");
            // Namespaces of the original that this package has nothing of.
            var taken = needed.Write(asmName)
                .Select(one => (one.Name, Code: Used().Replace(one.Code, use => spaces.Contains(use.Groups[1].Value) ? use.Value : ""))).ToList();
            foreach (var (name, code) in taken) WriteOrCheck(Path.Combine(genDir, "Originals", name), code, checkOnly, ref staleCount);
            foreach (var left in Directory.Exists(Path.Combine(genDir, "Originals")) ? Directory.GetFiles(Path.Combine(genDir, "Originals")) : [])
                if (!taken.Exists(one => one.Name == Path.GetFileName(left)))
                    if (checkOnly) staleCount++; else File.Delete(left);

            var fwds = ReadForwardedTypes(dllPath);
            var attrCode = emitter.EmitAssemblyAttributes(asm, fwds);
            var typesCode = types;
            if (HasElements(asmName) && emitter.Binder is { } elements) typesCode = ElementBinder.Fill(typesCode, asm, elements, abi!, emitter.FormatType, bindTable, facts);
            else typesCode = ElementBinder.WithAccessors(typesCode);
            typesCode = ElementBinder.WithoutSetters(typesCode, facts);
            var starts = emitter.EmitStarts(asm);
            if (asmName is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" && emitter.Binder is { } forms)
            {
                var declared = new DeclaredProperties(File.ReadAllText(Path.Combine(avaloniaRoot, "src", "Avalonia.Base", "Runtime", "ValueKinds.g.cs")),
                    name => before.Select(one => one.Assembly.GetType(name)).FirstOrDefault(static found => found != null), forms.Same, emitter.FormatType);
                (typesCode, starts) = (declared.Write(typesCode), starts is null ? null : declared.Write(starts));
            }

            WriteOrCheck(Path.Combine(genDir, "AssemblyInfo.g.cs"), attrCode, checkOnly, ref staleCount);
            WriteOrCheck(Path.Combine(genDir, $"{asmName}.g.cs"), typesCode, checkOnly, ref staleCount);
            if (asmName is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" && emitter.Binder is { } known) WriteOrCheck(Path.Combine(genDir, "FerroClasses.g.cs"), ElementBinder.EmitClasses(asm, known, ferroModel, emitter.FormatType, kernel.LinkedTypes), checkOnly, ref staleCount);
            if (starts != null) WriteOrCheck(Path.Combine(genDir, "Starts.g.cs"), starts, checkOnly, ref staleCount);

            emitter.Binder?.Used.UnionWith(bindTable.Calls.GetValueOrDefault(asmName, []));
            if (emitter.Binder is { Used.Count: > 0 } binder) binders.Add((asmName, genDir, binder));
            totalAssemblies++;
            totalTypes += emitter.EmittedTypes;
            totalMembers += emitter.EmittedMembers;
            guesses.AddRange(emitter.Guessed);
            if (emitter.Binder?.InPlaceMembers > 0) Console.WriteLine($"{asmName}: {emitter.Binder.InPlaceMembers} members are written in place");
            if (emitter.PlainMembers > 0) Console.WriteLine($"{asmName}: {emitter.PlainMembers} members are plain");
            Console.WriteLine($"Generated {asmName,-32} types={emitter.EmittedTypes,4} members={emitter.EmittedMembers,5} fwds={fwds.Count,2}");
        }

        if (linkedReport != null) File.WriteAllLines(linkedReport, needed.Report().Append("").Concat(needed.Members()));
        if (!checkOnly && abi != null)
        {
            ShimEmitter.Restart();
            ByHand.Write(Path.Combine(avaloniaRoot, "tools", "FerroUI.Avalonia.Generator", "obj", "by-hand.txt"), before.Zip(written, (one, by) =>
            {
                var members = new ByHand(Path.Combine(avaloniaRoot, "src", one.Name, "Runtime"));
                var other = new ShimEmitter(one.Name, ferroModel, members.Without(by.Kernel), facts, bindTable) { Library = by.Emitter.Library, Named = by.Emitter.Named, PeerNumbers = peers, Parts = by.Emitter.Parts, Mixed = by.Emitter.Mixed };
                var functions = new AbiBinder(abi, other.FormatType, bindTable);
                other.Bind(functions);
                var code = other.EmitAssemblyTypes(one.Assembly);
                if (HasElements(one.Name)) code = ElementBinder.Fill(code, one.Assembly, functions, abi, other.FormatType, bindTable, facts);
                return members.Report(one.Name, code, other.Guessed.Concat(other.Unsure).Concat(functions.Unbound));
            }));
        }
        if (Environment.GetEnvironmentVariable("GUESSED") is { } guessed) File.WriteAllLines(guessed, guesses);
        if (binders.Count > 0)
        {
            var kernelBinder = new AbiBinder(abi!, static t => t.FullName!, bindTable);
            kernelBinder.Used.UnionWith(bindTable.Kernel);
            var enums = upstreamDlls.Values.Where(p => TargetAssemblies.Contains(Path.GetFileNameWithoutExtension(p))).SelectMany(p => mlc.LoadFromAssemblyPath(p).GetExportedTypes())
                .Where(t => t.IsEnum && kernelBinder.Same(t)).Select(static t => t.FullName!).Distinct().Order(StringComparer.Ordinal);
            WriteOrCheck(Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Interop", "Generated", "FerroEnums.g.cs"), $$"""
                // <auto-generated/>
                namespace FerroUI.Avalonia.Interop;

                /// <summary>The enumerations whose members have the same numbers in FerroUI.</summary>
                public static class FerroEnums
                {
                    private static readonly global::System.Collections.Generic.HashSet<string> s_same = new(global::System.StringComparer.Ordinal)
                    {
                {{string.Concat(enums.Select(static e => $"        \"{e}\",\n"))}}    };

                    public static bool AreSame(string name) => s_same.Contains(name);
                }

                """, checkOnly, ref staleCount);
            binders.Add(("FerroUI.Avalonia.Interop", Path.Combine(avaloniaRoot, "src", "FerroUI.Avalonia.Interop", "Generated"), kernelBinder));
            var table = binders.SelectMany(static b => b.Binder.Used).Distinct().Order(StringComparer.Ordinal).ToArray();
            // For a library that is there already: the table it was built with, when it has all that is called.
            if (Environment.GetEnvironmentVariable("TABLE") is { Length: > 0 } built && File.ReadLines(built).Where(static line => line.StartsWith("    Bound(", StringComparison.Ordinal)).Select(static line => line[(line.LastIndexOf("::", StringComparison.Ordinal) + 2)..line.IndexOf(" as ", StringComparison.Ordinal)]).ToArray() is var known)
            {
                if (table.Except(known).ToArray() is { Length: > 0 } others) Console.WriteLine($"not bound: the library does not have {string.Join(", ", others)}");
                else table = known;
            }
            var (order, takes) = binders[0].Binder.Fingerprint(table);
            foreach (var (assembly, directory, binder) in binders)
                WriteOrCheck(Path.Combine(directory, "FerroAbi.g.cs"), binder.EmitFunctions(ShimEmitter.AbiSpace(assembly), binder.Used, table, order ^ takes), checkOnly, ref staleCount);
            WriteOrCheck(Path.Combine(avaloniaRoot, "native", "src", "bound.rs"), binders[0].Binder.EmitTable(table, order, takes), checkOnly, ref staleCount);
            WriteOrCheck(Path.Combine(avaloniaRoot, "native", "src", "computed.txt"), "The functions of the C ABI whose bodies .NET has. The library keeps them for the own tests of .NET, which ask both the same.\nGenerated by FerroUI.Avalonia.Generator; do not edit.\n\n"
                + string.Concat(binders.Where(static b => b.Binder.Computed.Count > 0).SelectMany(static b => Computed(b.Directory, b.Binder)).Distinct().Order(StringComparer.Ordinal).Select(static name => name + "\n")), checkOnly, ref staleCount);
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

    /// <summary>Whether an assembly has classes whose values are those of FerroUI.</summary>
    private static bool HasElements(string assembly) => assembly is "Avalonia.Base" or "Avalonia.Controls" or "Avalonia.Controls.ColorPicker" or "Avalonia.Themes.Fluent";

    private static int GenerateSkiaSharp(string repoRoot, string skiaDll, bool checkOnly)
    {
        var skiaRoot = Path.Combine(repoRoot, "bindings", "skia");
        var avaloniaKeyPath = Path.Combine(repoRoot, "bindings", "dotnet", "keys", "AvaloniaPublicKey.snk");
        var avaloniaPkHex = File.Exists(avaloniaKeyPath)
            ? Convert.ToHexString(File.ReadAllBytes(avaloniaKeyPath)).ToLowerInvariant()
            : "";

        var coreDir = Path.GetDirectoryName(typeof(object).Assembly.Location)!;
        var coreDlls = Directory.GetFiles(coreDir, "*.dll");
        var resolver = new PathAssemblyResolver(coreDlls.Append(skiaDll).Distinct(StringComparer.OrdinalIgnoreCase));
        using var mlc = new MetadataLoadContext(resolver, "System.Private.CoreLib");

        var projDir = Path.Combine(skiaRoot, "src", "SkiaSharp");
        var runtimeDir = Path.Combine(projDir, "Runtime");
        var kernel = RuntimeKernelIndex.ScanDirectory(runtimeDir, "FERRO_SKIA_V4");
        var modelPath = Path.Combine(repoRoot, "bindings", "model", "ferroui-api.json");
        var ferroModel = FerroApiModel.Load(modelPath);

        var asm = mlc.LoadFromAssemblyPath(skiaDll);
        var emitter = new ShimEmitter("SkiaSharp", ferroModel, kernel, new PropertyFacts(), new BindTable());
        var typesCode = emitter.EmitAssemblyTypes(asm);

        var attrSb = new System.Text.StringBuilder();
        attrSb.AppendLine("// <auto-generated>");
        attrSb.AppendLine("// Generated by FerroUI.Avalonia.Generator for SkiaSharp (SkiaSharp v3 3.119.4 + v4 4.159.0 + Graphite 100% API surface).");
        attrSb.AppendLine("// </auto-generated>");
        attrSb.AppendLine("#pragma warning disable");
        attrSb.AppendLine();
        if (!string.IsNullOrEmpty(avaloniaPkHex))
        {
            attrSb.AppendLine($"[assembly: global::System.Runtime.CompilerServices.InternalsVisibleTo(\"Avalonia.Skia, PublicKey={avaloniaPkHex}\")]");
        }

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
    private static readonly System.Text.RegularExpressions.Regex s_withRoom = new(@"^( +)((?:public|internal|protected|private) [^\n]*stackalloc byte\[256\])", System.Text.RegularExpressions.RegexOptions.Multiline);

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
