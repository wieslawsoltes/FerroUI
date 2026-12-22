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

    [UnmanagedCallersOnly(CallConvs = [typeof(CallConvStdcall)])]
    private static void Unused() { }

    private static nint GlFunction(string name) => name switch
    {
        "glGetString" => (nint)(delegate* unmanaged[Stdcall]<int, nint>)&GetString,
        "glGenTextures" => (nint)(delegate* unmanaged[Stdcall]<int, int*, void>)&GenTextures,
        "glDeleteTextures" => (nint)(delegate* unmanaged[Stdcall]<int, int*, void>)&DeleteTextures,
        "glGetUniformLocation" => (nint)(delegate* unmanaged[Stdcall]<int, nint, int>)&UniformLocation,
        "glGetIntegerv" => (nint)(delegate* unmanaged[Stdcall]<int, int*, void>)&GetIntegerv,
        "eglMakeCurrent" => (nint)(delegate* unmanaged[Stdcall]<nint, nint, nint, nint, int>)&MakeCurrent,
        "glClearDepth" or "eglSetDamageRegionKHR" => 0,
        _ => (nint)(delegate* unmanaged[Stdcall]<void>)&Unused,
    };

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
