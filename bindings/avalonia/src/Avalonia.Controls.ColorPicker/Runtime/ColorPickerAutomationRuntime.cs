#nullable enable
using System;
using Avalonia.Automation.Provider;
using Avalonia.Controls.Primitives;
using Avalonia.Media;

namespace Avalonia.Automation.Peers
{
    public partial class ColorSpectrumAutomationPeer
    {
        public ColorSpectrumAutomationPeer(ColorSpectrum owner) : base(owner)
        {
            owner.PropertyChanged += (_, e) =>
            {
                if (e.Property == ColorSpectrum.ColorProperty)
                    RaisePropertyChangedEvent(
                        Avalonia.Automation.ValuePatternIdentifiers.ValueProperty,
                        e.OldValue?.ToString(),
                        e.NewValue?.ToString());
            };
        }
        protected internal ColorSpectrumAutomationPeer() : base() { }

        public new ColorSpectrum Owner => (ColorSpectrum)base.Owner;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public string Value => Owner.Color.ToString();

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
        protected override string GetClassNameCore() => "ColorSpectrum";

        public void SetValue(string? value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            var color = Color.Parse(value!);
            Owner.SetCurrentValue(ColorSpectrum.ColorProperty, color);
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    [global::FerroUI.Avalonia.Interop.FerroHears("Color", "HsvColor")]
    public partial class ColorSpectrum
    {
        private bool _updatingColor;

        static ColorSpectrum()
        {
            HsvColorProperty.OverrideDefaultValue<ColorSpectrum>(Colors.White.ToHsv());
        }

        protected override void OnPropertyChanged(AvaloniaPropertyChangedEventArgs change)
        {
            base.OnPropertyChanged(change);
            if (_updatingColor) return;
            if (change.Property == HsvColorProperty)
            {
                _updatingColor = true;
                try { Color = change.GetNewValue<HsvColor>().ToRgb(); }
                finally { _updatingColor = false; }
            }
            else if (change.Property == ColorProperty)
            {
                _updatingColor = true;
                try { HsvColor = change.GetNewValue<Color>().ToHsv(); }
                finally { _updatingColor = false; }
            }
        }

        protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer()
            => new global::Avalonia.Automation.Peers.ColorSpectrumAutomationPeer(this);
    }
}
