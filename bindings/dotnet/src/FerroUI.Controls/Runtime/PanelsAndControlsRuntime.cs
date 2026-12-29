namespace FerroUI.Controls
{
    public partial class LayoutTransformControl
    {
        private protected override void OnElementWritten()
        {
            base.OnElementWritten();
            // FerroUI turns the child: the transform is one of its own.
            if (Child is { } child) child.Adopt(RenderTransformProperty, (ITransform?)NativeResources.Own(child, RenderTransformProperty.FerroPropertyId));
        }
    }
}

namespace FerroUI.Controls.Primitives
{
    public partial class PipsPagerTemplateSettings
    {
        public FerroList<int> Pips { get; } = new();

        /// <summary>The list has the numbers of the pages, which are one after the other up to <paramref name="what"/>.</summary>
        internal override void ElementMade(int what)
        {
            if (Pips.Count > what) Pips.RemoveRange(what, Pips.Count - what);
            else Pips.AddRange(Enumerable.Range(Pips.Count + 1, what - Pips.Count));
        }
    }
}

