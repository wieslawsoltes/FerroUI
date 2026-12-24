#nullable enable
namespace Avalonia.Data
{
    public partial class Binding
    {
        public Binding() : base() { }
        public Binding(string path) : base(path, BindingMode.Default) { }
        public Binding(string path, BindingMode mode) : base(path, mode) { }
    }
}
