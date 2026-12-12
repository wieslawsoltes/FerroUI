#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Crates;

/// <summary>
/// Zero-boxing handle wrapper for any native Rust control or object instantiated from any
/// of the 184 FerroUI workspace crates (`ferroui-treedatagrid`, `ferrodock-*`, `ferroui-charts`,
/// `ferroui-livecharts`, `ferroedit-*`, `ferroui-webview`, `ferroui-pdf`, `ferroui-inking`,
/// `ferroui-motion`, `ferroui-media3d`, `ferroui-pretext`, `ferroui-protranslate`, etc.).
/// </summary>
public readonly struct FerroCrateObjectHandle : IDisposable
{
    public ulong Handle { get; }
    public string TypeName { get; }
    public bool IsValid => Handle != 0;

    internal FerroCrateObjectHandle(ulong handle, string typeName)
    {
        Handle = handle;
        TypeName = typeName;
    }

    public void SetDouble(string propertyName, double value)
    {
        if (Handle == 0 || !FerroNative.IsAvailable) return;
        var pid = FerroNative.ResolvePropertyId(propertyName);
        if (pid > 0) FerroNative.SetF64(Handle, pid, value);
    }

    public void SetInt64(string propertyName, long value)
    {
        if (Handle == 0 || !FerroNative.IsAvailable) return;
        var pid = FerroNative.ResolvePropertyId(propertyName);
        if (pid > 0) FerroNative.SetI64(Handle, pid, value);
    }

    public void SetBool(string propertyName, bool value)
    {
        if (Handle == 0 || !FerroNative.IsAvailable) return;
        var pid = FerroNative.ResolvePropertyId(propertyName);
        if (pid > 0) FerroNative.SetBool(Handle, pid, value);
    }

    public void SetString(string propertyName, string value)
    {
        if (Handle == 0 || !FerroNative.IsAvailable) return;
        var pid = FerroNative.ResolvePropertyId(propertyName);
        if (pid > 0) FerroNative.SetStr16(Handle, pid, value);
    }

    public string GetString(string propertyName)
    {
        if (Handle == 0 || !FerroNative.IsAvailable) return string.Empty;
        var pid = FerroNative.ResolvePropertyId(propertyName);
        return pid > 0 ? FerroNative.GetString(Handle, pid) : string.Empty;
    }

    public void AddChild(FerroCrateObjectHandle child)
    {
        if (Handle != 0 && child.Handle != 0 && FerroNative.IsAvailable)
            FerroNative.AddChild(Handle, child.Handle);
    }

    public void Dispose()
    {
        if (Handle != 0)
            FerroHandleRegistry.ScheduleRelease(Handle);
    }
}

/// <summary>
/// Unified .NET 11 entry point to query, inspect, and instantiate controls/services across
/// ALL 184 FerroUI Rust workspace crates (11,391 public types, 29,969 public functions).
/// Forward-compatible with ongoing FerroUI C ABI crate-expansion epics (#2089-#2177, #2231-#2234).
/// </summary>
public static class FerroWorkspace
{
    public static int TotalCrates => FerroCratesCatalog.CrateCount;
    public static int TotalPublicTypes => FerroCratesCatalog.TotalPublicTypes;
    public static int TotalPublicFunctions => FerroCratesCatalog.TotalPublicFunctions;
    public static string CatalogFingerprint => FerroCratesCatalog.CatalogFingerprint;
    public static long NativeRegisteredTypes => FerroBackendHost.RegisteredTypeCount;

    public static IReadOnlyList<FerroCrateDescriptor> AllCrates => FerroCratesCatalog.All;

    public static FerroCrateDescriptor? FindCrate(string crateName)
        => FerroCratesCatalog.ByName.TryGetValue(crateName, out var desc) ? desc : null;

    public static IReadOnlyList<FerroCrateDescriptor> FindCratesByPrefix(string prefix)
        => FerroCratesCatalog.All.Where(c => c.CrateName.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)).ToList();

    public static IReadOnlyList<FerroCrateDescriptor> FindCratesByCategory(string category)
        => FerroCratesCatalog.All.Where(c => string.Equals(c.Category, category, StringComparison.OrdinalIgnoreCase)).ToList();

    public static IReadOnlyList<FerroCrateDescriptor> FindCratesContainingType(string typeName)
        => FerroCratesCatalog.All.Where(c => c.SampleTypes.Any(t => string.Equals(t, typeName, StringComparison.OrdinalIgnoreCase))).ToList();

    /// <summary>
    /// Instantiates any registered native FerroUI type by name (covering core controls plus
    /// every dynamically registered crate type exposed through FerroUI's C ABI / MarkupType registry).
    /// </summary>
    public static FerroCrateObjectHandle CreateNativeObject(string typeName)
    {
        if (!FerroNative.IsAvailable) return default;
        FerroNative.EnsureUiInitialized();
        var handle = FerroNative.CreateByName(typeName);
        return new FerroCrateObjectHandle(handle, typeName);
    }

    /// <summary>
    /// Instantiates a batch of native FerroUI objects in one C ABI call (`ferro_avalonia_batch_create`).
    /// </summary>
    public static unsafe ulong[] BatchCreate(ReadOnlySpan<long> typeIds)
    {
        if (typeIds.IsEmpty || !FerroNative.IsAvailable) return Array.Empty<ulong>();
        FerroNative.EnsureUiInitialized();
        var handles = new ulong[typeIds.Length];
        fixed (long* tp = typeIds)
        fixed (ulong* hp = handles)
        {
            FerroNative.Api->BatchCreate(tp, typeIds.Length, hp);
        }
        return handles;
    }

    /// <summary>
    /// Loads a native FerroUI XAML/markup subtree directly in Rust (`ferro_markup_load`).
    /// </summary>
    public static FerroCrateObjectHandle LoadNativeMarkup(string xaml)
    {
        if (!FerroNative.IsAvailable) return default;
        FerroNative.EnsureUiInitialized();
        var h = FerroBackendHost.LoadMarkup(xaml);
        return new FerroCrateObjectHandle(h, "MarkupRoot");
    }

    // Domain crate groups for discoverability across all 184 FerroUI crates
    public static IReadOnlyList<FerroCrateDescriptor> DockCrates => FindCratesByPrefix("ferrodock");
    public static IReadOnlyList<FerroCrateDescriptor> EditorCrates => FindCratesByPrefix("ferroedit");
    public static IReadOnlyList<FerroCrateDescriptor> TreeDataGridCrates => FerroCratesCatalog.All.Where(c => c.CrateName.Contains("treedatagrid", StringComparison.OrdinalIgnoreCase)).ToList();
    public static IReadOnlyList<FerroCrateDescriptor> ChartCrates => FerroCratesCatalog.All.Where(c => c.CrateName.Contains("chart", StringComparison.OrdinalIgnoreCase)).ToList();
    public static IReadOnlyList<FerroCrateDescriptor> ThemeCrates => FindCratesByPrefix("ferroui-themes");
    public static IReadOnlyList<FerroCrateDescriptor> RenderingCrates => FerroCratesCatalog.All.Where(c => c.Category == "rendering-backend").ToList();
    public static IReadOnlyList<FerroCrateDescriptor> PlatformCrates => FerroCratesCatalog.All.Where(c => c.Category == "windowing-backend").ToList();
    public static IReadOnlyList<FerroCrateDescriptor> ReactiveCrates => FerroCratesCatalog.All.Where(c => c.CrateName.Contains("reactive", StringComparison.OrdinalIgnoreCase) || c.CrateName.Contains("dynamic", StringComparison.OrdinalIgnoreCase)).ToList();
    public static IReadOnlyList<FerroCrateDescriptor> DiagnosticsCrates => FerroCratesCatalog.All.Where(c => c.CrateName.Contains("devtools", StringComparison.OrdinalIgnoreCase) || c.CrateName.Contains("diagnostics", StringComparison.OrdinalIgnoreCase) || c.CrateName.Contains("mcp", StringComparison.OrdinalIgnoreCase) || c.CrateName.Contains("hotreload", StringComparison.OrdinalIgnoreCase)).ToList();
}
