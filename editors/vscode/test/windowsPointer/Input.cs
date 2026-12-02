using System;
using System.ComponentModel;
using System.Runtime.InteropServices;

public sealed class InstalledWindowPointer : IDisposable
{
    private const uint LeftDown = 0x0002;
    private const uint LeftUp = 0x0004;
    private const uint KeyUp = 0x0002;
    private const uint ExtendedKey = 0x0001;
    private const int LeftButton = 0x01;
    private const ushort ShiftKey = 0x10;
    private const ushort InsertKey = 0x2D;
    private const uint RootWindow = 2;

    private readonly IntPtr window;
    private readonly IntPtr previousDpi;
    private readonly Point initialCursor;
    private bool held;

    public InstalledWindowPointer(IntPtr window)
    {
        this.window = window;
        RequireForeground();
        if (GetAsyncKeyState(LeftButton) < 0)
            throw new InvalidOperationException("The left mouse button is already held.");
        previousDpi = SetThreadDpiAwarenessContext(new IntPtr(-4));
        if (previousDpi == IntPtr.Zero || !GetCursorPos(out initialCursor))
            throw new Win32Exception(Marshal.GetLastWin32Error());
    }

    public void Move(int x, int y)
    {
        RequireForeground();
        var point = new Point { X = x, Y = y };
        if (!ClientToScreen(window, ref point))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        RequireHit(point);
        if (!SetCursorPos(point.X, point.Y))
            throw new Win32Exception(Marshal.GetLastWin32Error());
    }

    public void Down()
    {
        RequireForeground();
        Point current;
        if (!GetCursorPos(out current))
            throw new Win32Exception(Marshal.GetLastWin32Error());
        RequireHit(current);
        Send(Mouse(LeftDown));
        held = true;
    }

    public void Up()
    {
        if (!held) return;
        Send(Mouse(LeftUp));
        held = false;
    }

    public void Press(string name)
    {
        RequireForeground();
        ushort key;
        uint flags = 0;
        switch (name)
        {
            case "Enter": key = 0x0D; break;
            case "Tab":
            case "Shift+Tab":
            case "Insert+Tab": key = 0x09; break;
            case "Escape": key = 0x1B; break;
            case "Home": key = 0x24; flags = ExtendedKey; break;
            case "ArrowRight": key = 0x27; flags = ExtendedKey; break;
            default: throw new ArgumentException("Unknown desktop test key.", "name");
        }
        ushort modifier = name == "Shift+Tab" ? ShiftKey : name == "Insert+Tab" ? InsertKey : (ushort)0;
        if (modifier != 0)
        {
            if (GetAsyncKeyState(modifier) < 0)
                throw new InvalidOperationException("The modifier key is already held.");
            uint modifierFlags = modifier == InsertKey ? ExtendedKey : 0;
            Send(Key(modifier, modifierFlags), Key(key, 0), Key(key, KeyUp), Key(modifier, modifierFlags | KeyUp));
        }
        else Send(Key(key, flags), Key(key, flags | KeyUp));
    }

    public void Dispose()
    {
        try
        {
            Up();
            if (GetForegroundWindow() == window) SetCursorPos(initialCursor.X, initialCursor.Y);
        }
        finally { SetThreadDpiAwarenessContext(previousDpi); }
    }

    private void RequireForeground()
    {
        if (window == IntPtr.Zero || GetForegroundWindow() != window)
            throw new InvalidOperationException("Focus the isolated VS Code test window on an unlocked Windows desktop.");
    }

    private void RequireHit(Point point)
    {
        if (GetAncestor(WindowFromPoint(point), RootWindow) != window)
            throw new InvalidOperationException("The pointer target is outside the isolated VS Code test window.");
    }

    private static Input Mouse(uint flags)
    {
        return new Input { Data = new InputData { Mouse = new MouseInput { Flags = flags } } };
    }

    private static Input Key(ushort key, uint flags)
    {
        return new Input { Type = 1, Data = new InputData { Keyboard = new KeyInput { Key = key, Flags = flags } } };
    }

    private static void Send(params Input[] events)
    {
        if (SendInput((uint)events.Length, events, Marshal.SizeOf(typeof(Input))) != events.Length)
            throw new Win32Exception(Marshal.GetLastWin32Error(), "Windows did not accept the input event.");
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct Point { public int X, Y; }

    [StructLayout(LayoutKind.Sequential)]
    private struct Input { public uint Type; public InputData Data; }

    [StructLayout(LayoutKind.Explicit)]
    private struct InputData
    {
        [FieldOffset(0)] public MouseInput Mouse;
        [FieldOffset(0)] public KeyInput Keyboard;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct MouseInput
    {
        public int X, Y;
        public uint MouseData, Flags, Time;
        public UIntPtr ExtraInfo;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct KeyInput
    {
        public ushort Key, Scan;
        public uint Flags, Time;
        public UIntPtr ExtraInfo;
    }

    [DllImport("user32.dll", SetLastError = true)]
    private static extern uint SendInput(uint count, [In] Input[] events, int size);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern bool ClientToScreen(IntPtr window, ref Point point);
    [DllImport("user32.dll", SetLastError = true)]
    private static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")]
    private static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")]
    private static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")]
    private static extern IntPtr GetAncestor(IntPtr window, uint flag);
    [DllImport("user32.dll")]
    private static extern short GetAsyncKeyState(int key);
}
