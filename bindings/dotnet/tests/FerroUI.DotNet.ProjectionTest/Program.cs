using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Metadata;
using System.Reflection.PortableExecutable;
using System.Security.Cryptography;
using System.Text.Json;

namespace FerroUI.DotNet.ProjectionTest;

internal static class Program
{
    private const string ExpectedPublicKeyToken = "c6477e4176453e51";
    private static readonly Version ExpectedVersion = new(0, 7, 0, 0);

    private static int Main(string[] args)
    {
        var failures = new List<string>();
        var baseDir = AppContext.BaseDirectory;
        var dlls = Directory.GetFiles(baseDir, "FerroUI*.dll")
            .OrderBy(p => Path.GetFileName(p), StringComparer.Ordinal)
            .ToArray();

        if (dlls.Length < 15)
            failures.Add($"Expected at least 15 FerroUI*.dll assemblies in {baseDir}, found {dlls.Length}.");

        foreach (var path in dlls)
        {
            var fileName = Path.GetFileName(path);
            if (fileName.StartsWith("FerroUI.DotNet.ProjectionTest", StringComparison.Ordinal))
                continue;
            if (fileName.StartsWith("FerroUI.SkiaSharp", StringComparison.Ordinal))
                continue;

            var asmName = AssemblyName.GetAssemblyName(path);
            if (asmName.Version != ExpectedVersion)
                failures.Add($"{fileName}: expected Version {ExpectedVersion}, got {asmName.Version}");

            var pkt = Convert.ToHexStringLower(asmName.GetPublicKeyToken() ?? Array.Empty<byte>());
            if (pkt != ExpectedPublicKeyToken)
                failures.Add($"{fileName}: expected PublicKeyToken {ExpectedPublicKeyToken}, got '{pkt}'");

            using var fs = File.OpenRead(path);
            using var pe = new PEReader(fs);
            var md = pe.GetMetadataReader();
            foreach (var handle in md.AssemblyReferences)
            {
                var r = md.GetAssemblyReference(handle);
                var refName = md.GetString(r.Name);
                if (refName.StartsWith("Avalonia", StringComparison.OrdinalIgnoreCase))
                    failures.Add($"{fileName}: unexpected assembly reference '{refName}'");
            }
        }

        // Verify core projected types are present and cleanly named
        var requiredTypes = new[]
        {
            typeof(global::FerroUI.FerroObject),
            typeof(global::FerroUI.FerroProperty),
            typeof(global::FerroUI.Collections.FerroList<>),
            typeof(global::FerroUI.Collections.FerroDictionary<,>),
            typeof(global::FerroUI.FerroLocator),
            typeof(global::FerroUI.Markup.Xaml.FerroXamlLoader),
        };
        foreach (var t in requiredTypes)
        {
            if (t.FullName is null || !t.FullName.StartsWith("FerroUI.", StringComparison.Ordinal))
                failures.Add($"Unexpected core type name: {t.FullName}");
        }

        // Verify zero public types with legacy prefix in FerroUI.Base and FerroUI.Controls
        foreach (var asm in new[] { typeof(global::FerroUI.FerroObject).Assembly, typeof(global::FerroUI.Controls.Button).Assembly })
        {
            foreach (var t in asm.GetExportedTypes())
            {
                if (t.Name.Contains("Avalonia", StringComparison.OrdinalIgnoreCase))
                    failures.Add($"Exported type with legacy name in {asm.GetName().Name}: {t.FullName}");
            }
        }

        // Optional end-to-end synthetic profile generation & compilation test
        string? refDir = Environment.GetEnvironmentVariable("FERROUI_PROJECTION_REFERENCE");
        for (int i = 0; i < args.Length - 1; i++)
        {
            if (args[i] == "--test-profile")
                refDir = args[i + 1];
        }

        if (!string.IsNullOrWhiteSpace(refDir) && Directory.Exists(refDir))
        {
            VerifyCustomProfileGeneration(refDir, failures);
        }

        if (failures.Count > 0)
        {
            foreach (var f in failures)
                Console.Error.WriteLine($"FAIL: {f}");
            return 1;
        }

        Console.WriteLine($"PASS: FerroUI.DotNet.ProjectionTest verified {dlls.Length} assemblies (Version={ExpectedVersion}, PublicKeyToken={ExpectedPublicKeyToken}).");
        return 0;
    }

    private static void VerifyCustomProfileGeneration(string refDir, List<string> failures)
    {
        var repoRoot = FindRepoRoot(AppContext.BaseDirectory);
        if (repoRoot is null)
        {
            failures.Add("Could not locate repository root for custom profile test.");
            return;
        }

        var tempRoot = Path.Combine(Path.GetTempPath(), $"ferroui-projtest-{Guid.NewGuid():N}");
        // Resolve symlinks (e.g. /tmp -> /private/tmp on macOS) so MSBuild relative paths match
        Directory.CreateDirectory(tempRoot);
        var tempDir = new DirectoryInfo(tempRoot).ResolveLinkTarget(true)?.FullName ?? Path.GetFullPath(tempRoot);
        if (Directory.Exists("/private/tmp") && tempDir.StartsWith("/tmp/", StringComparison.Ordinal))
            tempDir = "/private" + tempDir;
        else if (Directory.Exists("/private/var") && tempDir.StartsWith("/var/", StringComparison.Ordinal))
            tempDir = "/private" + tempDir;

        try
        {
            var profilePath = Path.Combine(tempDir, "example.profile.json");
            var outDir = Path.Combine(tempDir, "out");
            var keyPath = Path.Combine(repoRoot, "bindings", "dotnet", "keys", "FerroUIPublicKey.snk");
            var baseProfilePath = Path.Combine(repoRoot, "bindings", "dotnet", "projection.json");
            using var baseDoc = JsonDocument.Parse(File.ReadAllText(baseProfilePath));
            var assemblies = baseDoc.RootElement.GetProperty("assemblies").EnumerateArray().Select(e => e.GetString()!).ToArray();
            var profile = new Dictionary<string, object?>
            {
                ["schema_version"] = 1,
                ["description"] = "Synthetic test projection profile.",
                ["target"] = new Dictionary<string, object?>
                {
                    ["root_namespace"] = "ExampleUI",
                    ["assembly_prefix"] = "ExampleUI",
                    ["support_prefix"] = "ExampleUI.DotNet",
                    ["package_prefix"] = "ExampleUI.DotNet",
                    ["solution_name"] = "ExampleUI.DotNet.slnx",
                    ["type_prefix"] = "Example",
                    ["assembly_version"] = "1.2.3.0",
                    ["package_version"] = "1.2.3-test.1",
                    ["xml_namespace"] = "https://example.invalid/ui",
                    ["asset_scheme"] = "exres",
                    ["resources_blob"] = "!ExampleResources",
                    ["xaml_extension"] = ".axaml",
                    ["resource_item"] = "ExampleResource",
                    ["compiled_xaml_namespace"] = "CompiledExampleXaml",
                    ["remote_protocol_define"] = "EXAMPLE_REMOTE_PROTOCOL",
                    ["env_prefix"] = "EXAMPLEUI_",
                    ["native_library"] = "ferroui_dotnet",
                    ["native_symbol_prefix"] = "ferro_dotnet_",
                    ["abi_namespace_prefix"] = "ExampleUI.Abi",
                    ["signing_key"] = keyPath,
                    ["signing_key_overrides"] = new Dictionary<string, string>(),
                    ["public_keys_class"] = "ExamplePublicKeys",
                    ["public_key_const"] = "Primary",
                    ["assembly_version_overrides"] = new Dictionary<string, string>(),
                    ["extra_friend_assemblies"] = new[] { "Controls.DataGrid" },
                    ["exact_identifier_renames"] = new Dictionary<string, string>(),
                },
                ["assemblies"] = assemblies,
            };
            File.WriteAllText(profilePath, JsonSerializer.Serialize(profile, new JsonSerializerOptions { WriteIndented = true }));

            var genProj = Path.Combine(repoRoot, "bindings", "dotnet", "tools", "FerroUI.DotNet.Generator", "FerroUI.DotNet.Generator.csproj");
            var fullModelArg = Environment.GetEnvironmentVariable("FERROUI_PROJECTION_FULL_MODEL") is { Length: > 0 } fm && Directory.Exists(fm)
                ? $" --full-model \"{fm}\"" : "";
            if (!RunProcess("dotnet", $"run --project \"{genProj}\" -c Release -- --reference \"{refDir}\" --repo \"{repoRoot}\" --profile \"{profilePath}\"{fullModelArg} --emit-projects --out \"{outDir}\"", repoRoot, out var genOut))
            {
                failures.Add($"Custom profile generation failed:\n{genOut}");
                return;
            }

            var slnPath = Path.Combine(outDir, "ExampleUI.DotNet.slnx");
            if (!RunProcess("dotnet", $"build \"{slnPath}\" -c Release -v minimal", outDir, out var buildOut))
            {
                failures.Add($"Custom profile build failed:\n{buildOut}");
                return;
            }

            var baseDll = Path.Combine(outDir, "src", "ExampleUI.Base", "bin", "Release", "net11.0", "ExampleUI.Base.dll");
            if (!File.Exists(baseDll))
            {
                failures.Add($"Expected generated assembly not found: {baseDll}");
                return;
            }

            var id = AssemblyName.GetAssemblyName(baseDll);
            if (id.Name != "ExampleUI.Base" || id.Version != new Version(1, 2, 3, 0))
                failures.Add($"ExampleUI.Base identity mismatch: Name={id.Name}, Version={id.Version}");

            var bytes = File.ReadAllBytes(baseDll);
            var ascii = System.Text.Encoding.ASCII.GetString(bytes);
            if (!ascii.Contains("ExampleObject", StringComparison.Ordinal) || !ascii.Contains("ExampleProperty", StringComparison.Ordinal))
                failures.Add("ExampleUI.Base.dll missing projected ExampleObject / ExampleProperty types.");

            Console.WriteLine("PASS: Custom projection profile 'ExampleUI' generated and built cleanly.");
        }
        finally
        {
            try { Directory.Delete(tempDir, recursive: true); } catch { }
        }
    }

    private static string? FindRepoRoot(string start)
    {
        var dir = new DirectoryInfo(start);
        while (dir is not null)
        {
            if (File.Exists(Path.Combine(dir.FullName, "Cargo.toml")) && Directory.Exists(Path.Combine(dir.FullName, "bindings", "dotnet")))
                return dir.FullName;
            dir = dir.Parent;
        }
        return null;
    }

    private static bool RunProcess(string file, string args, string cwd, out string output)
    {
        using var proc = Process.Start(new ProcessStartInfo(file, args)
        {
            WorkingDirectory = cwd,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            UseShellExecute = false,
        })!;
        var stdout = proc.StandardOutput.ReadToEnd();
        var stderr = proc.StandardError.ReadToEnd();
        proc.WaitForExit();
        output = stdout + "\n" + stderr;
        return proc.ExitCode == 0;
    }
}
