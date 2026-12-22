// What the public members of SkiaSharp answer: every method, property and constructor of the assembly beside the program is called with the same samples, and each
// answer is one line. scripts/skia_answers.py runs it with the official package and with FerroUI.SkiaSharp, and compares the lines.
//
//   (no arguments)       every type, each in a process of its own: a call that ends its process costs one line, not the rest
//   --type NAME FIRST    the members of one type, from the one with this number
#nullable enable
using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Reflection.Emit;
using System.Text;
using SkiaSharp;

internal static class Program
{
    private const int Rounds = 2;
    private static int s_asked;

    private static int Main(string[] args)
    {
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
        Console.OutputEncoding = new UTF8Encoding(false);
        if (args is ["--type", var name, var first])
        {
            Ask(typeof(SKPaint).Assembly.GetType(name, true)!, int.Parse(first));
            return 0;
        }
        foreach (var type in typeof(SKPaint).Assembly.GetExportedTypes().Where(IsAsked).OrderBy(type => type.FullName, StringComparer.Ordinal))
            for (int next = 0; next >= 0;)
                next = InProcess(type, next);
        return 0;
    }

    /// <summary>Asks a type in a process of its own; the number to go on with where the process ended in the middle, or -1.</summary>
    private static int InProcess(Type type, int first)
    {
        var start = new ProcessStartInfo(Environment.ProcessPath!) { RedirectStandardOutput = true, RedirectStandardError = true, StandardOutputEncoding = Encoding.UTF8 };
        if (Path.GetFileNameWithoutExtension(Environment.ProcessPath) == "dotnet") start.ArgumentList.Add(typeof(Program).Assembly.Location);
        foreach (var argument in new[] { "--type", type.FullName!, first.ToString() }) start.ArgumentList.Add(argument);
        using var process = Process.Start(start)!;
        process.ErrorDataReceived += static (_, _) => { };
        process.BeginErrorReadLine();
        string? asked = null;
        while (process.StandardOutput.ReadLine() is { } line)
        {
            if (line.StartsWith('>')) { asked = line; continue; }
            Console.WriteLine(line);
            asked = null;
        }
        if (!process.WaitForExit(60000)) process.Kill();
        if (asked is null) return -1;
        var parts = asked.Split(' ', 3);
        Console.WriteLine($"{parts[2]} = the process ended");
        return int.Parse(parts[1]) + 1;
    }

    private static bool IsAsked(Type type) => !type.IsGenericTypeDefinition && !type.IsByRefLike && !typeof(Delegate).IsAssignableFrom(type) && !typeof(Attribute).IsAssignableFrom(type) && !type.IsInterface && !IsOfGpu(type)
        && type.Namespace == "SkiaSharp" && !type.Name.StartsWith("SKAbstract") && !type.Name.StartsWith("SKManaged") && type.Name is not ("SKNativeObject" or "SKObject" or "SKTraceMemoryDump" or "SKDrawable");

    /// <summary>What needs a GPU is not asked: there is none here that both libraries draw with.</summary>
    private static bool IsOfGpu(Type type)
    {
        if (type.HasElementType) return IsOfGpu(type.GetElementType()!);
        return type.Name.StartsWith("GR") || type.Name.StartsWith("Gr") || type.Name.StartsWith("SKGraphite") || type.Name.StartsWith("SKSwapChain") || type.Name.StartsWith("SKGL") || type.Name.StartsWith("SKMetal");
    }

    private static void Ask(Type type, int first)
    {
        // A member that does not come back within ten seconds ends the process, as one that ends it by itself.
        int before = -1;
        using var watch = new System.Threading.Timer(_ => { if (before == s_asked) Process.GetCurrentProcess().Kill(); before = s_asked; }, null, 10000, 10000);
        const BindingFlags all = BindingFlags.Public | BindingFlags.Instance | BindingFlags.Static | BindingFlags.DeclaredOnly;
        var members = type.GetConstructors(all).Cast<MethodBase>().Concat(type.GetMethods(all)).Where(IsAsked).Select(member => (Name: NameOf(type, member), Member: member))
            .OrderBy(member => member.Name, StringComparer.Ordinal).ToArray();
        for (int i = first; i < members.Length; i++)
            for (int round = 0; round < Rounds; round++)
            {
                string name = $"{members[i].Name}#{round}";
                s_asked++;
                Console.WriteLine($"> {i} {name}");
                Console.Out.Flush();
                Console.WriteLine($"{name} = {AnswerOf(type, members[i].Member, new Samples(members[i].Name, round))}");
            }
    }

    private static bool IsAsked(MethodBase member)
    {
        if (member.IsGenericMethodDefinition || member.Name is "Finalize" or "GetHashCode" or "GetType" or "Dispose" or "get_Handle" or "CreateUninitialized" or "PurgeAllCaches" or "GetEnumerator" or "ToString") return false;
        // The fonts of the machine, files that are written, and what the caller has to give memory for.
        if (member.Name is "OpenStream" or "Serialize" or "CreateXps" or "DumpMemoryStatistics" || member.DeclaringType!.Name is "SKFileWStream" or "SKManagedWStream") return false;
        return !member.GetParameters().Any(parameter => IsOfGpu(parameter.ParameterType) || typeof(Delegate).IsAssignableFrom(parameter.ParameterType) && !parameter.HasDefaultValue || parameter.ParameterType.IsPointer
            || parameter.ParameterType.IsByRef && parameter.ParameterType.GetElementType()!.IsByRefLike);
    }

    private static string NameOf(Type type, MethodBase member)
        => $"{type.FullName!["SkiaSharp.".Length..].Replace('+', '.')}.{(member is ConstructorInfo ? "new" : member.Name)}({string.Join(", ", member.GetParameters().Select(parameter => $"{TypeName(parameter.ParameterType)} {parameter.Name}"))})";

    private static string TypeName(Type type)
        => type.IsByRef ? $"ref {TypeName(type.GetElementType()!)}" : type.IsArray ? $"{TypeName(type.GetElementType()!)}[]"
        : type.IsGenericType ? $"{type.Name[..type.Name.IndexOf('`')]}<{string.Join(", ", type.GetGenericArguments().Select(TypeName))}>" : type.Name;

    private static string AnswerOf(Type type, MethodBase member, Samples samples)
    {
        object?[] given;
        object? self = null;
        try
        {
            given = member.GetParameters().Select(parameter => samples.Of(parameter, member)).ToArray();
            if (!member.IsStatic && member is MethodInfo && (self = samples.Of(type)) is null) return "no sample of the object";
        }
        catch (Exception fault)
        {
            return $"no sample: {Fault(fault)}";
        }
        var says = new StringBuilder();
        try
        {
            object? answer = Call.Of(member, self, given);
            says.Append(member is MethodInfo { ReturnType: var returned } && returned == typeof(void) ? "done" : Describe.Of(answer));
        }
        catch (Exception fault)
        {
            says.Append(Fault(fault));
        }
        var parameters = member.GetParameters();
        for (int i = 0; i < given.Length; i++)
            if (parameters[i].ParameterType is var kind && (kind.IsByRef && !parameters[i].IsIn || kind.IsArray || kind.IsByRefLike && kind.Name.StartsWith("Span") || typeof(SKNativeObject).IsAssignableFrom(kind) && IsWritten(kind)))
                says.Append($" | {parameters[i].Name}: {Describe.Of(given[i])}");
        if (self is not null && !member.Name.StartsWith("get_") && !type.IsEnum) says.Append($" | this: {Describe.Of(self)}");
        return says.ToString();
    }

    private static bool IsWritten(Type type) => type == typeof(SKPath) || type == typeof(SKBitmap) || type == typeof(SKCanvas) || type == typeof(SKRegion);

    internal static string Fault(Exception fault)
    {
        while (fault is TargetInvocationException { InnerException: { } inner }) fault = inner;
        return $"throws {fault.GetType().Name}";
    }
}

/// <summary>Calls a member. Reflection has no spans: those come of arrays, and go into arrays.</summary>
internal static class Call
{
    internal static object? Of(MethodBase member, object? self, object?[] given)
    {
        var returned = (member as MethodInfo)?.ReturnType;
        if (returned?.IsByRefLike != true && !member.GetParameters().Any(parameter => parameter.ParameterType.IsByRefLike))
            return member is ConstructorInfo constructor ? constructor.Invoke(given) : member.Invoke(self, given);
        var call = new DynamicMethod("", typeof(object), [typeof(object), typeof(object[])], typeof(Call).Module, true);
        var il = call.GetILGenerator();
        var type = member.DeclaringType!;
        if (!member.IsStatic && member is MethodInfo)
        {
            il.Emit(OpCodes.Ldarg_0);
            il.Emit(type.IsValueType ? OpCodes.Unbox : OpCodes.Castclass, type);
        }
        var parameters = member.GetParameters();
        var places = new LocalBuilder?[parameters.Length];
        for (int i = 0; i < parameters.Length; i++)
        {
            var kind = parameters[i].ParameterType;
            var of = kind.IsByRef ? kind.GetElementType()! : kind;
            il.Emit(OpCodes.Ldarg_1);
            il.Emit(OpCodes.Ldc_I4, i);
            il.Emit(OpCodes.Ldelem_Ref);
            if (of.IsByRefLike)
            {
                var array = of.GetGenericArguments()[0].MakeArrayType();
                il.Emit(OpCodes.Castclass, array);
                il.Emit(OpCodes.Call, of.GetMethod("op_Implicit", [array])!);
            }
            else il.Emit(OpCodes.Unbox_Any, of);
            if (!kind.IsByRef) continue;
            places[i] = il.DeclareLocal(of);
            il.Emit(OpCodes.Stloc, places[i]!);
            il.Emit(OpCodes.Ldloca, places[i]!);
        }
        if (member is ConstructorInfo made)
        {
            il.Emit(OpCodes.Newobj, made);
            if (type.IsValueType) il.Emit(OpCodes.Box, type);
        }
        else
        {
            il.Emit(member.IsStatic || type.IsValueType ? OpCodes.Call : OpCodes.Callvirt, (MethodInfo)member);
            if (returned == typeof(void)) il.Emit(OpCodes.Ldnull);
            else if (returned!.IsByRefLike)
            {
                var span = il.DeclareLocal(returned);
                il.Emit(OpCodes.Stloc, span);
                il.Emit(OpCodes.Ldloca, span);
                il.Emit(OpCodes.Call, returned.GetMethod("ToArray", Type.EmptyTypes)!);
            }
            else if (returned.IsValueType) il.Emit(OpCodes.Box, returned);
        }
        for (int i = 0; i < parameters.Length; i++)
        {
            if (places[i] is not { } place) continue;
            il.Emit(OpCodes.Ldarg_1);
            il.Emit(OpCodes.Ldc_I4, i);
            il.Emit(OpCodes.Ldloc, place);
            if (place.LocalType.IsValueType) il.Emit(OpCodes.Box, place.LocalType);
            il.Emit(OpCodes.Stelem_Ref);
        }
        il.Emit(OpCodes.Ret);
        return call.CreateDelegate<Func<object?, object?[], object?>>()(self, given);
    }
}

/// <summary>What the members are given: the same for the same member and round, whichever library answers.</summary>
internal sealed unsafe class Samples(string name, int round)
{
    private const string Words = "Abcd";
    internal const string Shader = "uniform float amount; uniform float4 tint; uniform shader below; half4 main(float2 at) { return mix(below.eval(at), half4(tint), amount); }";
    private readonly Random _random = new(Hash(name) + round);
    // What a sample draws into or reads from stays as long as the program: an object of SkiaSharp does not keep it.
    private static readonly List<object> s_kept = [];
    internal static readonly Dictionary<object, SKBitmap> Under = new(ReferenceEqualityComparer.Instance);
    private static readonly string s_font = Path.Combine(AppContext.BaseDirectory, "sample.ttf"), s_file = Path.Combine(AppContext.BaseDirectory, "sample.png");
    private static readonly byte[] s_picture = File.ReadAllBytes(s_file);

    private static int Hash(string text)
    {
        uint hash = 2166136261;
        foreach (char letter in text) hash = (hash ^ letter) * 16777619;
        return (int)(hash >> 4);
    }

    private static T Keep<T>(T value) where T : class
    {
        s_kept.Add(value);
        return value;
    }

    internal static SKBitmap Bitmap(int width = 16, int height = 16)
    {
        var bitmap = Keep(new SKBitmap(new SKImageInfo(width, height, SKColorType.Rgba8888, SKAlphaType.Premul)));
        for (int y = 0; y < height; y++)
            for (int x = 0; x < width; x++)
                bitmap.SetPixel(x, y, new SKColor((byte)(x * 16), (byte)(y * 16), (byte)(x < 8 ? 40 : 200), (byte)(y < 12 ? 255 : 255 - x * 8)));
        return bitmap;
    }

    internal object? Of(ParameterInfo parameter, MethodBase member)
    {
        var type = parameter.ParameterType.IsByRef ? parameter.ParameterType.GetElementType()! : parameter.ParameterType;
        string word = parameter.Name ?? "";
        if (type.IsByRefLike) type = type.GetGenericArguments()[0].MakeArrayType();
        if (type == typeof(SKTextEncoding) && !member.GetParameters().Any(other => other.ParameterType == typeof(string))) return SKTextEncoding.Utf8;
        if (type == typeof(IntPtr)) return Address(word);
        if (type == typeof(string)) return Text(word, member);
        if (type == typeof(int)) return Number(word);
        if (type == typeof(float)) return Real(word);
        if (type == typeof(double)) return (double)Real(word);
        if (type.IsArray) return List(type.GetElementType()!, word, member);
        return Of(type);
    }

    private object Address(string word)
    {
        if (word.Contains("context", StringComparison.OrdinalIgnoreCase)) return IntPtr.Zero;
        if (word.Contains("length", StringComparison.OrdinalIgnoreCase) || word.Contains("size", StringComparison.OrdinalIgnoreCase)) return (IntPtr)16;
        byte[] of = word.Contains("text", StringComparison.OrdinalIgnoreCase) ? Encoding.UTF8.GetBytes(Words) : word.Contains("data", StringComparison.OrdinalIgnoreCase) ? s_picture : new byte[65536];
        var memory = (byte*)System.Runtime.InteropServices.NativeMemory.AllocZeroed(65536);
        of.CopyTo(new Span<byte>(memory, 65536));
        return (IntPtr)memory;
    }

    private string Text(string word, MethodBase member) => word.ToLowerInvariant() switch
    {
        "filename" or "path" when member.DeclaringType != typeof(SKPath) => member.DeclaringType == typeof(SKTypeface) || member.DeclaringType == typeof(SKFontManager) ? s_font : s_file,
        "svgpath" or "svg" or "pathdata" => "M2 3 L20 4 Q30 10 20 24 C16 28 8 28 4 20 Z",
        "sksl" or "src" or "source" => Shader,
        "hexstring" or "hex" => round == 0 ? "#80FF8020" : "F82",
        "familyname" or "family" => "Inter",
        "name" => "amount",
        "mimetype" => "image/png",
        _ => Words,
    };

    private int Number(string word) => word.ToLowerInvariant() switch
    {
        "width" or "height" or "w" or "h" => 16,
        "rowbytes" => 64,
        "length" or "bytelength" or "textlength" => 4,
        "size" or "buffersize" => 16,
        "quality" => 80,
        "index" or "glyph" or "frame" or "frameindex" or "startindex" or "start" => round,
        "count" or "octaves" or "numoctaves" => 2,
        _ => 1 + _random.Next(4),
    };

    private float Real(string word)
    {
        string low = word.ToLowerInvariant();
        if (low.Contains("angle") || low.Contains("degrees") || low.Contains("rotate") || low.Contains("sweep")) return 30 + 45 * round;
        if (low.Contains("radians")) return 0.5f + round;
        if (low.Contains("scale")) return 1.25f + round * 0.5f;
        if (low.Contains("sigma") || low.Contains("blur")) return 1.5f + round;
        if (low.Contains("weight") || low is "t" or "k1" or "k2" or "k3" or "k4" or "amount" or "alpha" or "opacity" or "phase") return 0.25f + 0.5f * round;
        if (low.Contains("size")) return 14 + 4 * round;
        if (low.Contains("frequency")) return 0.05f + 0.05f * round;
        if (low is "persp0" or "persp1" or "skewx" or "skewy" or "sx" or "sy" or "kx" or "ky") return 0.25f * (round + 1);
        return 1 + _random.Next(24) + 0.5f * round;
    }

    private Array List(Type element, string word, MethodBase member)
    {
        string low = word.ToLowerInvariant();
        if (element == typeof(byte))
        {
            if (low.StartsWith("table")) return Enumerable.Range(0, 256).Select(at => (byte)(255 - at)).ToArray();
            if (low.Contains("text") || low is "str" or "utf8text") return Encoding.UTF8.GetBytes(Words);
            return low.Contains("pixels") ? new byte[1024] : s_picture;
        }
        if (element == typeof(char)) return Words.ToCharArray();
        if (element == typeof(float))
        {
            if (low.Contains("matrix")) return low.Contains("44") || member.DeclaringType == typeof(SKMatrix44) ? Enumerable.Range(0, 16).Select(at => at % 5 == 0 ? 1.5f : at / 32f).ToArray()
                : Enumerable.Range(0, 20).Select(at => at % 6 == 0 ? 0.75f : at % 5 == 4 ? 0.05f : 0.1f).ToArray();
            if (low.Contains("values") && member.DeclaringType == typeof(SKMatrix)) return new float[] { 1.5f, 0.25f, 3, 0.125f, 2, 5, 0, 0, 1 };
            if (low.Contains("pos")) return new[] { 0f, 0.25f, 0.75f, 1 };
            return new[] { 4f, 2, 6, 3 };
        }
        if (element == typeof(ushort)) return new ushort[] { 0, 1, 2, 3 };
        if (element == typeof(int)) return low is "xdivs" or "ydivs" ? new[] { 4, 12 } : new[] { 65, 66, 67, 68 };
        if (element == typeof(string)) return new[] { "en", "de" };
        if (element == typeof(SKPoint)) return new SKPoint[] { new(4, 4), new(24, 6 + round), new(26, 24), new(6, 22) };
        if (element == typeof(SKColor)) return new SKColor[] { new(255, 32, 16), new(16, 224, 64, 200), new(32, 64, 255), new(255, 255, 0, 128) };
        if (element == typeof(SKColorF)) return new SKColorF[] { new(1, 0.1f, 0.1f), new(0.1f, 0.9f, 0.2f, 0.8f), new(0.1f, 0.2f, 1), new(1, 1, 0, 0.5f) };
        if (element == typeof(SKRotationScaleMatrix)) return Enumerable.Range(0, 4).Select(at => SKRotationScaleMatrix.CreateDegrees(1, at * 10, at * 8, 16, 0, 0)).ToArray();
        var list = Array.CreateInstance(element, 4);
        for (int i = 0; i < 4; i++) list.SetValue(Of(element), i);
        return list;
    }

    internal object? Of(Type type)
    {
        if (Nullable.GetUnderlyingType(type) is { } inside) return round == 0 ? Of(inside) : null;
        if (type.IsEnum)
        {
            var values = Enum.GetValues(type).Cast<object>().Where(value => value.ToString() is not ("Unknown" or "Invalid")).ToArray();
            return values[_random.Next(values.Length)];
        }
        if (type == typeof(bool)) return (_random.Next(2) + round) % 2 == 0;
        if (type.IsPrimitive) return type == typeof(float) ? Real("") : type == typeof(IntPtr) ? Address("") : type == typeof(UIntPtr) ? (UIntPtr)4 : type == typeof(char) ? 'A' : Convert.ChangeType(1 + _random.Next(100), type);
        if (type == typeof(string)) return Words;
        if (type == typeof(object) || typeof(Delegate).IsAssignableFrom(type)) return null;
        if (Known(type) is { } known) return known;
        if (type.IsValueType || type.IsAbstract || type.IsInterface || type.IsArray) return type.IsValueType ? Filled(type) : null;
        // An object without a sample is made with its shortest constructor.
        var made = type.GetConstructors().Where(constructor => constructor.GetParameters().All(parameter => parameter.ParameterType != type)).OrderBy(constructor => constructor.GetParameters().Length).FirstOrDefault();
        return made is null ? null : Call.Of(made, null, made.GetParameters().Select(parameter => Of(parameter, made)).ToArray());
    }

    /// <summary>A structure whose writable properties and fields have samples.</summary>
    private object Filled(Type type)
    {
        object value = Activator.CreateInstance(type)!;
        foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.Instance).Where(field => field.FieldType.IsPrimitive || field.FieldType.IsEnum)) field.SetValue(value, Of(field.FieldType));
        foreach (var property in type.GetProperties(BindingFlags.Public | BindingFlags.Instance).Where(property => property.CanWrite && property.GetIndexParameters().Length == 0 && (property.PropertyType.IsPrimitive || property.PropertyType.IsEnum)))
            property.SetValue(value, Of(property.PropertyType));
        return value;
    }

    internal static SKPath Path_(int round)
    {
        var path = new SKPath();
        path.MoveTo(4, 6);
        path.LineTo(24, 4 + round);
        path.QuadTo(30, 14, 22, 24);
        path.ConicTo(14, 30, 8, 22, 0.7f);
        path.CubicTo(6, 18, 2, 12, 4, 6);
        path.Close();
        path.AddCircle(20, 20, 6);
        return path;
    }

    private SKFont Font() => new(SKTypeface.FromFile(s_font), 16 + round * 2);

    private object? Known(Type type) => type.Name switch
    {
        nameof(SKPoint) => new SKPoint(2 + _random.Next(20), 3 + _random.Next(20)),
        nameof(SKPointI) => new SKPointI(2 + _random.Next(20), 3 + _random.Next(20)),
        nameof(SKPoint3) => new SKPoint3(2 + _random.Next(20), 3 + _random.Next(20), 8),
        nameof(SKSize) => new SKSize(6 + _random.Next(12), 5 + _random.Next(12)),
        nameof(SKSizeI) => new SKSizeI(6 + _random.Next(12), 5 + _random.Next(12)),
        nameof(SKRect) => SKRect.Create(1 + _random.Next(8), 1 + _random.Next(8), 10.5f + _random.Next(10), 8.5f + _random.Next(10)),
        nameof(SKRectI) => SKRectI.Create(1 + _random.Next(4), 1 + _random.Next(4), 8 + _random.Next(4), 7 + _random.Next(4)),
        nameof(SKColor) => new SKColor((byte)(40 + _random.Next(200)), (byte)(40 + _random.Next(200)), (byte)_random.Next(256), (byte)(255 - round * 100)),
        nameof(SKColorF) => new SKColorF(0.75f, 0.25f, 0.5f, 1 - round * 0.4f),
        nameof(SKPMColor) => (SKPMColor)new SKColor(200, 100, 50, (byte)(255 - round * 100)),
        nameof(SKMatrix) => new SKMatrix(1.25f, 0.25f * round, 3, 0.125f, 0.75f, 2, 0, 0, 1),
        nameof(SKMatrix44) => new SKMatrix44(1.25f, 0, 0.5f, 0, 0.25f, 1.5f, 0, 0, 0, 0, 1, 0, 3, 4, 5, 1),
        nameof(SKRotationScaleMatrix) => SKRotationScaleMatrix.CreateDegrees(1.5f, 20, 4, 6, 1, 2),
        nameof(SKImageInfo) => new SKImageInfo(16, 16, SKColorType.Rgba8888, SKAlphaType.Premul),
        nameof(SKSamplingOptions) => round == 0 ? new SKSamplingOptions(SKFilterMode.Linear, SKMipmapMode.None) : new SKSamplingOptions(SKCubicResampler.Mitchell),
        nameof(SKCubicResampler) => SKCubicResampler.CatmullRom,
        nameof(SKLattice) => new SKLattice { XDivs = [4, 12], YDivs = [4, 12] },
        nameof(SKColorSpaceXyz) => SKColorSpaceXyz.DisplayP3,
        nameof(SKColorSpaceTransferFn) => SKColorSpaceTransferFn.Srgb,
        nameof(SKColorSpacePrimaries) => new SKColorSpacePrimaries(0.64f, 0.33f, 0.3f, 0.6f, 0.15f, 0.06f, 0.3127f, 0.329f),
        nameof(SKHighContrastConfig) => new SKHighContrastConfig(round == 0, SKHighContrastConfigInvertStyle.InvertLightness, 0.2f),
        nameof(SKCodecOptions) => SKCodecOptions.Default,
        nameof(SKPngEncoderOptions) => SKPngEncoderOptions.Default,
        nameof(SKJpegEncoderOptions) => SKJpegEncoderOptions.Default,
        nameof(SKWebpEncoderOptions) => SKWebpEncoderOptions.Default,
        nameof(SKDocumentPdfMetadata) => SKDocumentPdfMetadata.Default,
        nameof(DateTime) => new DateTime(2020, 1, 2, 3, 4, 5, DateTimeKind.Utc),
        nameof(SKPaint) => new SKPaint { Color = new SKColor(200, 60, 30, (byte)(255 - round * 64)), IsAntialias = round == 0, StrokeWidth = 2, Style = round == 0 ? SKPaintStyle.Fill : SKPaintStyle.Stroke },
        nameof(SKFont) => Font(),
        nameof(SKTypeface) => SKTypeface.FromFile(s_font),
        nameof(SKFontStyle) => new SKFontStyle(SKFontStyleWeight.SemiBold, SKFontStyleWidth.Normal, SKFontStyleSlant.Italic),
        nameof(SKFontManager) => SKFontManager.Default,
        nameof(SKPath) => Path_(round),
        nameof(SKPathMeasure) => new SKPathMeasure(Path_(round), false, 1),
        nameof(SKRegion) => Region(),
        nameof(SKRoundRect) => new SKRoundRect(new SKRect(3, 4, 27, 25), 5, 4 + round),
        nameof(SKBitmap) => Bitmap(),
        nameof(SKPixmap) => Bitmap().PeekPixels(),
        nameof(SKImage) => SKImage.FromBitmap(Bitmap()),
        nameof(SKCanvas) => Canvas(bitmap => new SKCanvas(bitmap)),
        nameof(SKSurface) => Surface(),
        nameof(SKPicture) => Picture_(),
        nameof(SKPictureRecorder) => new SKPictureRecorder(),
        nameof(SKData) => SKData.CreateCopy(s_picture),
        nameof(SKStream) or nameof(SKStreamAsset) or nameof(SKStreamMemory) or nameof(SKMemoryStream) or nameof(SKStreamRewindable) or nameof(SKStreamSeekable) => new SKMemoryStream(s_picture),
        nameof(SKFileStream) => new SKFileStream(s_file),
        nameof(SKWStream) or nameof(SKDynamicMemoryWStream) => new SKDynamicMemoryWStream(),
        nameof(Stream) or nameof(MemoryStream) => new MemoryStream((byte[])s_picture.Clone()),
        nameof(SKCodec) => SKCodec.Create(SKData.CreateCopy(s_picture)),
        nameof(SKColorSpace) => round == 0 ? SKColorSpace.CreateSrgb() : SKColorSpace.CreateRgb(SKColorSpaceTransferFn.Srgb, SKColorSpaceXyz.DisplayP3),
        nameof(SKColorSpaceIccProfile) => SKColorSpace.CreateRgb(SKColorSpaceTransferFn.Srgb, SKColorSpaceXyz.DisplayP3).ToProfile(),
        nameof(SKShader) => SKShader.CreateLinearGradient(new SKPoint(0, 0), new SKPoint(24, 24), (SKColor[])List(typeof(SKColor), "colors", MethodBase.GetCurrentMethod()!), null, SKShaderTileMode.Mirror),
        nameof(SKColorFilter) => SKColorFilter.CreateLighting(new SKColor(200, 100, 255), new SKColor(10, 40, 0)),
        nameof(SKImageFilter) => SKImageFilter.CreateOffset(3, 2),
        nameof(SKMaskFilter) => SKMaskFilter.CreateBlur(SKBlurStyle.Normal, 2),
        nameof(SKPathEffect) => SKPathEffect.CreateDash([6, 3], round),
        nameof(SKBlender) => SKBlender.CreateBlendMode(SKBlendMode.Multiply),
        nameof(SKTextBlob) => SKTextBlob.Create(Words, Font()),
        nameof(SKVertices) => SKVertices.CreateCopy(SKVertexMode.TriangleFan, (SKPoint[])List(typeof(SKPoint), "", MethodBase.GetCurrentMethod()!), (SKColor[])List(typeof(SKColor), "", MethodBase.GetCurrentMethod()!)),
        nameof(SKRuntimeEffect) => SKRuntimeEffect.CreateShader(Shader, out _),
        nameof(SKRuntimeEffectUniforms) => new SKRuntimeEffectUniforms(SKRuntimeEffect.CreateShader(Shader, out _)),
        nameof(SKRuntimeEffectChildren) => new SKRuntimeEffectChildren(SKRuntimeEffect.CreateShader(Shader, out _)),
        nameof(SKDocument) => SKDocument.CreatePdf(Keep(new SKDynamicMemoryWStream())),
        nameof(SKNWayCanvas) => new SKNWayCanvas(32, 32),
        nameof(SKNoDrawCanvas) => new SKNoDrawCanvas(32, 32),
        nameof(SKOverdrawCanvas) => new SKOverdrawCanvas(Canvas(bitmap => new SKCanvas(bitmap))),
        nameof(SKSurfaceProperties) => new SKSurfaceProperties(SKPixelGeometry.RgbHorizontal),
        _ when type == typeof(SKPath.Iterator) => Keep(Path_(round)).CreateIterator(round == 0),
        _ when type == typeof(SKPath.RawIterator) => Keep(Path_(round)).CreateRawIterator(),
        _ when type == typeof(SKRegion.RectIterator) => Keep(Region()).CreateRectIterator(),
        _ when type == typeof(SKRegion.ClipIterator) => Keep(Region()).CreateClipIterator(new SKRectI(4, 4, 20, 20)),
        _ when type == typeof(SKRegion.SpanIterator) => Keep(Region()).CreateSpanIterator(8, 0, 32),
        _ => null,
    };

    private static SKRegion Region()
    {
        var region = new SKRegion(new SKRectI(2, 3, 14, 12));
        region.Op(new SKRectI(8, 8, 26, 24), SKRegionOperation.Union);
        return region;
    }

    private static SKCanvas Canvas(Func<SKBitmap, SKCanvas> make)
    {
        var bitmap = Bitmap(32, 32);
        var canvas = make(bitmap);
        Under[canvas] = bitmap;
        return canvas;
    }

    private static SKSurface Surface()
    {
        var surface = SKSurface.Create(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul));
        surface.Canvas.Clear(SKColors.White);
        surface.Canvas.DrawRect(4, 6, 12, 14, new SKPaint { Color = SKColors.Teal });
        return surface;
    }

    private static SKPicture Picture_()
    {
        using var recorder = new SKPictureRecorder();
        recorder.BeginRecording(new SKRect(0, 0, 32, 32)).DrawPath(Path_(0), new SKPaint { Color = SKColors.Purple, IsAntialias = true });
        return recorder.EndRecording();
    }
}

/// <summary>One line about an object: the numbers of a value, what a path, a picture or a filter draws, the properties of the rest.</summary>
internal static unsafe class Describe
{
    internal static string Of(object? value, int depth = 0)
    {
        try
        {
            return value switch
            {
                null => "null",
                bool answer => answer ? "true" : "false",
                float number => Number(number),
                double number => Number(number),
                string text => "\"" + (text.Length > 300 ? text[..300] : text).Replace("\n", "\\n") + "\"",
                char letter => ((int)letter).ToString(),
                IntPtr address => address == IntPtr.Zero ? "no address" : "an address",
                UIntPtr number => number.ToString(),
                Enum name => name.ToString(),
                DateTime time => time.ToString("O"),
                IConvertible number => number.ToString(CultureInfo.InvariantCulture),
                SKPath path => $"path {path.FillType} {Of(path.Bounds)} {Numbers(path.ToSvgPathData())}",
                SKData data => Data(data),
                SKBitmap bitmap => $"bitmap {Info(bitmap.Info)} {Pixels(bitmap.PeekPixels())}",
                SKPixmap pixmap => $"pixmap {Info(pixmap.Info)} {Pixels(pixmap)}",
                SKImage image => $"image {Info(image.Info)} {Drawn(canvas => canvas.DrawImage(image, 0, 0))}",
                SKSurface surface => $"surface {Of(surface.Snapshot())}",
                SKPicture picture => $"picture {Of(picture.CullRect)} {Drawn(canvas => canvas.DrawPicture(picture))}",
                SKTextBlob blob => $"text {Of(blob.Bounds)} {Drawn(canvas => canvas.DrawText(blob, 2, 20, new SKPaint { IsAntialias = true }))}",
                SKShader shader => $"shader {Drawn(canvas => canvas.DrawPaint(new SKPaint { Shader = shader }))}",
                SKColorFilter filter => $"color filter {Drawn(canvas => canvas.DrawBitmap(Samples.Bitmap(), 0, 0, new SKPaint { ColorFilter = filter }))}",
                SKImageFilter filter => $"image filter {Drawn(canvas => canvas.DrawBitmap(Samples.Bitmap(), 4, 4, new SKPaint { ImageFilter = filter }))}",
                SKMaskFilter filter => $"mask filter {Drawn(canvas => canvas.DrawRect(6, 6, 18, 18, new SKPaint { MaskFilter = filter }))}",
                SKPathEffect effect => $"path effect {Drawn(canvas => canvas.DrawPath(Samples.Path_(0), new SKPaint { PathEffect = effect, Style = SKPaintStyle.Stroke, StrokeWidth = 2 }))}",
                SKBlender blender => $"blender {Drawn(canvas => canvas.DrawRect(4, 4, 20, 20, new SKPaint { Blender = blender, Color = SKColors.Orange }))}",
                SKVertices vertices => $"vertices {Drawn(canvas => canvas.DrawVertices(vertices, SKBlendMode.Dst, new SKPaint { Color = SKColors.Red }))}",
                SKRegion region => $"region {Of(region.Bounds)} {region.IsRect} {Of(region.GetBoundaryPath())}",
                SKCanvas canvas => $"canvas {Of(canvas.TotalMatrix)} {canvas.SaveCount} {Of(canvas.DeviceClipBounds)}{(Samples.Under.TryGetValue(canvas, out var under) ? " " + Pixels(under.PeekPixels()) : "")}",
                SKStream stream => $"stream {stream.HasLength} {(stream.HasLength ? stream.Length : 0)} {(stream.HasPosition ? stream.Position : 0)} {stream.IsAtEnd}",
                SKDocument or SKWStream or SKPictureRecorder or SKFontManager => "",
                IEnumerable list => List(list, depth),
                _ => Properties(value, depth),
            };
        }
        catch (Exception fault)
        {
            return Program.Fault(fault);
        }
    }

    private static string Number(double number) => double.IsNaN(number) ? "NaN" : Math.Abs(number) is > 1e9 or (> 0 and < 1e-4) ? number.ToString("0.####e0", CultureInfo.InvariantCulture) : number.ToString("0.####", CultureInfo.InvariantCulture);
    private static string Numbers(string svg) => svg.Length > 1200 ? svg[..1200] : svg;
    private static string Info(SKImageInfo info) => $"{info.Width}x{info.Height} {info.ColorType} {info.AlphaType}{(info.ColorSpace is null ? "" : info.ColorSpace.IsSrgb ? " srgb" : " color space")}";

    private static string List(IEnumerable list, int depth)
    {
        var parts = new List<string>();
        int count = 0;
        foreach (object? one in list)
            if (count++ < 24) parts.Add(Of(one, depth + 1));
        return $"{count} [{string.Join(", ", parts)}]";
    }

    private static string Data(SKData data)
    {
        using var image = data.Size > 8 ? SKImage.FromEncodedData(data) : null;
        // Another version of an encoder writes other bytes: what they say is compared where they are a picture.
        return image is not null ? $"data of {Of(image)}" : $"data {data.Size} {string.Join(' ', data.ToArray().Take(16))}";
    }

    private static string Drawn(Action<SKCanvas> draw)
    {
        using var bitmap = new SKBitmap(new SKImageInfo(32, 32, SKColorType.Rgba8888, SKAlphaType.Premul));
        using (var canvas = new SKCanvas(bitmap))
        {
            canvas.Clear(SKColors.White);
            draw(canvas);
        }
        using var pixels = bitmap.PeekPixels();
        return Pixels(pixels);
    }

    /// <summary>The mean color of each of the 8 by 8 parts of a picture, in letters of 16 steps each: `px:` and 8 digits for red, green, blue and alpha.</summary>
    private static string Pixels(SKPixmap? pixmap)
    {
        if (pixmap is null) return "no pixels";
        var info = new SKImageInfo(pixmap.Width, pixmap.Height, SKColorType.Rgba8888, SKAlphaType.Premul);
        if (info.IsEmpty) return "empty";
        var bytes = new byte[info.BytesSize];
        fixed (byte* place = bytes)
            if (!pixmap.ReadPixels(info, (IntPtr)place, info.RowBytes, 0, 0)) return "unreadable pixels";
        var says = new StringBuilder("px:");
        int across = Math.Min(8, info.Width), down = Math.Min(8, info.Height);
        Span<long> sums = stackalloc long[4];
        for (int row = 0; row < down; row++)
            for (int column = 0; column < across; column++)
            {
                sums.Clear();
                int left = column * info.Width / across, right = (column + 1) * info.Width / across, top = row * info.Height / down, bottom = (row + 1) * info.Height / down;
                for (int y = top; y < bottom; y++)
                    for (int x = left; x < right; x++)
                        for (int part = 0; part < 4; part++) sums[part] += bytes[y * info.RowBytes + x * 4 + part];
                for (int part = 0; part < 4; part++) says.Append((sums[part] / ((right - left) * (bottom - top))).ToString("x2"));
            }
        return says.ToString();
    }

    private static string Properties(object value, int depth)
    {
        var type = value.GetType();
        if (depth > 2) return type.Name;
        var parts = new List<string>();
        foreach (var field in type.GetFields(BindingFlags.Public | BindingFlags.Instance).OrderBy(field => field.Name, StringComparer.Ordinal)) parts.Add($"{field.Name}={Of(field.GetValue(value), depth + 1)}");
        foreach (var property in type.GetProperties(BindingFlags.Public | BindingFlags.Instance).OrderBy(property => property.Name, StringComparer.Ordinal))
        {
            if (!property.CanRead || property.GetMethod is not { IsPublic: true } get || get.GetParameters().Length != 0 || property.PropertyType == type || property.PropertyType.IsPointer || property.Name is "Handle") continue;
            string says;
            try { says = Of(Call.Of(get, value, []), depth + 1); }
            catch (Exception fault) { says = Program.Fault(fault); }
            parts.Add($"{property.Name}={says}");
        }
        return $"{type.Name} {{{string.Join(", ", parts)}}}";
    }
}
