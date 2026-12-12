#nullable enable
using System;
using Avalonia.Automation.Provider;
using Avalonia.Controls.Primitives;
using Avalonia.Media;

namespace Avalonia.Automation.Peers
{
    public partial class ColorSpectrumAutomationPeer
    {
        public ColorSpectrumAutomationPeer(ColorSpectrum owner) : base(owner) { }
        protected internal ColorSpectrumAutomationPeer() : base() { }

        public new ColorSpectrum Owner => (ColorSpectrum)base.Owner;
        public bool IsReadOnly => !Owner.IsEffectivelyEnabled;
        public string Value => Owner.Color.ToString();

        protected override AutomationControlType GetAutomationControlTypeCore() => AutomationControlType.Custom;
        protected override string GetClassNameCore() => "ColorSpectrum";

        public void SetValue(string? value)
        {
            if (!IsEnabled()) throw new ElementNotEnabledException();
            if (!string.IsNullOrWhiteSpace(value) && Color.TryParse(value, out var color))
                Owner.Color = color;
        }
    }
}

namespace Avalonia.Controls.Primitives
{
    public partial class ColorSpectrum
    {
        protected override global::Avalonia.Automation.Peers.AutomationPeer OnCreateAutomationPeer()
            => new global::Avalonia.Automation.Peers.ColorSpectrumAutomationPeer(this);
    }
}
