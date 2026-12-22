#nullable enable
using Avalonia.Input.Platform;

namespace Avalonia.Platform
{
    /// <summary>The settings of the platform, which are asked of FerroUI; a class of an application says what it overrides.</summary>
    public unsafe partial class DefaultPlatformSettings
    {
        private static DefaultPlatformSettings? s_current;
        private static PlatformHotkeyConfiguration? s_hotkeys;
        private static IPlatformSettings? s_heard;
        private static bool s_isWatched;

        /// <summary>The settings of the application.</summary>
        internal static IPlatformSettings Current => Watch() is var _ && Own is { } own ? own : s_current ??= new DefaultPlatformSettings();

        /// <summary>The settings an application has instead of those of the platform, whose changes FerroUI hears.</summary>
        internal static IPlatformSettings? Own => Hear(AvaloniaLocator.Current.GetService<IPlatformSettings>());

        /// <summary>The key gestures there are without a call.</summary>
        internal static PlatformHotkeyConfiguration? Keys => Own?.HotkeyConfiguration ?? AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? s_hotkeys;

        private static T Read<T>(FerroPlatform setting, PointerType type = default) => (T)Described.Read(FerroImports.PlatformSetting<double>((int)setting, (int)type))!;

        /// <summary>Whether there is a platform, whose changes are heard from then on.</summary>
        private static bool Watch() => s_isWatched || (s_isWatched = FerroImports.PlatformWatch(&OnChangedCalled) == 0);

        private static void OnChanged(bool isLanguage)
        {
            if (Current is not DefaultPlatformSettings own) return;
            Action tell = isLanguage ? own.OnPreferredApplicationLanguageChanged : () => own.OnColorValuesChanged(own.GetColorValues());
            Dispatcher.UIThread.Post(tell);
        }

        /// <summary>The gestures of the platform, which are kept as soon as there is one: FerroUI has those of the application from then on.</summary>
        private static PlatformHotkeyConfiguration Hotkeys()
        {
            var keys = new PlatformHotkeyConfiguration(FerroImports.Hotkeys<int>(0, 0, 0, 0));
            if (!Watch()) return keys;
            s_hotkeys = keys;
            Bound(typeof(PlatformHotkeyConfiguration));
            return keys;
        }

        /// <summary>An application has a service of its own: FerroUI asks for its settings and key gestures from then on.</summary>
        internal static void Bound(Type service)
        {
            if (service != typeof(IPlatformSettings) && service != typeof(PlatformHotkeyConfiguration)) return;
            AskedSettings.Start();
            FerroNative.Check(FerroImports.PlatformOwn(service == typeof(PlatformHotkeyConfiguration)));
        }

        /// <summary>Tells FerroUI from now on when the settings of the application change.</summary>
        private static IPlatformSettings? Hear(IPlatformSettings? own)
        {
            if (own == s_heard) return own;
            if (s_heard is { } last)
            {
                last.ColorValuesChanged -= OnOwnColors;
                last.PreferredApplicationLanguageChanged -= OnOwnLanguage;
            }
            if ((s_heard = own) is null) return null;
            own.ColorValuesChanged += OnOwnColors;
            own.PreferredApplicationLanguageChanged += OnOwnLanguage;
            return own;
        }

        private static void OnOwnColors(object? sender, PlatformColorValues colors) => FerroImports.PlatformOwnChanged(false);
        private static void OnOwnLanguage(object? sender, EventArgs e) => FerroImports.PlatformOwnChanged(true);

        public virtual Size GetTapSize(PointerType type) => Read<Size>(FerroPlatform.TapSize, type);
        public virtual Size GetDoubleTapSize(PointerType type) => Read<Size>(FerroPlatform.DoubleTapSize, type);
        public virtual TimeSpan GetDoubleTapTime(PointerType type) => Read<TimeSpan>(FerroPlatform.DoubleTapTime, type);
        public virtual TimeSpan HoldWaitDuration => Read<TimeSpan>(FerroPlatform.HoldTime);
        public PlatformHotkeyConfiguration HotkeyConfiguration => AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? s_hotkeys ?? Hotkeys();
        public virtual string PreferredApplicationLanguage => FerroImports.PlatformLanguage<byte>() is { Length: > 0 } language ? Encoding.UTF8.GetString(language) : System.Globalization.CultureInfo.InstalledUICulture.Name;

        public virtual PlatformColorValues GetColorValues()
        {
            Watch();
            return Read<PlatformColorValues>(FerroPlatform.Colors);
        }
    }
}
