#nullable enable
// The clipboard, drags, pickers and the launcher, which are those of FerroUI. An operation of FerroUI is a task here, and data
// crosses as text, files and bytes in named formats.
using Avalonia.Input.Platform;
using Avalonia.Platform.Storage;
using Avalonia.Platform.Storage.FileIO;

namespace Avalonia.Platform
{
    /// <summary>The asynchronous operations of FerroUI as tasks.</summary>
    internal static unsafe class FerroOperation
    {
        /// <summary>What an operation ends with: its number and its items. Nothing for one the user cancelled or the platform does not have.</summary>
        internal static Task<(long Value, byte[][] Items)> Run(long operation)
        {
            var source = new TaskCompletionSource<(long, byte[][])>();
            FerroImports.Operation(operation, &OnEnded, GCHandle.ToIntPtr(GCHandle.Alloc(source)));
            return source.Task;
        }

        /// <summary>What a data object, or for 0 the clipboard of the window of an element, has in a format; without a format its formats.</summary>
        internal static Task<(long Value, byte[][] Items)> Read(ulong element, long data, DataFormat? format)
        {
            var source = new TaskCompletionSource<(long, byte[][])>();
            FerroImports.TransferRead(element, data, format is null ? -1 : (long)format.Kind, format?.Identifier, &OnEnded, GCHandle.ToIntPtr(GCHandle.Alloc(source)));
            return source.Task;
        }

        /// <summary>A drag that starts with the press as FerroUI has it, whether its event is still being routed or not.</summary>
        internal static Task<(long Value, byte[][] Items)> Drag(PointerPressedEventArgs e, long data, DragDropEffects effects)
        {
            var input = new FerroInputEvent { Kind = (int)FerroInput.PointerPressed, Count = e.ClickCount };
            var root = InputElement.Fill(ref input, e);
            return Run((e.Source as Visual ?? root) is { } element ? FerroImports.Drag(element.FerroHandle, &input, root?.FerroHandle ?? 0, data, (int)effects) : 0);
        }

        /// <summary>What a value is in a format outside of the process: a text, the path of a file, a picture as PNG, or bytes.</summary>
        internal static byte[]? Bytes(object? value) => value switch
        {
            string text => Encoding.UTF8.GetBytes(text),
            IStorageItem file => file.TryGetLocalPath() is { } path ? Encoding.UTF8.GetBytes(path) : null,
            Bitmap picture => NativeBytes.Of((write, state) => FerroImports.BitmapSave(picture.FerroHandle, -1, write, state)).ToArray(),
            _ => value as byte[],
        };

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void OnEnded(long token, int status, long value, TransferItem* given, int count)
        {
            var handle = GCHandle.FromIntPtr((nint)token);
            var source = (TaskCompletionSource<(long, byte[][])>)handle.Target!;
            handle.Free();
            var items = new byte[count][];
            for (int i = 0; i < count; i++) items[i] = new ReadOnlySpan<byte>(given[i].Data, (int)given[i].Length).ToArray();
            if (status < 0) source.SetException(new InvalidOperationException(Encoding.UTF8.GetString(items[0])));
            else source.SetResult((value, items));
        }
    }

    /// <summary>Data FerroUI holds, that of a drag or, for 0, of the clipboard of the window of an element, read as .NET asks for it.</summary>
    internal sealed class FerroData(ulong element, long data, DataFormat[] formats, IStorageItem[] files) : IAsyncDataTransfer
    {
        private sealed class Item(DataFormat[] formats, Func<DataFormat, Task<object?>> read) : IAsyncDataTransferItem
        {
            public IReadOnlyList<DataFormat> Formats => formats;
            public Task<object?> TryGetRawAsync(DataFormat format) => formats.Contains(format) ? read(format) : Task.FromResult<object?>(null);
        }

        public IReadOnlyList<DataFormat> Formats => formats;
        public IReadOnlyList<IAsyncDataTransferItem> Items => field ??= MakeItems();
        public void Dispose() { }

        private Item[] MakeItems()
        {
            var others = Array.FindAll(formats, static format => !format.Equals(DataFormat.File));
            var items = files.Select(static file => new Item([DataFormat.File], _ => Task.FromResult<object?>(file)));
            return [.. others.Length == 0 ? items : items.Prepend(new Item(others, Value))];
        }

        internal static async Task<string[]> Texts(Task<(long Value, byte[][] Items)> operation) => Array.ConvertAll((await operation).Items, Encoding.UTF8.GetString);

        private async Task<object?> Value(DataFormat format) => (await FerroOperation.Read(element, data, format)).Items is not [var bytes, ..] ? null
            : format is DataFormat<string> ? Encoding.UTF8.GetString(bytes) : format is DataFormat<Bitmap> ? new Bitmap(new MemoryStream(bytes)) : bytes;

        /// <summary>The format of the number of a kind and a name.</summary>
        private static DataFormat FormatOf(string known) => ((DataFormatKind)(known[0] - '0'), known[1..]) switch
        {
            (DataFormatKind.Application, var name) => DataFormat.CreateBytesApplicationFormat(name),
            (DataFormatKind.Platform, var name) => DataFormat.CreateBytesPlatformFormat(name),
            (_, "Text") => DataFormat.Text,
            (_, "File") => DataFormat.File,
            _ => DataFormat.Bitmap,
        };

        /// <summary>What a drag carries, which is there already: the tasks that read it have ended.</summary>
        internal static IDataTransfer Of(long data) => new AsyncToSyncDataTransfer(Of(0, data).GetAwaiter().GetResult());

        internal static async Task<FerroData> Of(ulong element, long data)
        {
            var formats = Array.ConvertAll(await Texts(FerroOperation.Read(element, data, null)), FormatOf);
            var files = formats.Contains(DataFormat.File) ? await Texts(FerroOperation.Read(element, data, DataFormat.File)) : [];
            return new FerroData(element, data, formats, Array.ConvertAll(files, static path => StorageProviderHelpers.TryCreateBclStorageItem(path) ?? new BclStorageFile(new(path))));
        }

        /// <summary>A data object of FerroUI with what .NET has, which only takes values of the process where they have a form outside of it.</summary>
        internal static async Task<long> Make(IAsyncDataTransfer source)
        {
            var values = new List<(DataFormat, byte[])>();
            foreach (var item in source.Items)
                foreach (var format in item.Formats)
                    if (format.Kind != DataFormatKind.InProcess && FerroOperation.Bytes(await item.TryGetRawAsync(format)) is { } bytes) values.Add((format, bytes));
            var data = FerroImports.DataNew();
            foreach (var (format, bytes) in values) FerroImports.TransferAdd(data, (long)format.Kind, format.Identifier, bytes);
            return data;
        }

        internal static long Make(IDataTransfer source) => Make((IAsyncDataTransfer)new SyncToAsyncDataTransfer(source)).GetAwaiter().GetResult();
    }

    /// <summary>The clipboard of the window of an element, which gives the platform the data itself.</summary>
    internal sealed class FerroClipboard(Func<ulong> element) : IClipboard
    {
        /// <summary>Says that what is on the clipboard is what this process put there last, whose number it is.</summary>
        private static readonly DataFormat s_mark = DataFormat.CreateBytesApplicationFormat($"ferroui.{Guid.NewGuid():N}");
        private static IAsyncDataTransfer? s_last;

        private static void Keep(IAsyncDataTransfer? data)
        {
            (var last, s_last) = (s_last, data);
            last?.Dispose();
        }

        public Task ClearAsync()
        {
            Keep(null);
            return FerroOperation.Run(FerroImports.ClipboardClear(element()));
        }

        public async Task SetDataAsync(IAsyncDataTransfer? dataTransfer)
        {
            Keep(dataTransfer);
            var data = dataTransfer is null ? 0 : await FerroData.Make(dataTransfer);
            if (data != 0) FerroImports.TransferAdd(data, (long)s_mark.Kind, s_mark.Identifier, [1]);
            await FerroOperation.Run(data == 0 ? FerroImports.ClipboardClear(element()) : FerroImports.ClipboardSet(element(), data));
        }

        public Task FlushAsync() => Task.CompletedTask;
        public async Task<IAsyncDataTransfer?> TryGetDataAsync() => await FerroData.Of(element(), 0) is { Formats.Count: > 0 } data ? data : null;
        public async Task<IAsyncDataTransfer?> TryGetInProcessDataAsync() => s_last != null && (await FerroData.Of(element(), 0)).Formats.Contains(s_mark) ? s_last : null;
    }

    /// <summary>The launcher of the window of an element.</summary>
    internal sealed class FerroLauncher(Func<ulong> element) : ILauncher
    {
        private static async Task<bool> Succeeds(long operation) => (await FerroOperation.Run(operation)).Value != 0;

        public Task<bool> LaunchUriAsync(Uri uri)
        {
            ArgumentNullException.ThrowIfNull(uri);
            return Succeeds(uri.IsAbsoluteUri ? FerroImports.LaunchUri(element(), uri.AbsoluteUri) : 0);
        }

        public Task<bool> LaunchFileAsync(IStorageItem storageItem)
        {
            ArgumentNullException.ThrowIfNull(storageItem);
            return Succeeds(storageItem.TryGetLocalPath() is { } path ? FerroImports.LaunchFile(element(), path) : 0);
        }
    }

    /// <summary>The pickers of the window of an element.</summary>
    internal sealed class FerroStorageProvider(Func<ulong> element) : BclStorageProvider
    {
        private const int Open = 0, Save = 1, Folder = 2;

        public override bool CanOpen => FerroImports.CanPick(element(), Open);
        public override bool CanSave => FerroImports.CanPick(element(), Save);
        public override bool CanPickFolder => FerroImports.CanPick(element(), Folder);

        public override async Task<OpenFilePickerResult> OpenFilePickerWithResultAsync(FilePickerOpenOptions options)
            => new() { Files = Array.ConvertAll(await Pick(Open, options, options.FileTypeFilter, options.SuggestedFileType, null, options.AllowMultiple ? 1 : 0), static path => (IStorageFile)new BclStorageFile(new(path))) };

        public override async Task<SaveFilePickerResult> SaveFilePickerWithResultAsync(FilePickerSaveOptions options)
        {
            int flags = options.ShowOverwritePrompt is { } prompt ? prompt ? 6 : 2 : 0;
            return new() { File = await Pick(Save, options, options.FileTypeChoices, options.SuggestedFileType, options.DefaultExtension, flags) is [var path, ..] ? new BclStorageFile(new(path)) : null };
        }

        public override async Task<IReadOnlyList<IStorageFolder>> OpenFolderPickerAsync(FolderPickerOpenOptions options)
            => Array.ConvertAll(await Pick(Folder, options, null, null, null, options.AllowMultiple ? 1 : 0), static path => (IStorageFolder)new BclStorageFolder(new(path)));

        /// <summary>The base class knows no path of the downloads that the file system has, except on Windows.</summary>
        public override Task<IStorageFolder?> TryGetWellKnownFolderAsync(WellKnownFolder wellKnownFolder)
            => wellKnownFolder == WellKnownFolder.Downloads && !OperatingSystem.IsWindows()
                ? TryGetFolderFromPathAsync(new Uri(Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads"))) : base.TryGetWellKnownFolderAsync(wellKnownFolder);

        private Task<string[]> Pick(int kind, PickerOptions options, IReadOnlyList<FilePickerFileType>? types, FilePickerFileType? suggested, string? extension, int flags)
        {
            static string List(IReadOnlyList<string>? items) => string.Join(';', items ?? []);
            var lines = (types ?? []).Select(static type => $"{type.Name}|{List(type.Patterns)}|{List(type.MimeTypes)}|{List(type.AppleUniformTypeIdentifiers)}");
            int first = suggested is null || types is null ? -1 : types.ToList().IndexOf(suggested);
            return FerroData.Texts(FerroOperation.Run(FerroImports.Pick(element(), kind, options.Title, string.Join('\n', lines), first, options.SuggestedFileName, options.SuggestedStartLocation?.TryGetLocalPath(), extension, flags)));
        }
    }
}

namespace Avalonia.Input
{
    public static partial class DragDrop
    {
        /// <summary>What .NET drags: the target in this process takes it as it is.</summary>
        internal static IDataTransfer? Dragged { get; set; }

        static DragDrop()
        {
            InputElement.RouteInput(FerroInput.DragEnter, DragEnterEvent);
            InputElement.RouteInput(FerroInput.DragOver, DragOverEvent);
            InputElement.RouteInput(FerroInput.DragLeave, DragLeaveEvent);
            InputElement.RouteInput(FerroInput.Drop, DropEvent);
        }

        public static async Task<DragDropEffects> DoDragDropAsync(PointerPressedEventArgs triggerEvent, IDataTransfer dataTransfer, DragDropEffects allowedEffects)
        {
            ArgumentNullException.ThrowIfNull(triggerEvent);
            ArgumentNullException.ThrowIfNull(dataTransfer);
            (var before, Dragged) = (Dragged, dataTransfer);
            try
            {
                return (DragDropEffects)(await Avalonia.Platform.FerroOperation.Drag(triggerEvent, Avalonia.Platform.FerroData.Make(dataTransfer), allowedEffects)).Value;
            }
            finally
            {
                Dragged = before;
                dataTransfer.Dispose();
            }
        }
    }
}
