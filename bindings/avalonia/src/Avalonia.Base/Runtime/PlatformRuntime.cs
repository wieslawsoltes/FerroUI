#nullable enable
using Avalonia.Input.Platform;

namespace Avalonia.Platform
{
    /// <summary>The settings of the platform, which are asked of FerroUI; a class of an application says what it overrides.</summary>
    public unsafe partial class DefaultPlatformSettings
    {
        /// <summary>The settings FerroUI has as numbers, in its order.</summary>
        private enum Setting { TapWidth, TapHeight, DoubleTapWidth, DoubleTapHeight, DoubleTapTime, HoldTime, Command, Selection, Word }

        private static DefaultPlatformSettings? s_current;
        private static PlatformHotkeyConfiguration? s_hotkeys;
        private static bool s_isWatched;

        /// <summary>The settings of the application.</summary>
        internal static IPlatformSettings Current => AvaloniaLocator.Current.GetService<IPlatformSettings>() ?? (s_current ??= new DefaultPlatformSettings());

        private static double Number(Setting setting, PointerType type = default) => FerroImports.PlatformNumber((int)setting, (int)type);

        /// <summary>Whether there is a platform, whose changes are heard from then on.</summary>
        private static bool Watch() => s_isWatched || (s_isWatched = FerroImports.PlatformWatch(&OnChanged) == 0);

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void OnChanged()
        {
            if (Current is DefaultPlatformSettings own) Dispatcher.UIThread.Post(() => own.OnColorValuesChanged(own.GetColorValues()));
        }

        /// <summary>The gestures of the platform: a line for each property.</summary>
        private static PlatformHotkeyConfiguration Hotkeys()
        {
            var keys = new PlatformHotkeyConfiguration((KeyModifiers)Number(Setting.Command), (KeyModifiers)Number(Setting.Selection), (KeyModifiers)Number(Setting.Word));
            foreach (var line in Encoding.UTF8.GetString(FerroImports.PlatformGestures<byte>()).Split('\n'))
                typeof(PlatformHotkeyConfiguration).GetProperty(line[..line.IndexOf('\t')])!.SetValue(keys, line[(line.IndexOf('\t') + 1)..].Split(',', StringSplitOptions.RemoveEmptyEntries).Select(KeyGesture.Parse).ToList());
            return Watch() ? s_hotkeys = keys : keys;
        }

        public virtual Size GetTapSize(PointerType type) => new(Number(Setting.TapWidth, type), Number(Setting.TapHeight, type));
        public virtual Size GetDoubleTapSize(PointerType type) => new(Number(Setting.DoubleTapWidth, type), Number(Setting.DoubleTapHeight, type));
        public virtual TimeSpan GetDoubleTapTime(PointerType type) => TimeSpan.FromMilliseconds(Number(Setting.DoubleTapTime, type));
        public virtual TimeSpan HoldWaitDuration => TimeSpan.FromMilliseconds(Number(Setting.HoldTime));
        public PlatformHotkeyConfiguration HotkeyConfiguration => AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? s_hotkeys ?? Hotkeys();
        public virtual string PreferredApplicationLanguage => FerroImports.PlatformLanguage<byte>() is { Length: > 0 } language ? Encoding.UTF8.GetString(language) : System.Globalization.CultureInfo.InstalledUICulture.Name;

        public virtual PlatformColorValues GetColorValues()
        {
            Watch();
            var values = FerroImports.PlatformColors<uint>();
            return new()
            {
                ThemeVariant = (PlatformThemeVariant)values[0],
                ContrastPreference = (ColorContrastPreference)values[1],
                AccentColor1 = Color.FromUInt32(values[2]),
                AccentColor2 = Color.FromUInt32(values[3]),
                AccentColor3 = Color.FromUInt32(values[4]),
            };
        }
    }
}
