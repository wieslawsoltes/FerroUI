#nullable enable
// Content that is an object of .NET, and the templates that show it (managed_content.rs): FerroUI's presenter finds the template, sets the data context and
// keeps the child. .NET is called once for each child.
using System.Runtime.InteropServices;
using Avalonia.Controls.Presenters;

namespace Avalonia.Controls.Templates
{
    internal static unsafe class NativeContent
    {
        static NativeContent()
        {
            // FerroUI writes it, whether somebody in .NET has done so or not.
            _ = StyledElement.DataContextProperty.Slot;
            var calls = new ContentCalls { Show = &Show, Text = &Text };
            FerroImports.ContentCalls(&calls);
        }

        /// <summary>FerroUI can show objects of .NET from now on.</summary>
        internal static void Start() { }

        /// <summary>Whether a template matches the data and what it builds, for a presenter; and whether it takes a control it built before.</summary>
        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static byte Show(void* template, ShownForm* form)
        {
            try
            {
                var data = NativeResources.Read(&form->Data);
                if (FerroElementBridge.ObjectOf(template) is not IDataTemplate known || (form->Steps & 1) != 0 && !known.Match(data)) return 0;
                var recycling = known as IRecyclingDataTemplate;
                if ((form->Steps & 2) != 0)
                {
                    var before = AvaloniaObject.At((nint)form->Before) as Control;
                    var built = recycling is null ? known.Build(data) : recycling.Build(data, before);
                    form->Built = (void*)(built?.NativeAddress ?? 0);
                    if (FerroElementBridge.ElementOfData((nint)form->Keeper) is AvaloniaObject keeper)
                    {
                        if (built != null && !ReferenceEquals(built, before)) form->Kept = keeper.KeepValue(built);
                        if (form->Data.What is not (0 or 2)) form->Object = keeper.KeepValue(data);
                    }
                }
                return recycling is null ? (byte)1 : (byte)3;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static int Text(FerroObjectForm* value, byte* room, int capacity)
        {
            try
            {
                var text = default(FerroHeld).Read(in *value, 0)?.ToString() ?? "";
                int length = Encoding.UTF8.GetByteCount(text);
                if (length <= capacity) Encoding.UTF8.GetBytes(text, new Span<byte>(room, capacity));
                return length;
            }
            catch (Exception e) { FerroElementBridge.Failed(e); return 0; }
        }

        /// <summary>FerroUI has the templates of <paramref name="owner"/>, a control or the application, as they are in the list.</summary>
        internal static DataTemplates Tie(AvaloniaObject owner, DataTemplates templates)
        {
            templates.CollectionChanged += (_, _) => Give(owner, templates);
            if (templates.Count > 0) Give(owner, templates);
            return templates;
        }

        private static void Give(AvaloniaObject owner, DataTemplates templates)
        {
            var numbers = templates.Select(FerroElementBridge.TemplateId).ToArray();
            FerroElementBridge.Enter();
            try { fixed (long* first = numbers) FerroNative.Check(FerroImports.DataTemplates((void*)owner.NativeAddress, first, numbers.Length)); }
            finally { FerroElementBridge.Leave(); }
        }

        /// <summary>What the class of FerroUI of a control says to a presenter in its template: whether it shows its content there.</summary>
        internal static bool Register(Control host, ContentPresenter presenter)
        {
            FerroElementBridge.Enter();
            try { return FerroImports.PresenterRegister((void*)host.NativeAddress, (void*)presenter.NativeAddress); }
            finally { FerroElementBridge.Leave(); }
        }
    }
}

namespace Avalonia
{
    public partial class Application
    {
        private Controls.Templates.DataTemplates? _dataTemplates
        {
            get;
            set
            {
                field = Controls.Templates.NativeContent.Tie(this, value!);
                AvaloniaLocator.CurrentMutable.Bind<Controls.IGlobalDataTemplates>().ToConstant(this);
            }
        }
    }
}
