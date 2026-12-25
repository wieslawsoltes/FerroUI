using UnrealBuildTool;
using System.IO;

public class FerroUI : ModuleRules
{
    public FerroUI(ReadOnlyTargetRules Target) : base(Target)
    {
        PCHUsage = ModuleRules.PCHUsageMode.UseExplicitOrSharedPCHs;

        PublicDependencyModuleNames.AddRange(new string[]
        {
            "Core",
            "CoreUObject",
            "Engine",
            "RHI",
            "RenderCore",
            "Renderer",
            "Slate",
            "SlateCore",
            "UMG"
        });

        string RepoRoot = Path.GetFullPath(Path.Combine(ModuleDirectory, "..", "..", "..", "..", ".."));
        PublicIncludePaths.Add(Path.Combine(RepoRoot, "src", "FerroUI.CApi", "include"));
        PublicIncludePaths.Add(Path.Combine(RepoRoot, "bindings", "cpp"));
    }
}
