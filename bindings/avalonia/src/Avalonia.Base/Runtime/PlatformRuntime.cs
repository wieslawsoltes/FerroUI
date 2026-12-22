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

        /// <summary>The settings an application has instead of those of the platform.</summary>
        private static IPlatformSettings? Own => AvaloniaLocator.Current.GetService<IPlatformSettings>();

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
            if (service == typeof(IPlatformSettings) || service == typeof(PlatformHotkeyConfiguration))
                FerroNative.Check(FerroImports.PlatformOwn(service == typeof(IPlatformSettings) ? 0 : (int)FerroPlatform.Hotkeys, &AskCalled));
        }

        /// <summary>Gives FerroUI what an application says instead of the platform; nothing where it has nothing of its own, or says none.</summary>
        private static void Ask(int what, int pointer, void* into)
        {
            var (own, setting, type) = (Own, (FerroPlatform)what, (PointerType)pointer);
            if (setting == FerroPlatform.Hotkeys)
            {
                if ((own?.HotkeyConfiguration ?? AvaloniaLocator.Current.GetService<PlatformHotkeyConfiguration>() ?? s_hotkeys) is { } keys) FerroImports.AssetGive(into, MemoryMarshal.AsBytes<int>(keys.Numbers));
                return;
            }
            Hear(own);
            if (own is null) return;
            if (setting == FerroPlatform.Language)
            {
                if (own.PreferredApplicationLanguage is { } language) FerroImports.AssetGive(into, Encoding.UTF8.GetBytes(language));
                return;
            }
            static double[] Of(Size size) => [size.Width, size.Height];
            static double[] Colors(PlatformColorValues of) => [(double)of.ThemeVariant, (double)of.ContrastPreference, of.AccentColor1.ToUInt32(), of.AccentColor2.ToUInt32(), of.AccentColor3.ToUInt32()];
            double[] numbers = setting switch
            {
                FerroPlatform.Colors => own.GetColorValues() is { } colors ? Colors(colors) : [],
                FerroPlatform.TapSize => Of(own.GetTapSize(type)),
                FerroPlatform.DoubleTapSize => Of(own.GetDoubleTapSize(type)),
                FerroPlatform.DoubleTapTime => [own.GetDoubleTapTime(type).TotalSeconds],
                _ => [own.HoldWaitDuration.TotalSeconds],
            };
            FerroImports.AssetGive(into, MemoryMarshal.AsBytes<double>(numbers));
        }

        /// <summary>Tells FerroUI from now on when the settings of the application change.</summary>
        private static void Hear(IPlatformSettings? own)
        {
            if (own == s_heard) return;
            if (s_heard is { } last)
            {
                last.ColorValuesChanged -= OnOwnColors;
                last.PreferredApplicationLanguageChanged -= OnOwnLanguage;
            }
            if ((s_heard = own) is null) return;
            own.ColorValuesChanged += OnOwnColors;
            own.PreferredApplicationLanguageChanged += OnOwnLanguage;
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
