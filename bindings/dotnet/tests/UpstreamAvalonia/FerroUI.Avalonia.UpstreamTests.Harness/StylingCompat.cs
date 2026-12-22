// The queries of the size of a container, which the original tests make by classes of the packages that FerroUI has in Rust.
using FerroUI.Avalonia.Interop;
using FerroAbi = FerroUI.Abi.Avalonia_Base.FerroAbi;

namespace Avalonia.Styling
{
    /// <summary>A query of FerroUI that is made by its own class.</summary>
    public abstract class SizeQuery : StyleQuery
    {
        private protected unsafe SizeQuery(StyleQuery? previous, delegate*<ulong, int, double, ulong*, int> make, StyleQueryComparisonOperator @operator, double value) : base(Make(previous, make, @operator, value)) { }

        private static unsafe ulong Make(StyleQuery? previous, delegate*<ulong, int, double, ulong*, int> make, StyleQueryComparisonOperator @operator, double value)
        {
            ulong query;
            FerroAbi.Check(make(previous?.FerroHandle ?? 0, (int)@operator, value, &query));
            System.GC.KeepAlive(previous);
            return query;
        }

        public override string ToString(ContainerQuery? owner) => throw new System.NotSupportedException();
    }

    public sealed unsafe class WidthQuery(StyleQuery? previous, StyleQueryComparisonOperator @operator, double value) : SizeQuery(previous, &FerroAbi.ferro_style_queries_width, @operator, value);
    public sealed unsafe class HeightQuery(StyleQuery? previous, StyleQueryComparisonOperator @operator, double value) : SizeQuery(previous, &FerroAbi.ferro_style_queries_height, @operator, value);
}
