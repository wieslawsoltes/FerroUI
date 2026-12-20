#nullable enable
using System;

namespace Avalonia
{
    /// <summary>The objects of .NET for those FerroUI gives back.</summary>
    internal static class FerroObjects
    {
        /// <summary>The object of a handle, whose reference it takes over. An element FerroUI made itself gets one of the class asked for.</summary>
        public static T? Take<[System.Diagnostics.CodeAnalysis.DynamicallyAccessedMembers(System.Diagnostics.CodeAnalysis.DynamicallyAccessedMemberTypes.PublicParameterlessConstructor | System.Diagnostics.CodeAnalysis.DynamicallyAccessedMemberTypes.NonPublicConstructors)] T>(ulong handle) where T : AvaloniaObject
            => AvaloniaObject.Existing(handle, static () => (T)Activator.CreateInstance(typeof(T), nonPublic: true)!);
    }
}
