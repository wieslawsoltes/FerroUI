using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.RegularExpressions;

namespace FerroUI.DotNet.Generator;

/// <summary>
/// Emits a complete, buildable .NET project workspace (solution, MSBuild props/targets, project files,
/// signing keys, runtime kernel files, support libraries, and markup source generator) for any
/// configured <see cref="ProjectionProfile"/>.
/// </summary>
internal static class ProjectFileEmitter
{
    private static readonly string[] SupportSuffixes = ["Interop", "Backends", "Crates", "Themes.Extras"];

    public static void EmitWorkspace(
        string repoRoot,
        ProjectionProfile repoProfile,
        ProjectionProfile targetProfile,
        string outDir)
    {
        var srcDotNet = Path.Combine(repoRoot, "bindings", "dotnet");
        var outFull = Path.GetFullPath(outDir);
        Directory.CreateDirectory(outFull);

        var from = repoProfile.Target;
        var to = targetProfile.Target;

        // Build the exact set of projected API identifiers in the repo profile (from.TypePrefix)
        // so cross-profile projection rewrites UI API types/members cleanly without renaming internal C ABI bridge types.
        HashSet<string>? repoApiIdents = null;
        if (targetProfile.ProjectedApiSuffixes.Count > 0 && from.TypePrefix != to.TypePrefix)
        {
            repoApiIdents = new HashSet<string>(StringComparer.Ordinal);
            foreach (var srcIdent in targetProfile.ProjectedApiSuffixes)
                repoApiIdents.Add(srcIdent.Replace(targetProfile.Source.TypePrefix, from.TypePrefix, StringComparison.Ordinal));
            // Also include common runtime-only UI helper identifiers with the API prefix
            foreach (var extra in new[]
            {
                $"{from.TypePrefix}Resource", $"{from.TypePrefix}ResourcesEntry", $"{from.TypePrefix}ResourcesIndex",
                $"{from.TypePrefix}ResourcesIndexEntry", $"{from.TypePrefix}ResourcesIndexReaderWriter",
                $"About{from.TypePrefix}Dialog", $"{from.TypePrefix}DialogsInternalViewModelBase",
                $"Use{from.TypePrefix}Native", $"Build{from.TypePrefix}App",
                $"Disable{from.TypePrefix}AppDelegate", $"Register{from.TypePrefix}ServiceWorker",
                $"{from.TypePrefix}ServiceWorkerScope", $"{from.TypePrefix}NativeLibraryPath",
                $"To{from.TypePrefix}", $"To{from.TypePrefix}Rect", $"To{from.TypePrefix}PixelRect",
                $"__{from.TypePrefix}Reserved", $"{from.TypePrefix}UseCompiledBindingsByDefault",
                $"{from.TypePrefix}XamlCreateSourceInfo",
            })
                repoApiIdents.Add(extra);
        }

        // 1. Copy signing keys if configured
        CopySigningKey(targetProfile, "", srcDotNet, outFull);
        foreach (var suffix in targetProfile.Target.SigningKeyOverrides.Keys)
            CopySigningKey(targetProfile, suffix, srcDotNet, outFull);

        // 2. Emit Directory.Build.props, Directory.Build.targets, links.props, whole.props
        WriteProps(outFull, to);
        WriteTargets(outFull, repoRoot, to);
        WriteLinksProps(srcDotNet, outFull, from, to);
        File.WriteAllText(Path.Combine(outFull, "whole.props"), "<Project />\n");

        // 3. Emit all 29 UI library projects & projected runtime sources
        var slnProjects = new List<string>();
        foreach (var suffix in targetProfile.Assemblies)
        {
            var repoAsm = from.AssemblyName(suffix);
            var targetAsm = to.AssemblyName(suffix);
            var repoProjDir = Path.Combine(srcDotNet, "src", repoAsm);
            var targetProjDir = Path.Combine(outFull, "src", targetAsm);
            Directory.CreateDirectory(targetProjDir);

            var repoCsproj = Path.Combine(repoProjDir, $"{repoAsm}.csproj");
            if (File.Exists(repoCsproj))
            {
                var projXml = RewriteProjectXml(File.ReadAllText(repoCsproj), suffix, from, to, isSupport: false, repoRoot);
                File.WriteAllText(Path.Combine(targetProjDir, $"{targetAsm}.csproj"), projXml);
                slnProjects.Add($"src/{targetAsm}/{targetAsm}.csproj");
            }

            // Copy & project Runtime/*.cs files
            var repoRuntimeDir = Path.Combine(repoProjDir, "Runtime");
            if (Directory.Exists(repoRuntimeDir))
            {
                var targetRuntimeDir = Path.Combine(targetProjDir, "Runtime");
                Directory.CreateDirectory(targetRuntimeDir);
                foreach (var file in Directory.GetFiles(repoRuntimeDir, "*.cs", SearchOption.AllDirectories))
                {
                    var rel = Path.GetRelativePath(repoRuntimeDir, file);
                    var mappedRel = MapFileName(rel, from, to);
                    var dst = Path.Combine(targetRuntimeDir, mappedRel);
                    Directory.CreateDirectory(Path.GetDirectoryName(dst)!);
                    var code = File.ReadAllText(file);
                    var projected = from.RootNamespace == to.RootNamespace && from.TypePrefix == to.TypePrefix && from.SupportPrefix == to.SupportPrefix
                        ? code
                        : ProjectionRewriter.Rewrite(code, from, to, repoApiIdents, rewriteSupport: true);
                    if (suffix == "Skia" && targetAsm != repoAsm && mappedRel == "SkiaRuntime.cs")
                    {
                        projected = projected
                            .Replace("SKCanvas.CreateBorrowed((nint)canvas)", "SkiaAccess.CreateBorrowed(null, (nint)canvas)", StringComparison.Ordinal)
                            .Replace("_lent.RebindBorrowed((nint)canvas)", "SkiaAccess.RebindBorrowed(_lent, (nint)canvas)", StringComparison.Ordinal)
                            .Replace("_lent!.InvalidateBorrowed()", "SkiaAccess.InvalidateBorrowed(_lent!)", StringComparison.Ordinal);
                        var genDir = Path.Combine(targetProjDir, "Generated");
                        Directory.CreateDirectory(genDir);
                        File.WriteAllText(Path.Combine(genDir, "SkiaAccess.g.cs"), $$"""
                            // <auto-generated/>
                            #nullable enable
                            namespace {{to.Namespace("Skia")}}
                            {
                                internal static class SkiaAccess
                                {
                                    [global::System.Runtime.CompilerServices.UnsafeAccessor(global::System.Runtime.CompilerServices.UnsafeAccessorKind.StaticMethod, Name = "CreateBorrowed")]
                                    internal static extern global::SkiaSharp.SKCanvas CreateBorrowed(global::SkiaSharp.SKCanvas? _, nint rawCanvasPtr);
                                    [global::System.Runtime.CompilerServices.UnsafeAccessor(global::System.Runtime.CompilerServices.UnsafeAccessorKind.Method, Name = "RebindBorrowed")]
                                    internal static extern void RebindBorrowed(global::SkiaSharp.SKCanvas canvas, nint rawCanvasPtr);
                                    [global::System.Runtime.CompilerServices.UnsafeAccessor(global::System.Runtime.CompilerServices.UnsafeAccessorKind.Method, Name = "InvalidateBorrowed")]
                                    internal static extern void InvalidateBorrowed(global::SkiaSharp.SKCanvas canvas);
                                }
                            }
                            """ + "\n");
                    }
                    File.WriteAllText(dst, projected);
                }
            }
        }

        // 4. Emit support projects (Interop, Backends, Crates, Themes.Extras)
        foreach (var suffix in SupportSuffixes)
        {
            var repoAsm = $"{from.SupportPrefix}.{suffix}";
            var targetAsm = $"{to.SupportPrefix}.{suffix}";
            var repoProjDir = Path.Combine(srcDotNet, "src", repoAsm);
            var targetProjDir = Path.Combine(outFull, "src", targetAsm);
            if (!Directory.Exists(repoProjDir)) continue;
            Directory.CreateDirectory(targetProjDir);

            var repoCsproj = Path.Combine(repoProjDir, $"{repoAsm}.csproj");
            if (File.Exists(repoCsproj))
            {
                var projXml = RewriteProjectXml(File.ReadAllText(repoCsproj), suffix, from, to, isSupport: true, repoRoot);
                File.WriteAllText(Path.Combine(targetProjDir, $"{targetAsm}.csproj"), projXml);
                slnProjects.Add($"src/{targetAsm}/{targetAsm}.csproj");
            }

            foreach (var file in Directory.GetFiles(repoProjDir, "*.cs", SearchOption.AllDirectories))
            {
                var rel = Path.GetRelativePath(repoProjDir, file).Replace('\\', '/');
                if (rel.StartsWith("obj/", StringComparison.Ordinal) || rel.StartsWith("bin/", StringComparison.Ordinal)) continue;
                // Generator will emit FerroPublicKeys.g.cs, FerroEnums.g.cs, FerroAbi.g.cs, FerroCrates.g.cs fresh
                var name = Path.GetFileName(file);
                if (rel.StartsWith("Generated/", StringComparison.Ordinal)
                    && name is "FerroPublicKeys.g.cs" or "FerroEnums.g.cs" or "FerroAbi.g.cs" or "FerroCrates.g.cs")
                    continue;
                var dst = Path.Combine(targetProjDir, rel);
                Directory.CreateDirectory(Path.GetDirectoryName(dst)!);
                var code = File.ReadAllText(file);
                var projected = from.RootNamespace == to.RootNamespace && from.TypePrefix == to.TypePrefix && from.SupportPrefix == to.SupportPrefix
                    ? code
                    : ProjectionRewriter.Rewrite(code, from, to, repoApiIdents, rewriteSupport: true);
                File.WriteAllText(dst, projected);
            }
        }

        // 5. Emit markup source generator project
        var repoGenDir = Path.Combine(srcDotNet, "tools", $"{from.SupportPrefix}.Generators");
        if (Directory.Exists(repoGenDir))
        {
            var targetGenAsm = $"{to.SupportPrefix}.Generators";
            var targetGenDir = Path.Combine(outFull, "tools", targetGenAsm);
            Directory.CreateDirectory(targetGenDir);
            var repoCsproj = Path.Combine(repoGenDir, $"{from.SupportPrefix}.Generators.csproj");
            if (File.Exists(repoCsproj))
            {
                var xml = File.ReadAllText(repoCsproj).Replace($"{from.SupportPrefix}.Generators", targetGenAsm, StringComparison.Ordinal);
                File.WriteAllText(Path.Combine(targetGenDir, $"{targetGenAsm}.csproj"), xml);
                slnProjects.Add($"tools/{targetGenAsm}/{targetGenAsm}.csproj");
            }
            foreach (var file in Directory.GetFiles(repoGenDir, "*.cs"))
            {
                var code = File.ReadAllText(file);
                var projected = from.RootNamespace == to.RootNamespace && from.TypePrefix == to.TypePrefix && from.SupportPrefix == to.SupportPrefix
                    ? code
                    : ProjectionRewriter.Rewrite(code, from, to, repoApiIdents, rewriteSupport: true);
                File.WriteAllText(Path.Combine(targetGenDir, Path.GetFileName(file)), projected);
            }
        }

        // 6. Emit buildTransitive props/targets for packaging
        var repoBuildDir = Path.Combine(srcDotNet, "packages", "buildTransitive");
        if (Directory.Exists(repoBuildDir))
        {
            var targetBuildDir = Path.Combine(outFull, "packages", "buildTransitive");
            Directory.CreateDirectory(targetBuildDir);
            foreach (var file in Directory.GetFiles(repoBuildDir))
            {
                var name = Path.GetFileName(file).Replace(from.PackagePrefix, to.PackagePrefix, StringComparison.Ordinal);
                var text = File.ReadAllText(file)
                    .Replace(from.PackagePrefix, to.PackagePrefix, StringComparison.Ordinal)
                    .Replace(from.SupportPrefix, to.SupportPrefix, StringComparison.Ordinal)
                    .Replace(from.ResourceItem, to.ResourceItem, StringComparison.Ordinal)
                    .Replace(from.AssetScheme + "://", to.AssetScheme + "://", StringComparison.Ordinal);
                if (from.AssemblyPrefix != to.AssemblyPrefix)
                    text = text.Replace($"'{from.AssemblyPrefix}.'", $"'{to.AssemblyPrefix}.'", StringComparison.Ordinal)
                               .Replace($"^{from.AssemblyPrefix}", $"^{to.AssemblyPrefix}", StringComparison.Ordinal);
                File.WriteAllText(Path.Combine(targetBuildDir, name), text);
            }
        }

        // 7. Emit solution (.slnx)
        var sln = new StringBuilder("<Solution>\n");
        foreach (var proj in slnProjects.OrderBy(static p => p, StringComparer.Ordinal))
            sln.AppendLine($"  <Project Path=\"{proj}\" />");
        sln.AppendLine("</Solution>");
        File.WriteAllText(Path.Combine(outFull, to.SolutionName), sln.ToString());
    }

    private static void CopySigningKey(ProjectionProfile profile, string suffix, string srcDotNet, string outDir)
    {
        var rel = profile.Target.SigningKeyFor(suffix);
        if (string.IsNullOrWhiteSpace(rel)) return;
        var src = profile.ResolveSigningKeyPath(suffix, srcDotNet);
        if (src is null || !File.Exists(src)) return;
        var dst = Path.IsPathRooted(rel) ? Path.Combine(outDir, "keys", Path.GetFileName(rel)) : Path.Combine(outDir, rel);
        Directory.CreateDirectory(Path.GetDirectoryName(dst)!);
        File.Copy(src, dst, overwrite: true);
    }

    private static void WriteProps(string outDir, ProjectionIdentity to)
    {
        var keyRel = string.IsNullOrWhiteSpace(to.SigningKey) ? "" : (Path.IsPathRooted(to.SigningKey) ? $"keys/{Path.GetFileName(to.SigningKey)}" : to.SigningKey);
        var signingBlock = string.IsNullOrWhiteSpace(keyRel) ? "" : $"""
                <SignAssembly>true</SignAssembly>
                <PublicSign>true</PublicSign>
                <AssemblyOriginatorKeyFile>$(MSBuildThisFileDirectory){keyRel}</AssemblyOriginatorKeyFile>
            """;
        var asmVer = to.AssemblyVersion.EndsWith(".0", StringComparison.Ordinal) && to.AssemblyVersion.Count(static c => c == '.') == 3
            ? to.AssemblyVersion : $"{to.AssemblyVersion}.0";
        var content = $$"""
            <Project>
              <PropertyGroup>
                <TargetFramework>net11.0</TargetFramework>
                <LangVersion>latest</LangVersion>
                <DefineConstants>$(DefineConstants);NET7SDK</DefineConstants>
                <Nullable>enable</Nullable>
                <ImplicitUsings>disable</ImplicitUsings>
                <AllowUnsafeBlocks>true</AllowUnsafeBlocks>
                <Deterministic>true</Deterministic>
                <ProduceReferenceAssembly>true</ProduceReferenceAssembly>
                <ProduceReferenceAssemblyInOutDir>true</ProduceReferenceAssemblyInOutDir>
                <GenerateDocumentationFile>false</GenerateDocumentationFile>
                <FerroAssemblyVersion>{{asmVer}}</FerroAssemblyVersion>
                <FerroPackageVersion>{{to.PackageVersion}}</FerroPackageVersion>
                <NoWarn>$(NoWarn);CS0108;CS0109;CS0114;CS0067;CS0169;CS0414;CS0618;CS0649;CS0809;CS1591;CS8600;CS8601;CS8602;CS8603;CS8604;CS8618;CS8625;CS8765;CS8766;CS8767;CS8769;CS8981;SYSLIB0001;SYSLIB0011;SYSLIB0014;SYSLIB0021;SYSLIB0050;SYSLIB0051;SYSLIB0057;NU5104;NU5128;NU5131</NoWarn>
              </PropertyGroup>
              <PropertyGroup Condition="$(MSBuildProjectDirectory.Replace('\', '/').Contains('/src/'))">
                <AssemblyVersion>{{asmVer}}</AssemblyVersion>
                <FileVersion>{{asmVer}}</FileVersion>
                <InformationalVersion>{{to.PackageVersion}}</InformationalVersion>
            {{signingBlock}}
                <IsAotCompatible>true</IsAotCompatible>
                <EnableTrimAnalyzer>false</EnableTrimAnalyzer>
                <EnableAotAnalyzer>false</EnableAotAnalyzer>
                <EnableSingleFileAnalyzer>false</EnableSingleFileAnalyzer>
              </PropertyGroup>
            </Project>
            """;
        File.WriteAllText(Path.Combine(outDir, "Directory.Build.props"), content + "\n");
    }

    private static void WriteTargets(string outDir, string repoRoot, ProjectionIdentity to)
    {
        var ferroSrc = Path.GetFullPath(Path.Combine(repoRoot, "src")).Replace('\\', '/');
        var content = $$"""
            <Project>
              <Import Project="links.props" />
              <PropertyGroup>
                <FerroSource>{{ferroSrc}}/</FerroSource>
              </PropertyGroup>
              <ItemGroup>
                <EmbeddedResource Include="@(FerroLinkedResource->'$(FerroSource)%(Identity)')" Link="Linked/%(Filename)%(Extension)" />
                <EmbeddedResource Include="$(IntermediateOutputPath)linked.assets" LogicalName="{{to.ResourcesBlob}}" Condition="'@(FerroLinkedAsset)' != ''" />
              </ItemGroup>
              <UsingTask TaskName="PackAssets" TaskFactory="RoslynCodeTaskFactory" AssemblyFile="$(MSBuildToolsPath)/Microsoft.Build.Tasks.Core.dll">
                <ParameterGroup>
                  <Files ParameterType="Microsoft.Build.Framework.ITaskItem[]" Required="true" />
                  <Output ParameterType="System.String" Required="true" />
                </ParameterGroup>
                <Task>
                  <Using Namespace="System.IO" />
                  <Code Type="Fragment" Language="cs"><![CDATA[
                    var index = new MemoryStream();
                    var entries = new BinaryWriter(index);
                    entries.Write(2);
                    entries.Write(Files.Length);
                    int at = 0;
                    foreach (var file in Files)
                    {
                        int length = (int)new FileInfo(file.ItemSpec).Length;
                        entries.Write(file.GetMetadata("Address"));
                        entries.Write(at);
                        entries.Write(length);
                        at += length;
                    }
                    using (var packed = new BinaryWriter(File.Create(Output)))
                    {
                        packed.Write((int)index.Length);
                        packed.Write(index.ToArray());
                        foreach (var file in Files) packed.Write(File.ReadAllBytes(file.ItemSpec));
                    }
                  ]]></Code>
                </Task>
              </UsingTask>
              <Target Name="PackLinkedAssets" BeforeTargets="PrepareResources;CoreCompile" Condition="'@(FerroLinkedAsset)' != ''"
                      Inputs="@(FerroLinkedAsset->'$(FerroSource)%(Identity)');$(MSBuildThisFileDirectory)links.props;$(MSBuildThisFileFullPath)" Outputs="$(IntermediateOutputPath)linked.assets">
                <ItemGroup>
                  <_PackedAsset Include="@(FerroLinkedAsset->'$(FerroSource)%(Identity)')" />
                </ItemGroup>
                <MakeDir Directories="$(IntermediateOutputPath)" />
                <PackAssets Files="@(_PackedAsset)" Output="$(IntermediateOutputPath)linked.assets" />
              </Target>
            </Project>
            """;
        File.WriteAllText(Path.Combine(outDir, "Directory.Build.targets"), content + "\n");
    }

    private static void WriteLinksProps(string srcDotNet, string outDir, ProjectionIdentity from, ProjectionIdentity to)
    {
        var dialogs = to.AssemblyName("Dialogs");
        var fonts = to.AssemblyName("Fonts.Inter");
        var content = $$"""
            <Project>
              <ItemGroup Condition="'$(MSBuildProjectName)' == '{{dialogs}}'">
                <FerroLinkedResource Include="FerroUI.Dialogs/AboutFerroDialog.xaml" LogicalName="/About{{to.TypePrefix}}Dialog.xaml" />
              </ItemGroup>
              <ItemGroup Condition="'$(MSBuildProjectName)' == '{{fonts}}'">
                <FerroLinkedAsset Include="FerroUI.Fonts.Inter/Assets/Inter-Bold.ttf" Address="/Assets/Inter-Bold.ttf" />
                <FerroLinkedAsset Include="FerroUI.Fonts.Inter/Assets/Inter-Light.ttf" Address="/Assets/Inter-Light.ttf" />
                <FerroLinkedAsset Include="FerroUI.Fonts.Inter/Assets/Inter-Medium.ttf" Address="/Assets/Inter-Medium.ttf" />
                <FerroLinkedAsset Include="FerroUI.Fonts.Inter/Assets/Inter-Regular.ttf" Address="/Assets/Inter-Regular.ttf" />
                <FerroLinkedAsset Include="FerroUI.Fonts.Inter/Assets/Inter-SemiBold.ttf" Address="/Assets/Inter-SemiBold.ttf" />
                <FerroLinkedAsset Include="FerroUI.Fonts.Inter/Assets/Inter-Thin.ttf" Address="/Assets/Inter-Thin.ttf" />
              </ItemGroup>
            </Project>
            """;
        File.WriteAllText(Path.Combine(outDir, "links.props"), content + "\n");
    }

    private static string RewriteProjectXml(string xml, string suffix, ProjectionIdentity from, ProjectionIdentity to, bool isSupport, string repoRoot)
    {
        var s = xml;
        if (from.SupportPrefix != to.SupportPrefix)
            s = s.Replace(from.SupportPrefix, to.SupportPrefix, StringComparison.Ordinal);
        if (from.AssemblyPrefix != to.AssemblyPrefix)
        {
            s = Regex.Replace(s, $@"\b{Regex.Escape(from.AssemblyPrefix)}\.(?!DotNet\.|SkiaSharp\.)", to.AssemblyPrefix + ".");
            s = s.Replace($">{from.AssemblyPrefix}<", $">{to.AssemblyPrefix}<", StringComparison.Ordinal);
            s = s.Replace($"../{from.AssemblyPrefix}/{from.AssemblyPrefix}.csproj", $"../{to.AssemblyPrefix}/{to.AssemblyPrefix}.csproj", StringComparison.Ordinal);
            s = s.Replace($";{from.AssemblyPrefix};", $";{to.AssemblyPrefix};", StringComparison.Ordinal);
            s = s.Replace($"\"{from.AssemblyPrefix};", $"\"{to.AssemblyPrefix};", StringComparison.Ordinal);
            s = s.Replace($";{from.AssemblyPrefix}\"", $";{to.AssemblyPrefix}\"", StringComparison.Ordinal);
        }
        if (from.RemoteProtocolDefine != to.RemoteProtocolDefine)
            s = s.Replace(from.RemoteProtocolDefine, to.RemoteProtocolDefine, StringComparison.Ordinal);

        // Apply per-assembly version or signing key overrides if specified by the target profile
        var extraProps = new StringBuilder();
        if (!isSupport && to.AssemblyVersionOverrides.TryGetValue(suffix, out var verOverride))
            extraProps.AppendLine($"    <AssemblyVersion>{verOverride}</AssemblyVersion>");
        if (!isSupport && to.SigningKeyOverrides.TryGetValue(suffix, out var keyOverride))
            extraProps.AppendLine($"    <AssemblyOriginatorKeyFile>$(MSBuildThisFileDirectory)../../{keyOverride}</AssemblyOriginatorKeyFile>");
        if (extraProps.Length > 0)
            s = s.Replace("  </PropertyGroup>", extraProps + "  </PropertyGroup>", StringComparison.Ordinal);

        // Resolve relative SkiaSharp references to absolute paths so emitted workspaces build from any output directory.
        var skiaDir = Path.GetFullPath(Path.Combine(repoRoot, "bindings", "skia", "src")).Replace('\\', '/');
        s = s.Replace("../../../skia/src/", skiaDir + "/", StringComparison.Ordinal);
        return s;
    }

    private static string MapFileName(string relPath, ProjectionIdentity from, ProjectionIdentity to)
    {
        if (from.TypePrefix == to.TypePrefix) return relPath;
        if (relPath.Equals($"{from.TypePrefix}ObjectRuntime.cs", StringComparison.Ordinal))
            return $"{to.TypePrefix}ObjectRuntime.cs";
        if (relPath.Equals($"{from.TypePrefix}PropertyRuntime.cs", StringComparison.Ordinal))
            return $"{to.TypePrefix}PropertyRuntime.cs";
        return relPath;
    }
}
