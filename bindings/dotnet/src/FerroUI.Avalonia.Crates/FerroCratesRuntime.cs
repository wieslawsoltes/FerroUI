#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Crates;

/// <summary>An object of a crate of FerroUI that has no class in .NET. Its properties go by their names.</summary>
public readonly struct FerroCrateObjectHandle : IDisposable
{
    public ulong Handle { get; }
    public string TypeName { get; }
    public bool IsValid => Handle != 0;

    internal FerroCrateObjectHandle(ulong handle, string typeName) => (Handle, TypeName) = (handle, typeName);

    private bool Has(string property, out long number) => (number = Handle == 0 ? 0 : FerroNative.ResolvePropertyId(property)) > 0;

    public void SetDouble(string propertyName, double value) { if (Has(propertyName, out long number)) FerroNative.SetF64(Handle, number, value); }
    public void SetInt64(string propertyName, long value) { if (Has(propertyName, out long number)) FerroNative.SetI64(Handle, number, value); }
    public void SetBool(string propertyName, bool value) { if (Has(propertyName, out long number)) FerroNative.SetBool(Handle, number, value); }
    public void SetString(string propertyName, string value) { if (Has(propertyName, out long number)) FerroNative.SetStr16(Handle, number, value); }
    public string GetString(string propertyName) => Has(propertyName, out long number) ? FerroNative.GetString(Handle, number) : string.Empty;

    public void AddChild(FerroCrateObjectHandle child) { if (IsValid && child.IsValid) FerroElementBridge.AddChild(Handle, child.Handle); }

    public void Dispose() => FerroHandleRegistry.ScheduleRelease(Handle);
}

/// <summary>The crates of FerroUI, with their public types and functions, and objects of all types FerroUI has registered.</summary>
public static partial class FerroWorkspace
{
    public static int TotalCrates => FerroCratesCatalog.CrateCount;
    public static int TotalPublicTypes => FerroCratesCatalog.TotalPublicTypes;
    public static int TotalPublicFunctions => FerroCratesCatalog.TotalPublicFunctions;
    public static string CatalogFingerprint => FerroCratesCatalog.CatalogFingerprint;
    public static long NativeRegisteredTypes => FerroBackendHost.RegisteredTypeCount;
    public static IReadOnlyList<FerroCrateDescriptor> AllCrates => FerroCratesCatalog.All;

    private static IReadOnlyList<FerroCrateDescriptor> All(Func<FerroCrateDescriptor, bool> fits) => FerroCratesCatalog.All.Where(fits).ToList();

    public static FerroCrateDescriptor? FindCrate(string crateName) => FerroCratesCatalog.ByName.GetValueOrDefault(crateName);
    public static IReadOnlyList<FerroCrateDescriptor> FindCratesByPrefix(string prefix) => All(crate => crate.CrateName.StartsWith(prefix, StringComparison.OrdinalIgnoreCase));
    public static IReadOnlyList<FerroCrateDescriptor> FindCratesByCategory(string category) => All(crate => string.Equals(crate.Category, category, StringComparison.OrdinalIgnoreCase));
    public static IReadOnlyList<FerroCrateDescriptor> FindCratesContainingType(string typeName) => All(crate => crate.SampleTypes.Contains(typeName, StringComparer.OrdinalIgnoreCase));

    /// <summary>Makes an object of a type by its name: a control of FerroUI, or what a crate has registered.</summary>
    public static FerroCrateObjectHandle CreateNativeObject(string typeName)
    {
        FerroNative.EnsureUiInitialized();
        return FerroNative.IsAvailable ? new(FerroNative.CreateByName(typeName), typeName) : default;
    }

    /// <summary>Makes an object of each of the types with one call.</summary>
    public static ulong[] BatchCreate(ReadOnlySpan<long> typeIds)
    {
        FerroNative.EnsureUiInitialized();
        if (typeIds.IsEmpty || !FerroNative.IsAvailable) return [];
        var handles = new ulong[typeIds.Length];
        FerroNative.BatchCreate(typeIds, handles);
        return handles;
    }

    /// <summary>Loads markup of FerroUI, without the classes of .NET.</summary>
    public static FerroCrateObjectHandle LoadNativeMarkup(string xaml)
    {
        FerroNative.EnsureUiInitialized();
        return FerroNative.IsAvailable ? new(FerroNative.LoadMarkup(xaml), "MarkupRoot") : default;
    }
}
