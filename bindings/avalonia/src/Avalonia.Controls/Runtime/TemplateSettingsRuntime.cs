#nullable enable
// The values a template reads of a control, which FerroUI computes.

namespace Avalonia.Controls.Primitives
{
    public partial class PipsPagerTemplateSettings
    {
        public AvaloniaList<int> Pips { get; } = new();

        private protected override void OnTaken()
        {
            FerroElementBridge.Attach(FerroHandle, Weak, 0);
            ElementMade(1);
        }

        /// <summary>The list has the numbers of the pages, which are one after the other.</summary>
        internal override unsafe void ElementMade(int what)
        {
            int count = FerroImports.Pips((void*)NativeAddress);
            if (Pips.Count > count) Pips.RemoveRange(count, Pips.Count - count);
            else Pips.AddRange(Enumerable.Range(Pips.Count + 1, count - Pips.Count));
        }
    }
}
