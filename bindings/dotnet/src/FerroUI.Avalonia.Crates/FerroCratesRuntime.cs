#nullable enable
using System;
using System.Collections.Generic;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Crates;

/// <summary>An object of a crate of FerroUI that has no class in .NET. Its properties go by their names (`parts` of `bridge.json`).</summary>
public readonly partial struct FerroCrateObjectHandle : IDisposable
{
    public ulong Handle { get; }
    public string TypeName { get; }
    public bool IsValid => Handle != 0;

    internal FerroCrateObjectHandle(ulong handle, string typeName) => (Handle, TypeName) = (handle, typeName);

    public void Dispose() => FerroHandleRegistry.ScheduleRelease(Handle);
}

public static partial class FerroWorkspace
{
    public static IReadOnlyList<FerroCrateDescriptor> AllCrates => FerroCratesCatalog.All;

    public static FerroCrateDescriptor? FindCrate(string crateName) => FerroCratesCatalog.ByName.GetValueOrDefault(crateName);
}
