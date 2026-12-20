using System;

namespace FerroUI.Avalonia.Interop;

/// <summary>The properties with values that are numbers, states or structs whose changes a class of this package reacts to itself, in
/// <c>OnPropertyChanged</c> or <c>OnOwnPropertyChanged</c>; without names all of them. .NET is told those (<see cref="FerroChanges"/>). Changes of
/// values that are objects are always told.</summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false, AllowMultiple = true)]
public sealed class FerroHearsAttribute(params string[] names) : Attribute
{
    public bool Hears(string name) => names.Length == 0 || Array.IndexOf(names, name) >= 0;
}
