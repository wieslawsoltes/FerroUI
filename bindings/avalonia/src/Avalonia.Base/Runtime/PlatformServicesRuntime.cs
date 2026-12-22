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
        internal static Task<(long Value, byte[][] Items)> Run(long operation) => Ended(source => FerroImports.Operation(operation, &OnEnded, source));

        /// <summary>What a data object, or for 0 the clipboard of the window of an element, has in a format; without a format its formats.</summary>
        internal static Task<(long Value, byte[][] Items)> Read(ulong element, long data, DataFormat? format)
            => Ended(source => FerroImports.TransferRead(element, data, format is null ? -1 : (long)format.Kind, format?.Identifier, &OnEnded, source));

        /// <summary>The end of what <paramref name="start"/> starts, which is given the token of it.</summary>
        private static Task<(long Value, byte[][] Items)> Ended(Action<long> start)
        {
            var source = new TaskCompletionSource<(long, byte[][])>();
            start(GCHandle.ToIntPtr(GCHandle.Alloc(source)));
            return source.Task;
        }

        /// <summary>A drag that starts with the press as FerroUI has it, whether its event is still being routed or not.</summary>
        internal static Task<(long Value, byte[][] Items)> Drag(PointerPressedEventArgs e, long data, DragDropEffects effects)
        {
            var input = new FerroInputEvent { Kind = (int)FerroInput.PointerPressed };
            var (text, root) = ((string?)null, (Visual?)null);
            Interactivity.InputArguments.Of(typeof(PointerPressedEventArgs))!.Read(e, ref input, ref text, ref root);
            return Run((e.Source as Visual ?? root) is { } element ? FerroImports.Drag(element.FerroHandle, &input, root?.FerroHandle ?? 0, data, (int)effects) : 0);
        }

        /// <summary>What a value is in a format outside of the process: a text, the path of a file, a picture as PNG, or bytes.</summary>
        internal static byte[]? Bytes(object? value) => value switch
        {
            string text => Encoding.UTF8.GetBytes(text),
            IStorageItem file => file.TryGetLocalPath() is { } path ? Encoding.UTF8.GetBytes(path) : null,
            Bitmap picture => FerroImports.BitmapSave<byte>(picture.FerroHandle, false, 0),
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
            return new FerroData(element, data, formats, Array.ConvertAll(files, static path => BclStorageItem.Found(FerroStorage.Find, path) ?? new BclStorageFile(path)));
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

        public Task<bool> LaunchUriAsync(Uri uri) => Succeeds(FerroBound.NotNull(uri).IsAbsoluteUri ? FerroImports.LaunchUri(element(), uri.AbsoluteUri) : 0);
        public Task<bool> LaunchFileAsync(IStorageItem storageItem) => Succeeds(FerroBound.NotNull(storageItem).TryGetLocalPath() is { } path ? FerroImports.LaunchFile(element(), path) : 0);
    }

    /// <summary>The pickers of the window of an element, and the files FerroUI finds.</summary>
    internal sealed class BclStorageProvider(Func<ulong> element) : IStorageProvider
    {
        private const int Open = 0, Save = 1, Folder = 2;

        public bool CanOpen => FerroImports.CanPick(element(), Open);
        public bool CanSave => FerroImports.CanPick(element(), Save);
        public bool CanPickFolder => FerroImports.CanPick(element(), Folder);

        public async Task<IReadOnlyList<IStorageFile>> OpenFilePickerAsync(FilePickerOpenOptions options) => (await OpenFilePickerWithResultAsync(options)).Files;
        public async Task<IStorageFile?> SaveFilePickerAsync(FilePickerSaveOptions options) => (await SaveFilePickerWithResultAsync(options)).File;

        public async Task<OpenFilePickerResult> OpenFilePickerWithResultAsync(FilePickerOpenOptions options)
            => new() { Files = Array.ConvertAll(await Pick(Open, options, options.FileTypeFilter, options.SuggestedFileType, null, options.AllowMultiple ? 1 : 0), static path => (IStorageFile)new BclStorageFile(path)) };

        public async Task<SaveFilePickerResult> SaveFilePickerWithResultAsync(FilePickerSaveOptions options)
        {
            int flags = options.ShowOverwritePrompt is { } prompt ? prompt ? 6 : 2 : 0;
            return new() { File = await Pick(Save, options, options.FileTypeChoices, options.SuggestedFileType, options.DefaultExtension, flags) is [var path, ..] ? new BclStorageFile(path) : null };
        }

        public async Task<IReadOnlyList<IStorageFolder>> OpenFolderPickerAsync(FolderPickerOpenOptions options)
            => Array.ConvertAll(await Pick(Folder, options, null, null, null, options.AllowMultiple ? 1 : 0), static path => (IStorageFolder)new BclStorageFolder(path));

        public Task<IStorageBookmarkFile?> OpenFileBookmarkAsync(string bookmark) => Task.FromResult(BclStorageItem.Found(FerroStorage.OpenBookmark, bookmark) as IStorageBookmarkFile);
        public Task<IStorageBookmarkFolder?> OpenFolderBookmarkAsync(string bookmark) => Task.FromResult(BclStorageItem.Found(FerroStorage.OpenBookmark, bookmark) as IStorageBookmarkFolder);
        public Task<IStorageFile?> TryGetFileFromPathAsync(Uri filePath) => Task.FromResult(filePath.IsAbsoluteUri ? BclStorageItem.Found(FerroStorage.Find, filePath.LocalPath) as IStorageFile : null);
        public Task<IStorageFolder?> TryGetFolderFromPathAsync(Uri folderPath) => Task.FromResult(folderPath.IsAbsoluteUri ? BclStorageItem.Found(FerroStorage.Find, folderPath.LocalPath) as IStorageFolder : null);
        public Task<IStorageFolder?> TryGetWellKnownFolderAsync(WellKnownFolder wellKnownFolder) => Task.FromResult(BclStorageItem.Found(FerroStorage.KnownFolder, "", $"{(int)wellKnownFolder}") as IStorageFolder);

        private Task<string[]> Pick(int kind, PickerOptions options, IReadOnlyList<FilePickerFileType>? types, FilePickerFileType? suggested, string? extension, int flags)
        {
            static string List(IReadOnlyList<string>? items) => string.Join(';', items ?? []);
            var lines = (types ?? []).Select(static type => $"{type.Name}|{List(type.Patterns)}|{List(type.MimeTypes)}|{List(type.AppleUniformTypeIdentifiers)}");
            int first = suggested is null || types is null ? -1 : types.ToList().IndexOf(suggested);
            return FerroData.Texts(FerroOperation.Run(FerroImports.Pick(element(), kind, options.Title, string.Join('\n', lines), first, options.SuggestedFileName, options.SuggestedStartLocation?.TryGetLocalPath(), extension, flags)));
        }
    }
}

namespace Avalonia.Platform.Storage.FileIO
{
    /// <summary>A file or a folder: its path. What is asked of it FerroUI does, on any thread.</summary>
    internal abstract class BclStorageItem(string path) : IStorageBookmarkItem
    {
        internal string LocalPath => path;
        public string Name => Ask(FerroStorage.Name)[0];
        public Uri Path => new(Ask(FerroStorage.Address)[0], UriKind.RelativeOrAbsolute);
        public bool CanBookmark => true;

        public Task<StorageItemProperties> GetBasicPropertiesAsync()
            => Task.FromResult(Ask(FerroStorage.Properties) is [var size, var created, var modified] ? new(ulong.Parse(size), new(long.Parse(created), default), new(long.Parse(modified), default)) : new StorageItemProperties());

        public Task<string?> SaveBookmarkAsync() => Task.FromResult<string?>(Ask(FerroStorage.Bookmark)[0]);
        public Task ReleaseBookmarkAsync() => Task.CompletedTask;
        public Task<IStorageFolder?> GetParentAsync() => Task.FromResult(Find(FerroStorage.Parent) as IStorageFolder);
        public Task<IStorageItem?> MoveAsync(IStorageFolder destination) => Task.FromResult(destination?.TryGetLocalPath() is { } folder ? Find(FerroStorage.Move, folder) : null);
        public Task DeleteAsync() => Task.FromResult(Ask(FerroStorage.Delete));
        public void Dispose() { }

        private string[] Ask(FerroStorage operation, string? argument = null) => Ask(operation, path, this is BclStorageFolder, argument);
        private protected IStorageItem? Find(FerroStorage operation, string? argument = null) => Items(operation, argument).FirstOrDefault();
        private protected IStorageItem[] Items(FerroStorage operation, string? argument = null) => Array.ConvertAll(Ask(operation, argument), Of);
        internal static IStorageItem? Found(FerroStorage operation, string path, string? argument = null) => Ask(operation, path, false, argument) is [var found] ? Of(found) : null;
        private static IStorageItem Of(string found) => found[0] == (char)FerroFound.Folder ? new BclStorageFolder(found[1..]) : new BclStorageFile(found[1..]);

        private static string[] Ask(FerroStorage operation, string path, bool isFolder, string? argument)
        {
            var answers = Encoding.UTF8.GetString(FerroImports.Storage<byte>((int)operation, path, isFolder, argument)).Split('\0')[..^1];
            if (answers is not [[(char)FerroFound.Error or (char)FerroFound.Denied, .. var refused]]) return answers;
            throw answers[0][0] == (char)FerroFound.Denied ? new UnauthorizedAccessException(refused) : new IOException(refused);
        }
    }

    internal sealed class BclStorageFile(string path) : BclStorageItem(path), IStorageBookmarkFile
    {
        public Task<Stream> OpenReadAsync() => Task.FromResult<Stream>(File.OpenRead(LocalPath));
        public Task<Stream> OpenWriteAsync() => Task.FromResult<Stream>(new FileStream(LocalPath, FileMode.Create, FileAccess.Write, FileShare.Write));
    }

    internal sealed class BclStorageFolder(string path) : BclStorageItem(path), IStorageBookmarkFolder
    {
        public IAsyncEnumerable<IStorageItem> GetItemsAsync() => Items(FerroStorage.Items).ToAsyncEnumerable();
        public Task<IStorageFile?> CreateFileAsync(string name) => Task.FromResult(Find(FerroStorage.NewFile, name) as IStorageFile);
        public Task<IStorageFolder?> CreateFolderAsync(string name) => Task.FromResult(Find(FerroStorage.NewFolder, name) as IStorageFolder);
        public Task<IStorageFile?> GetFileAsync(string name) => Task.FromResult(Find(FerroStorage.File, name) as IStorageFile);
        public Task<IStorageFolder?> GetFolderAsync(string name) => Task.FromResult(Find(FerroStorage.Folder, name) as IStorageFolder);
    }
}

namespace Avalonia.Input
{
    public static partial class DragDrop
    {
        /// <summary>What .NET drags: the target in this process takes it as it is.</summary>
        internal static IDataTransfer? Dragged { get; set; }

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
