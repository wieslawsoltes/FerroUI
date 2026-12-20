#nullable enable
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Reflection;
using Avalonia.Utilities;

namespace Avalonia.Platform.Internal
{
    internal interface IAssemblyDescriptor
    {
        Assembly Assembly { get; }
        Dictionary<string, IAssetDescriptor>? Resources { get; }
        Dictionary<string, IAssetDescriptor>? AvaloniaResources { get; }
        string? Name { get; }
    }

    /// <summary>The assets of an assembly: what the build of Avalonia packs into one resource, and the markup that the build of FerroUI
    /// embeds file by file, under the name of the assembly and the path with dots.</summary>
    internal sealed class AssemblyDescriptor : IAssemblyDescriptor
    {
        public Assembly Assembly { get; }
        public string? Name { get; }
        public Dictionary<string, IAssetDescriptor> Resources { get; } = new();
        public Dictionary<string, IAssetDescriptor> AvaloniaResources { get; } = new(new PathComparer());

        public AssemblyDescriptor(Assembly assembly)
        {
            (Assembly, Name) = (assembly, assembly.GetName().Name);
            string start = Name + ".";
            foreach (var name in assembly.IsDynamic ? [] : assembly.GetManifestResourceNames())
            {
                if (name == Constants.AvaloniaResourceName) continue;
                var asset = Resources[name] = new AssemblyResourceDescriptor(assembly, name);
                AvaloniaResources["/" + (name.StartsWith(start, StringComparison.Ordinal) ? name[start.Length..] : name.TrimStart('/'))] = asset;
            }
            using var pack = assembly.IsDynamic ? null : assembly.GetManifestResourceStream(Constants.AvaloniaResourceName);
            if (pack is null) return;
            int length = new BinaryReader(pack).ReadInt32();
            foreach (var entry in AvaloniaResourcesIndexReaderWriter.ReadIndex(new SlicedStream(pack, sizeof(int), length)))
                AvaloniaResources["/" + entry.Path!.TrimStart('/')] = new AvaloniaResourceDescriptor(assembly, sizeof(int) + length + entry.Offset, entry.Size);
        }

        private sealed class PathComparer : IEqualityComparer<string>
        {
            private static char Of(char c) => c == '/' ? '.' : c;
            public bool Equals(string? left, string? right) => left!.Length == right!.Length && !left.Where((c, i) => Of(c) != Of(right[i])).Any();
            public int GetHashCode(string path) => path.Aggregate(17, static (hash, c) => hash * 31 + Of(c));
        }
    }
}
