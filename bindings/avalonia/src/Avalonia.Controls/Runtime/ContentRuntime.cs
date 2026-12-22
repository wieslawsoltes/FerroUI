#nullable enable
// Content that is an object of .NET, and the templates that show it (managed_content.rs): FerroUI's presenter finds the template, sets the data context and
// keeps the child. .NET is called once for each child.
namespace Avalonia.Controls.Templates
{
    internal static unsafe partial class NativeContent
    {
        /// <summary>FerroUI can show objects of .NET from now on. It writes these, whether somebody in .NET has done so or not.</summary>
        internal static void Start() => _ = (StyledElement.DataContextProperty.Slot, StyledElement.ThemeProperty.Slot, ContentControl.ContentProperty.Slot, ContentControl.ContentTemplateProperty.Slot,
            HeaderedContentControl.HeaderProperty.Slot, HeaderedContentControl.HeaderTemplateProperty.Slot, ItemsControl.ItemTemplateProperty.Slot, ItemsControl.ItemContainerThemeProperty.Slot, Visual.IsVisibleProperty.Slot);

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
            // What the keeper showed before may be in no tree any more.
            FerroElements.Weigh();
            if (form->Data.What is not (0 or 2)) form->Object = keeper.KeepValue(data);
            return answer;
        }

        private static int Text(object? value, bool isText, byte* room, int capacity)
            => isText && value is not string ? -1 : FerroElementBridge.Write(value?.ToString() ?? "", new Span<byte>(room, capacity));

        /// <summary>FerroUI has the templates of <paramref name="owner"/>, a control or the application, as they are in the list.</summary>
        internal static DataTemplates Tie(AvaloniaObject owner, DataTemplates templates)
        {
            templates.CollectionChanged += (_, _) => Give(owner, templates);
            if (owner is IGlobalDataTemplates all) AvaloniaLocator.CurrentMutable.Bind<IGlobalDataTemplates>().ToConstant(all);
            if (templates.Count > 0) Give(owner, templates);
            return templates;
        }

        private static void Give(AvaloniaObject owner, DataTemplates templates)
        {
            fixed (long* first = templates.Select(FerroElementBridge.TemplateId).ToArray()) FerroCalls.DataTemplates((void*)owner.NativeAddress, first, templates.Count);
        }

        /// <summary>The text of inlines, whether they are in a control or not (managed_content.rs).</summary>
        internal static string? TextOf(Documents.InlineCollection all)
        {
            ValueForm form;
            FerroChanges.TakeIfPending();
            fixed (ulong* inlines = all.Select(static one => one.FerroHandle).ToArray()) FerroNative.Check(FerroImports.InlinesText(inlines, all.Count, &form));
            return NativeResources.Read(&form) as string;
        }

        /// <summary>Converts with a converter of FerroUI (managed_convert.rs), or back. A value that comes back is the same object.</summary>
        internal static object? Convert(int converter, IList<object?>? values, object? parameter, ReadOnlySpan<double> settings, bool isBack = false)
        {
            // No converter takes more than four values. The parameter of one in markup is the text of a number.
            object?[] given = [.. (values ?? []).Take(5), parameter];
            var forms = stackalloc ValueForm[given.Length + 1];
            for (int i = 0; i < given.Length; i++)
            {
                if (given[i] is not { } value) continue;
                (forms[i].Kind, forms[i].Value) = value is Primitives.ScrollBarVisibility shown ? (1, (ulong)shown) : (PlainValues.Write(value, &forms[i].Value), forms[i].Value);
                if (forms[i].Kind != 0) forms[i].What = 1;
                else (forms[i].What, forms[i].Object) = (2, Styling.NativeStyles.Keep(value));
            }
            var result = forms + given.Length;
            FerroNative.Check(FerroImports.Convert(converter, isBack, settings, forms, given.Length - 1, parameter as string, result));
            return result->What switch { 8 => AvaloniaProperty.UnsetValue, 9 => given[(int)result->Value], 10 => BindingOperations.DoNothing, _ => NativeResources.Read(result) };
        }
    }
}
