#nullable enable
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Media;
using Avalonia.Media.Imaging;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Platform
{
    /// <summary>The settings of the platform as FerroUI has them; a class of an application says what it overrides.</summary>
    public unsafe partial class DefaultPlatformSettings
    {
        private static FerroPlatformSettings? s_values;
        private static string[] s_lines = Array.Empty<string>();
        private static readonly FerroPlatformSettings s_defaults = new()
        {
            TouchTapWidth = 10, TouchTapHeight = 10, TapWidth = 4, TapHeight = 4, TouchDoubleTapWidth = 16, TouchDoubleTapHeight = 16, DoubleTapWidth = 4, DoubleTapHeight = 4,
            TouchDoubleTapTime = 500, DoubleTapTime = 500, HoldTime = 300, CommandModifiers = (int)KeyModifiers.Control, SelectionModifiers = (int)KeyModifiers.Shift, WordModifiers = (int)KeyModifiers.Control,
        };
        private static PlatformHotkeyConfiguration? s_hotkeys;

        /// <summary>The settings of the application.</summary>
        internal static IPlatformSettings Current => AvaloniaLocator.Current.GetService<IPlatformSettings>() ?? (s_current ??= new DefaultPlatformSettings());
        private static DefaultPlatformSettings? s_current;

        private static FerroPlatformSettings Values
        {
            get
            {
                if (s_values is { } known) return known;
                if (!FerroNative.IsAvailable || !FerroNative.IsUiThread) return s_defaults;
                var values = new FerroPlatformSettings[1];
                fixed (FerroPlatformSettings* into = values)
                {
                    nint at = (nint)into;
                    int status = 0;
                    var text = NativeBytes.Of((write, state) => { status = FerroImports.PlatformSettings((FerroPlatformSettings*)at, write, state); return 0; });
                    if (status < 0) return s_defaults;
                    s_lines = Encoding.UTF8.GetString(text.ToArray()).Split('\n');
                }
                FerroImports.PlatformWatch(&OnChanged);
                s_values = values[0];
                return values[0];
            }
        }

        [UnmanagedCallersOnly(CallConvs = new[] { typeof(CallConvCdecl) })]
        private static void OnChanged()
        {
            s_values = null;
            if (Current is DefaultPlatformSettings own) Dispatcher.UIThread.Post(() => own.OnColorValuesChanged(own.GetColorValues()));
        }

        /// <summary>The gestures of the platform, by the lines FerroUI gives.</summary>
        private static PlatformHotkeyConfiguration Hotkeys(in FerroPlatformSettings settings, IEnumerable<string> lines)
        {
            var keys = new PlatformHotkeyConfiguration((KeyModifiers)settings.CommandModifiers, (KeyModifiers)settings.SelectionModifiers, (KeyModifiers)settings.WordModifiers);
            foreach (var line in lines)
            {
                var (name, gestures) = (line[..line.IndexOf('=')], line[(line.IndexOf('=') + 1)..].Split(',', StringSplitOptions.RemoveEmptyEntries).Select(KeyGesture.Parse).ToList());
                switch (name)
                {
                    case nameof(keys.Copy): keys.Copy = gestures; break;
                    case nameof(keys.Cut): keys.Cut = gestures; break;
                    case nameof(keys.Paste): keys.Paste = gestures; break;
                    case nameof(keys.Undo): keys.Undo = gestures; break;
                    case nameof(keys.Redo): keys.Redo = gestures; break;
                    case nameof(keys.SelectAll): keys.SelectAll = gestures; break;
                    case nameof(keys.MoveCursorToTheStartOfLine): keys.MoveCursorToTheStartOfLine = gestures; break;
                    case nameof(keys.MoveCursorToTheEndOfLine): keys.MoveCursorToTheEndOfLine = gestures; break;
                    case nameof(keys.MoveCursorToTheStartOfDocument): keys.MoveCursorToTheStartOfDocument = gestures; break;
                    case nameof(keys.MoveCursorToTheEndOfDocument): keys.MoveCursorToTheEndOfDocument = gestures; break;
                    case nameof(keys.MoveCursorToTheStartOfLineWithSelection): keys.MoveCursorToTheStartOfLineWithSelection = gestures; break;
                    case nameof(keys.MoveCursorToTheEndOfLineWithSelection): keys.MoveCursorToTheEndOfLineWithSelection = gestures; break;
                    case nameof(keys.MoveCursorToTheStartOfDocumentWithSelection): keys.MoveCursorToTheStartOfDocumentWithSelection = gestures; break;
                    case nameof(keys.MoveCursorToTheEndOfDocumentWithSelection): keys.MoveCursorToTheEndOfDocumentWithSelection = gestures; break;
                    case nameof(keys.OpenContextMenu): keys.OpenContextMenu = gestures; break;
                    case nameof(keys.Back): keys.Back = gestures; break;
                    case nameof(keys.PageUp): keys.PageUp = gestures; break;
                    case nameof(keys.PageDown): keys.PageDown = gestures; break;
                    case nameof(keys.PageLeft): keys.PageLeft = gestures; break;
                    case nameof(keys.PageRight): keys.PageRight = gestures; break;
                }
            }
            return keys;
        }

        private static bool IsTouch(PointerType type) => type is PointerType.Touch or PointerType.Pen;
        public virtual Size GetTapSize(PointerType type) => IsTouch(type) ? new(Values.TouchTapWidth, Values.TouchTapHeight) : new(Values.TapWidth, Values.TapHeight);
        public virtual Size GetDoubleTapSize(PointerType type) => IsTouch(type) ? new(Values.TouchDoubleTapWidth, Values.TouchDoubleTapHeight) : new(Values.DoubleTapWidth, Values.DoubleTapHeight);
        public virtual TimeSpan GetDoubleTapTime(PointerType type) => TimeSpan.FromMilliseconds(IsTouch(type) ? Values.TouchDoubleTapTime : Values.DoubleTapTime);
        public virtual TimeSpan HoldWaitDuration => TimeSpan.FromMilliseconds(Values.HoldTime);
        public PlatformHotkeyConfiguration HotkeyConfiguration => AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? (s_hotkeys ??= Hotkeys(Values, s_lines.Skip(1)));
        public virtual string PreferredApplicationLanguage => Values.HoldTime > 0 && s_lines is [{ Length: > 0 } language, ..] ? language : System.Globalization.CultureInfo.InstalledUICulture.Name;

        public virtual PlatformColorValues GetColorValues()
        {
            var values = Values;
            return new PlatformColorValues
            {
                ThemeVariant = values.IsDark != 0 ? PlatformThemeVariant.Dark : PlatformThemeVariant.Light, ContrastPreference = values.IsHighContrast != 0 ? ColorContrastPreference.High : ColorContrastPreference.NoPreference,
                AccentColor1 = Color.FromUInt32(values.Accent1), AccentColor2 = Color.FromUInt32(values.Accent2), AccentColor3 = Color.FromUInt32(values.Accent3),
            };
        }

        public virtual event EventHandler<PlatformColorValues>? ColorValuesChanged;
        public virtual event EventHandler? PreferredApplicationLanguageChanged;
        protected void OnColorValuesChanged(PlatformColorValues colorValues) => ColorValuesChanged?.Invoke(this, colorValues);
        protected void OnPreferredApplicationLanguageChanged() => PreferredApplicationLanguageChanged?.Invoke(this, EventArgs.Empty);
    }
}
