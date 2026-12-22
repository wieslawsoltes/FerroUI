#nullable enable
namespace Avalonia.Controls
{
    public partial class Control
    {
        private Templates.DataTemplates? _dataTemplates { get => OfControl?.DataTemplates; set => MakeOfControl().DataTemplates = Templates.NativeContent.Tie(this, value!); }
    }
}
