using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using Avalonia;
using Avalonia.Controls;
using Avalonia.OpenGL;
using Avalonia.OpenGL.Controls;
using Avalonia.OpenGL.Egl;
using Avalonia.Platform;
using Avalonia.Rendering.Composition;
using Avalonia.Skia;
using FerroUI.Avalonia.Interop;

namespace FerroUI.Avalonia.Tests;

/// <summary>The functions of OpenGL and EGL, which .NET calls at their addresses, and the control FerroUI calls to draw with them.</summary>
internal static unsafe partial class Program
{
    private static readonly List<string> s_gl = [];
    private static nint s_extensions;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint GetString(int name) => name == 0x1F03 ? s_extensions : 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void GenTextures(int count, int* names) { s_gl.Add($"gen {count}"); *names = 7; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void DeleteTextures(int count, int* names) => s_gl.Add($"delete {count}: {*names}");

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int UniformLocation(int program, nint name) { s_gl.Add($"uniform {Marshal.PtrToStringUTF8(name)}"); return 3; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void GetIntegerv(int name, int* value) => *value = name + 1;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int MakeCurrent(nint display, nint draw, nint read, nint context) => draw == read ? 1 : 0;

    /// <summary>The source a shader was given, what a shader or a program says when it is not made, null for one that is, and the room there was for that.</summary>
    private static string? s_source, s_log;
    private static int s_room;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void ShaderSource(int shader, int count, nint* texts, int* lengths) => s_source = $"{shader}, {count}: {Marshal.PtrToStringUTF8(*texts, *lengths)}";

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void GetMadeValue(int made, int name, int* value) => *value = name == 0x8B84 ? System.Text.Encoding.UTF8.GetByteCount(s_log!) : s_log is null ? 1 : 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void GetMadeLog(int made, int room, int* length, byte* log) { s_room = room; *length = System.Text.Encoding.UTF8.GetBytes(s_log, new Span<byte>(log, room)); }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void Unused() { }

    private static nint GlFunction(string name) => name switch
    {
        "glGetString" => (nint)(delegate* unmanaged[Stdcall]<int, nint>)&GetString,
        "glGenTextures" => (nint)(delegate* unmanaged[Stdcall]<int, int*, void>)&GenTextures,
        "glDeleteTextures" => (nint)(delegate* unmanaged[Stdcall]<int, int*, void>)&DeleteTextures,
        "glGetUniformLocation" => (nint)(delegate* unmanaged[Stdcall]<int, nint, int>)&UniformLocation,
        "glGetIntegerv" => (nint)(delegate* unmanaged[Stdcall]<int, int*, void>)&GetIntegerv,
        "glShaderSource" => (nint)(delegate* unmanaged[Stdcall]<int, int, nint*, int*, void>)&ShaderSource,
        "glGetShaderiv" or "glGetProgramiv" => (nint)(delegate* unmanaged[Stdcall]<int, int, int*, void>)&GetMadeValue,
        "glGetShaderInfoLog" or "glGetProgramInfoLog" => (nint)(delegate* unmanaged[Stdcall]<int, int, int*, byte*, void>)&GetMadeLog,
        "eglMakeCurrent" => (nint)(delegate* unmanaged[Stdcall]<nint, nint, nint, nint, int>)&MakeCurrent,
        "glClearDepth" or "eglSetDamageRegionKHR" => 0,
        _ => (nint)(delegate* unmanaged[Stdcall]<void>)&Unused,
    };

    private static nint s_current;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int Zero() => 0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void One(int count, uint* names) => *names = 31;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int EglError() => 0x3009;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint EglGetDisplay(nint display) => 9;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int EglInitialize(nint display, int* major, int* minor) { *major = 1; return 1; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int EglApi() => 0x30A0;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int EglChooseConfig(nint display, int* attributes, nint* configs, int size, int* count)
    {
        *count = 2;
        for (int i = 0; configs != null && i < Math.Min(size, 2); i++) configs[i] = 10 + i;
        return 1;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int EglConfigAttribute(nint display, nint config, int name, int* value) { *value = name == 0x3026 ? 8 : 4; return 1; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint EglCreateContext(nint display, nint config, nint share, int* attributes)
    {
        s_gl.Add($"context {config}: {attributes[1]}.{attributes[3]}");
        return share == 0 ? 30 : 0;
    }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint EglBuffer(nint display, nint config, int* attributes) => 20;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static int EglMakeCurrent(nint display, nint draw, nint read, nint context) { s_current = context; return 1; }

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint EglCurrentContext() => s_current;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint EglCurrentDisplay() => s_current == 0 ? 0 : 9;

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static nint EglAddress(nint name) => EglFunction(Marshal.PtrToStringUTF8(name)!);

    private static nint EglFunction(string name) => name switch
    {
        "glGetError" => (nint)(delegate* unmanaged[Stdcall]<int>)&Zero,
        "glCreateMemoryObjectsEXT" or "glGenSemaphoresEXT" => (nint)(delegate* unmanaged[Stdcall]<int, uint*, void>)&One,
        "glGetUnsignedBytei_vEXT" or "glGetUnsignedBytevEXT" or "glMemoryObjectParameterivEXT" => 0,
        "eglGetError" => (nint)(delegate* unmanaged[Stdcall]<int>)&EglError,
        "eglGetDisplay" => (nint)(delegate* unmanaged[Stdcall]<nint, nint>)&EglGetDisplay,
        "eglInitialize" => (nint)(delegate* unmanaged[Stdcall]<nint, int*, int*, int>)&EglInitialize,
        "eglQueryAPI" or "eglBindAPI" => (nint)(delegate* unmanaged[Stdcall]<int>)&EglApi,
        "eglChooseConfig" => (nint)(delegate* unmanaged[Stdcall]<nint, int*, nint*, int, int*, int>)&EglChooseConfig,
        "eglGetConfigAttrib" => (nint)(delegate* unmanaged[Stdcall]<nint, nint, int, int*, int>)&EglConfigAttribute,
        "eglQueryString" => (nint)(delegate* unmanaged[Stdcall]<int>)&Zero,
        "eglCreateContext" => (nint)(delegate* unmanaged[Stdcall]<nint, nint, nint, int*, nint>)&EglCreateContext,
        "eglCreatePbufferSurface" => (nint)(delegate* unmanaged[Stdcall]<nint, nint, int*, nint>)&EglBuffer,
        "eglMakeCurrent" => (nint)(delegate* unmanaged[Stdcall]<nint, nint, nint, nint, int>)&EglMakeCurrent,
        "eglGetCurrentContext" or "eglGetCurrentSurface" => (nint)(delegate* unmanaged[Stdcall]<nint>)&EglCurrentContext,
        "eglGetCurrentDisplay" => (nint)(delegate* unmanaged[Stdcall]<nint>)&EglCurrentDisplay,
        "eglGetProcAddress" => (nint)(delegate* unmanaged[Stdcall]<nint, nint>)&EglAddress,
        "eglQueryDmaBufFormatsEXT" or "eglQueryDmaBufModifiersEXT" => 0,
        _ => GlFunction(name),
    };

    /// <summary>The display and the contexts an application makes with EGL, and what a context imports.</summary>
    private static void TestEgl()
    {
        s_gl.Clear();
        s_extensions = Marshal.StringToCoTaskMemUTF8("GL_EXT_memory_object GL_EXT_semaphore GL_EXT_memory_object_fd GL_EXT_semaphore_fd");
        var egl = new EglInterface(EglFunction);
        nint[]? offered = null;
        EglDisplayCreationOptions Options(EglConfigProbeCallback choose) => new()
        {
            Egl = egl, SupportsMultipleContexts = true, SupportsContextSharing = true, ProbeConfig = choose, GlVersions = [new GlVersion(GlProfileType.OpenGLES, 2, 0)],
        };
        var display = new EglDisplay(Options((of, handle, configs) => { offered = of == egl && handle == 9 ? configs : null; return configs[1]; }));
        Assert(display.Handle == 9 && display.Config == 11 && offered is [10, 11], $"The application chooses among the configurations: {display.Config} of {string.Join(", ", offered ?? [])}");
        var refusal = new InvalidOperationException("none of them");
        Assert(Caught<InvalidOperationException>(() => _ = new EglDisplay(Options((_, _, _) => throw refusal))) == refusal, "What it throws there comes to who makes the display");

        var context = display.CreateContext(null);
        Assert(context.Version == new GlVersion(GlProfileType.OpenGLES, 2, 0) && (context.SampleCount, context.StencilSize) == (4, 8) && context.OffscreenSurface?.DangerousGetHandle() == 20 && s_gl.Contains("context 11: 2.0"), $"A context is of the configuration: {string.Join("; ", s_gl)}");
        using (context.MakeCurrent()) Assert(s_current == 30 && context.IsCurrent, "A context is current for as long as it is wanted");
        Assert(s_current == 0 && !context.IsCurrent, "None is before and after that");
        var failure = Caught<OpenGlException>(() => display.CreateContext(new EglContextOptions { ShareWith = context }));
        Assert(failure?.ErrorCode == 0x3009 && failure.Message.StartsWith("eglCreateContext failed with error EGL_BAD_MATCH", StringComparison.Ordinal), $"What EGL refuses is said with its error: {failure}");
        Assert(OpenGlException.GetFormattedException("glBindTexture", 0x500) is { ErrorCode: 0x500, Message: "glBindTexture failed with error GL_INVALID_ENUM (0x00000500)" }, "An error of OpenGL has its name and its number");
        Assert(context.GlInterface.ContextInfo.Extensions is { Count: 4 } known && known.Contains("GL_EXT_semaphore_fd"), "The extensions of a context are those its functions name");

        const string Descriptor = KnownPlatformGraphicsExternalImageHandleTypes.VulkanOpaquePosixFileDescriptor;
        var imports = (IGlContextExternalObjectsFeature)context.TryGetFeature(typeof(IGlContextExternalObjectsFeature))!;
        Assert(imports.SupportedImportableExternalImageTypes is [Descriptor] && imports.SupportedImportableExternalSemaphoreTypes.Count == 1 && imports.SupportedExportableExternalImageTypes.Count == 0 && imports.SupportedDmaBufFormats is null && imports.DeviceUuid is null, "A context says what it imports");
        Assert(imports.GetSynchronizationCapabilities(Descriptor) == CompositionGpuImportedImageSynchronizationCapabilities.Semaphores && imports.GetSupportedFormatsForExternalMemoryType(Descriptor) is [PlatformGraphicsExternalImageFormat.R8G8B8A8UNorm], "And how its images are used");
        var properties = new PlatformGraphicsExternalImageProperties { Width = 2, Height = 3, MemorySize = 24 };
        s_gl.Clear();
        using (context.MakeCurrent())
        {
            Assert(Caught<ArgumentException>(() => imports.ImportImage(new PlatformHandle(5, "another"), properties)) is not null, "A handle of another type is refused");
            var dedicated = properties with { VulkanProperties = new PlatformGraphicsExternalImageVulkanProperties { IsDedicatedAllocation = true } };
            Assert(Caught<NotSupportedException>(() => imports.ImportImage(new PlatformHandle(5, Descriptor), dedicated)) is not null, "Memory of one image alone needs its function");
            var image = imports.ImportImage(new PlatformHandle(5, Descriptor), properties);
            var semaphore = imports.ImportSemaphore(new PlatformHandle(6, Descriptor));
            semaphore.WaitSemaphore(image);
            semaphore.SignalSemaphore(image);
            Assert(image.TextureId == 7 && image.TextureType == 0x0DE1 && image.InternalFormat == 0x8058 && image.Properties == properties, "An image is a texture with what it was imported with");
            Assert(Caught<NotSupportedException>(() => image.AcquireKeyedMutex(0)) is not null && Caught<NotSupportedException>(() => semaphore.WaitTimelineSemaphore(image, 1)) is not null, "It has no mutex, and the semaphore no values");
            semaphore.Dispose();
            image.Dispose();
            image.Dispose();
        }
        Assert(string.Join("; ", s_gl) == "gen 1; delete 1: 7", $"It is ended once: {string.Join("; ", s_gl)}");
        context.Dispose();
        display.Dispose();
        Assert(display.IsLost && Caught<ObjectDisposedException>(() => _ = context.Context) is not null, "Both are gone after that");
        Marshal.FreeCoTaskMem(s_extensions);

        static T? Caught<T>(Action what) where T : Exception
        {
            try { what(); return null; }
            catch (T e) { return e; }
        }
    }

    private sealed class Drawn : OpenGlControlBase
    {
        public GlVersion Version => GlVersion;
        protected override void OnOpenGlRender(GlInterface gl, int fb) { }
    }

    private static void TestOpenGl()
    {
        s_extensions = Marshal.StringToCoTaskMemUTF8("GL_one GL_two");
        var old = new GlInterface(new GlVersion(GlProfileType.OpenGL, 2, 1), GlFunction);
        var gl = new GlInterface(new GlVersion(GlProfileType.OpenGL, 3, 0), GlFunction);
        Assert(gl.ContextInfo.Extensions.SetEquals(["GL_one", "GL_two"]) && gl.Version is null, $"The context has its extensions: {string.Join(", ", gl.ContextInfo.Extensions)}");
        Assert(gl.IsBlitFramebufferAvailable && !old.IsBlitFramebufferAvailable, "A function of version 3.0 is there from then on");
        gl.GetIntegerv(41, out int answer);
        gl.DeleteTexture(gl.GenTexture());
        Assert(answer == 42 && gl.GetUniformLocationString(1, "größe") == 3, $"What a function gives comes back: {answer}");
        Assert(string.Join("; ", s_gl) == "gen 1; delete 1: 7; uniform größe", $"One is said as many of one, a text with its end: {string.Join("; ", s_gl)}");
        s_log = null;
        Assert(gl.CompileShaderAndGetError(3, "größe") is null && s_source == "3, 1: größe" && gl.LinkProgramAndGetError(9) is null, $"A shader is compiled with its source, and what is made says nothing: {s_source}");
        s_log = "0:1: größe";
        Assert(gl.CompileShaderAndGetError(3, "") == s_log && s_source == "3, 1: " && gl.LinkProgramAndGetError(9) == s_log, "What is not made says why");
        s_log = "";
        Assert(gl.CompileShaderAndGetError(3, "x") == "" && s_room == 4096 && gl.LinkProgramAndGetError(9) == "" && s_room == 0, $"A log without a length is an empty text, not none: {s_room}");
        Assert(gl.GetProcAddress("glClearDepth") == 0 && Throws<EntryPointNotFoundException>(() => old.BlitFramebuffer(0, 0, 0, 0, 0, 0, 0, 0, 0, 0)), "One that is not there throws");
        Assert(Throws<EntryPointNotFoundException>(() => _ = new GlInterface(new GlVersion(GlProfileType.OpenGL, 3, 0), static name => name == "glFlush" ? 0 : GlFunction(name))), "A context without a needed function has no interface");
        var egl = new EglInterface(GlFunction);
        Assert(egl.MakeCurrent(1, 5, 5, 2) && !egl.MakeCurrent(1, 5, 6, 2), "A number is the truth it stands for");
        Marshal.FreeCoTaskMem(s_extensions);

        Assert(FerroIds.TryGetType("OpenGlControlBase", out long known) && FerroClasses.Of(typeof(OpenGlControlBase)) == (nint)FerroImports.Type(known) && FerroClasses.Of(typeof(OpenGlControlBase)) != FerroClasses.Of(typeof(Control)), "FerroUI has the control itself");
        var control = new Drawn();
        var window = new Window { Width = 100, Height = 100, Content = control };
        window.Show();
        window.UpdateLayout();
        control.RequestNextFrameRendering();
        Assert(control.Bounds.Width == 100 && control.Version == default, $"It has its place, and no version without a context: {control.Bounds}, {control.Version}");
        var compositor = ElementComposition.GetElementVisual(window)!.Compositor;
        foreach (var options in new[] { null, new CompositionGlContextOptions(), new CompositionGlContextOptions { GlProfiles = [new GlVersion(GlProfileType.OpenGLES, 3, 0)] } })
            Assert(Frames(compositor.TryCreateCompatibleGlContextAsync(options).AsTask()) is null, "What draws in the memory of the process shows no texture of a graphics card");
        window.Close();

        var renderer = FerroBackendHost.ConfiguredRenderer;
        var builder = AppBuilder.Configure<Application>().UseSkia();
        SkiaPlatform.Initialize(new SkiaOptions { MaxGpuResourceSizeBytes = null, UseStencilBuffers = false });
        FerroBackendHost.ConfiguredRenderer = renderer;
        Assert(builder.RenderingSubsystemName == "Skia" && AppDomain.CurrentDomain.GetAssemblies().All(static a => a.GetName().Name != "SkiaSharp"), "Skia is chosen and has its options, and SkiaSharp is not loaded before it is used");

        static bool Throws<T>(Action what) where T : Exception
        {
            try { what(); return false; }
            catch (T) { return true; }
        }
    }
}
