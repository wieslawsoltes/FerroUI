#nullable enable
// Content that is an object of .NET, and the templates that show it (managed_content.rs): FerroUI's presenter finds the template, sets the data context and
// keeps the child. .NET is called once for each child.
namespace Avalonia.Controls.Templates
{
    internal static unsafe partial class NativeContent
    {
        /// <summary>FerroUI can show objects of .NET from now on. It writes these, whether somebody in .NET has done so or not.</summary>
        internal static void Start() => _ = (StyledElement.DataContextProperty.Slot, StyledElement.ThemeProperty.Slot, ContentControl.ContentProperty.Slot, ContentControl.ContentTemplateProperty.Slot,
            HeaderedContentControl.HeaderProperty.Slot, HeaderedContentControl.HeaderTemplateProperty.Slot, ItemsControl.ItemTemplateProperty.Slot, ItemsControl.ItemContainerThemeProperty.Slot);

        private static int Show(object? template, ShownForm* form)
        {
            if ((form->Steps & 16) != 0) (NativeResources.ObjectAt(&form->Object) as IDisposable)?.Dispose();
            var data = NativeResources.Read(&form->Data);
            if ((form->Steps & (4 | 8)) != 0)
            {
                if (template is not ITreeDataTemplate tree) return 0;
                if ((form->Steps & 8) != 0 && AvaloniaObject.At((nint)form->Before) is { } branch) form->Kept = branch.KeepValue(tree.BindChildren(branch, ItemsControl.ItemsSourceProperty, data!));
                return 1;
            }
            if (template is not IDataTemplate known || (form->Steps & 1) != 0 && !known.Match(data)) return 0;
            var recycling = known as IRecyclingDataTemplate;
            int answer = recycling is null ? 1 : 3;
            if ((form->Steps & 2) == 0) return answer;
            var before = AvaloniaObject.At((nint)form->Before) as Control;
            var built = recycling is null ? known.Build(data) : recycling.Build(data, before);
            form->Built = (void*)(built?.NativeAddress ?? 0);
            if (FerroElementBridge.ElementOfData((nint)form->Keeper) is not AvaloniaObject keeper) return answer;
            if (built != null && !ReferenceEquals(built, before)) form->Kept = keeper.KeepValue(built);
            if (form->Data.What is not (0 or 2)) form->Object = keeper.KeepValue(data);
            return answer;
        }

        private static int Text(FerroObjectForm* value, byte* room, int capacity)
            => FerroElementBridge.Write(default(FerroHeld).Read(in *value, 0)?.ToString() ?? "", new Span<byte>(room, capacity));

        /// <summary>FerroUI has the templates of <paramref name="owner"/>, a control or the application, as they are in the list.</summary>
        internal static DataTemplates Tie(AvaloniaObject owner, DataTemplates templates)
        {
            templates.CollectionChanged += (_, _) => Give(owner, templates);
            if (templates.Count > 0) Give(owner, templates);
            return templates;
        }

        private static void Give(AvaloniaObject owner, DataTemplates templates)
        {
            fixed (long* first = templates.Select(FerroElementBridge.TemplateId).ToArray()) FerroCalls.DataTemplates((void*)owner.NativeAddress, first, templates.Count);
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
