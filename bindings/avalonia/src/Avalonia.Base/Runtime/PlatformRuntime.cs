#nullable enable
using Avalonia.Input.Platform;

namespace Avalonia.Platform
{
    /// <summary>The settings of the platform, which are asked of FerroUI; a class of an application says what it overrides.</summary>
    public unsafe partial class DefaultPlatformSettings
    {
        /// <summary>The settings FerroUI has as numbers, in its order.</summary>
        private enum Setting { TapWidth, TapHeight, DoubleTapWidth, DoubleTapHeight, DoubleTapTime, HoldTime, Theme, Contrast, Accent1, Accent2, Accent3, Command, Selection, Word }

        private static DefaultPlatformSettings? s_current;
        private static PlatformHotkeyConfiguration? s_hotkeys;
        private static bool s_isWatched;

        /// <summary>The settings of the application.</summary>
        internal static IPlatformSettings Current => AvaloniaLocator.Current.GetService<IPlatformSettings>() ?? (s_current ??= new DefaultPlatformSettings());

        private static double Number(Setting setting, PointerType type = default) => FerroImports.PlatformNumber((int)setting, (int)type);
        private static string Text(string name)
        {
            FerroSlice text;
            FerroNative.Check(FerroImports.PlatformText(name, &text));
            return text.TakeText();
        }

        /// <summary>Whether there is a platform, whose changes are heard from then on.</summary>
        private static bool Watch() => s_isWatched || (s_isWatched = FerroImports.PlatformWatch(&OnChanged) == 0);

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void OnChanged()
        {
            if (Current is DefaultPlatformSettings own) Dispatcher.UIThread.Post(() => own.OnColorValuesChanged(own.GetColorValues()));
        }

        /// <summary>The gestures of the platform, which are asked for by the names of the properties.</summary>
        private static PlatformHotkeyConfiguration Hotkeys()
        {
            var keys = new PlatformHotkeyConfiguration((KeyModifiers)Number(Setting.Command), (KeyModifiers)Number(Setting.Selection), (KeyModifiers)Number(Setting.Word));
            foreach (var property in typeof(PlatformHotkeyConfiguration).GetProperties())
                if (property.PropertyType == typeof(List<KeyGesture>)) property.SetValue(keys, Text(property.Name).Split(',', StringSplitOptions.RemoveEmptyEntries).Select(KeyGesture.Parse).ToList());
            return Watch() ? s_hotkeys = keys : keys;
        }

        public virtual Size GetTapSize(PointerType type) => new(Number(Setting.TapWidth, type), Number(Setting.TapHeight, type));
        public virtual Size GetDoubleTapSize(PointerType type) => new(Number(Setting.DoubleTapWidth, type), Number(Setting.DoubleTapHeight, type));
        public virtual TimeSpan GetDoubleTapTime(PointerType type) => TimeSpan.FromMilliseconds(Number(Setting.DoubleTapTime, type));
        public virtual TimeSpan HoldWaitDuration => TimeSpan.FromMilliseconds(Number(Setting.HoldTime));
        public PlatformHotkeyConfiguration HotkeyConfiguration => AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? s_hotkeys ?? Hotkeys();
        public virtual string PreferredApplicationLanguage => Text("") is { Length: > 0 } language ? language : System.Globalization.CultureInfo.InstalledUICulture.Name;

        public virtual PlatformColorValues GetColorValues()
        {
            Watch();
            return new PlatformColorValues
            {
                ThemeVariant = (PlatformThemeVariant)Number(Setting.Theme),
                ContrastPreference = (ColorContrastPreference)Number(Setting.Contrast),
                AccentColor1 = Color.FromUInt32((uint)Number(Setting.Accent1)),
                AccentColor2 = Color.FromUInt32((uint)Number(Setting.Accent2)),
                AccentColor3 = Color.FromUInt32((uint)Number(Setting.Accent3)),
            };
        }
    }
}
