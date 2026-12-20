#nullable enable
// The clipboard, drags, pickers and the launcher, which are those of FerroUI. An operation of FerroUI is a task here, and data
// crosses as text, files and bytes in named formats.
using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading.Tasks;
using Avalonia.Input;
using Avalonia.Input.Platform;
using Avalonia.Media.Imaging;
using Avalonia.Platform.Storage;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Platform
{
    /// <summary>The asynchronous operations of FerroUI as tasks.</summary>
    internal static class FerroOperation
    {
        private const int NotSupported = -12, Canceled = -17;
        private static readonly Dictionary<long, TaskCompletionSource<int>> s_running = new();

        /// <summary>What an operation ends with: its number and its items. Nothing for one the user cancelled or the platform does not have.</summary>
        internal static async Task<(long Value, byte[][] Items)> Run(long operation)
        {
            if (operation <= 0) return (0, []);
            var status = await Ended(operation);
            try
            {
                if (status is NotSupported or Canceled) return (0, []);
                if (status < 0) throw new InvalidOperationException(Error(operation));
                var items = new byte[Math.Max(0, FerroImports.OperationCount(operation))][];
                for (int i = 0; i < items.Length; i++) items[i] = Item(operation, i);
                return (items.Length == 0 ? FerroImports.OperationValue(operation) : 0, items);
            }
            finally
            {
                FerroImports.OperationRelease(operation);
            }
        }

        internal static async Task<string[]> Texts(long operation) => Array.ConvertAll((await Run(operation)).Items, Encoding.UTF8.GetString);

        private static unsafe Task<int> Ended(long operation)
        {
            var source = new TaskCompletionSource<int>();
            s_running[operation] = source;
            FerroImports.OperationOnComplete(operation, &OnComplete, 0);
            return source.Task;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static unsafe long OnComplete(long token, long operation, int status)
        {
            if (s_running.Remove(operation, out var source)) source.SetResult(status);
            return 0;
        }

        private static unsafe byte[] Item(long operation, int index)
        {
            byte* data;
            long length;
            return FerroImports.OperationBytes(operation, index, &data, &length) == 0 ? new ReadOnlySpan<byte>(data, (int)length).ToArray() : [];
        }

        private static unsafe string Error(long operation) => Marshal.PtrToStringUTF8((nint)FerroImports.OperationError(operation)) ?? "The platform failed.";
    }

    /// <summary>Data FerroUI holds, read as .NET asks for it, and data of .NET given to FerroUI.</summary>
    internal sealed class FerroData(IReadOnlyList<DataFormat> formats, Func<DataFormat, Task<object?>> read, IReadOnlyList<IStorageItem> files)
        : IDataTransfer, IAsyncDataTransfer
    {
        private const int Application = 1, Platform = 2, Universal = 3;
        /// <summary>The name the platform has for a picture as PNG.</summary>
        private static readonly string s_picture = OperatingSystem.IsMacOS() || OperatingSystem.IsIOS() ? "public.png" : OperatingSystem.IsWindows() ? "PNG" : "image/png";
        private Item[]? _items;

        private sealed class Item(IReadOnlyList<DataFormat> formats, Func<DataFormat, Task<object?>> read) : IDataTransferItem, IAsyncDataTransferItem
        {
            public IReadOnlyList<DataFormat> Formats => formats;
            // What a drag carries is there already: the task has ended.
            public object? TryGetRaw(DataFormat format) => formats.Contains(format) ? read(format).GetAwaiter().GetResult() : null;
            public Task<object?> TryGetRawAsync(DataFormat format) => formats.Contains(format) ? read(format) : Task.FromResult<object?>(null);
        }

        public IReadOnlyList<DataFormat> Formats => formats;
        IReadOnlyList<IDataTransferItem> IDataTransfer.Items => Items;
        IReadOnlyList<IAsyncDataTransferItem> IAsyncDataTransfer.Items => Items;
        private Item[] Items => _items ??= MakeItems();

        public void Dispose() { }

        private Item[] MakeItems()
        {
            var items = new List<Item>();
            var others = formats.Where(format => !format.Equals(DataFormat.File)).ToArray();
            if (others.Length != 0) items.Add(new Item(others, read));
            foreach (var file in files) items.Add(new Item([DataFormat.File], _ => Task.FromResult<object?>(file)));
            return items.ToArray();
        }

        /// <summary>The bytes of a format as what .NET has for it.</summary>
        private static object? ValueOf(DataFormat format, byte[]? bytes) => bytes is null ? null
            : format is DataFormat<string> ? Encoding.UTF8.GetString(bytes)
            : format is DataFormat<Bitmap> ? new Bitmap(new MemoryStream(bytes))
            : bytes;

        private static (int Kind, string Name) NameOf(DataFormat format) => format.Kind switch
        {
            DataFormatKind.Application => (Application, format.Identifier),
            DataFormatKind.Platform => (Platform, format.Identifier),
            _ => format.Equals(DataFormat.Bitmap) ? (Platform, s_picture) : (Universal, format.Identifier),
        };

        /// <summary>The formats FerroUI names, and that of a picture where it has one.</summary>
        private static List<DataFormat> FormatsOf(IEnumerable<(int Kind, string Name)> names)
        {
            var found = new List<DataFormat>();
            foreach (var (kind, name) in names)
            {
                DataFormat? format = kind switch
                {
                    Universal => name switch { "Text" => DataFormat.Text, "File" => DataFormat.File, "Bitmap" => DataFormat.Bitmap, _ => null },
                    Application => DataFormat.CreateBytesApplicationFormat(name),
                    Platform => DataFormat.CreateBytesPlatformFormat(name),
                    _ => null,
                };
                if (format != null && !found.Contains(format)) found.Add(format);
                if (name == s_picture && !found.Contains(DataFormat.Bitmap)) found.Add(DataFormat.Bitmap);
            }
            return found;
        }

        /// <summary>What a data object of FerroUI holds, as that of a drag.</summary>
        internal static unsafe FerroData Of(long data)
        {
            var formats = FormatsOf(Enumerable.Range(0, (int)Math.Max(0, FerroImports.DataFormatCount(data)))
                .Select(i => ((int)FerroImports.DataFormatKind(data, i), Text(FerroImports.DataFormat(data, i)))));
            var files = Enumerable.Range(0, (int)Math.Max(0, FerroImports.DataFileCount(data))).Select(i => StorageItem.Of(Text(FerroImports.DataFile(data, i)))).ToArray();
            return new FerroData(formats, format => Task.FromResult(ValueOf(format, Bytes(data, format))), files);
        }

        private static unsafe string Text(byte* text) => Marshal.PtrToStringUTF8((nint)text) ?? "";

        private static unsafe byte[]? Bytes(long data, DataFormat format)
        {
            var (kind, name) = NameOf(format);
            var known = Encoding.UTF8.GetBytes(name);
            byte* bytes = null;
            long length = 0;
            fixed (byte* text = known)
                return FerroImports.DataBytes(data, kind, text, known.Length, &bytes, &length) == 0 && bytes != null ? new ReadOnlySpan<byte>(bytes, (int)length).ToArray() : null;
        }

        /// <summary>What is on the clipboard of the window of an element, or null for nothing.</summary>
        internal static async Task<FerroData?> OfClipboard(ulong element)
        {
            // The clipboard says names without their kinds: those of an application have no separators of a platform.
            var names = await FerroOperation.Texts(FerroImports.ClipboardGetFormats(element));
            var formats = FormatsOf(names.Select(name => name is "Text" or "File" or "Bitmap" ? (Universal, name)
                : DataFormat.IsKnownApplicationFormat(name) ? (Application, name) : (Platform, name)));
            if (formats.Count == 0) return null;
            var files = formats.Contains(DataFormat.File) ? await FerroOperation.Texts(FerroImports.ClipboardGetFiles(element)) : [];
            return new FerroData(formats, async format => ValueOf(format, await ClipboardBytes(element, format)), Array.ConvertAll(files, StorageItem.Of));
        }

        private static async Task<byte[]?> ClipboardBytes(ulong element, DataFormat format)
            => (await FerroOperation.Run(StartClipboardBytes(element, format))).Items is [var bytes, ..] ? bytes : null;

        private static unsafe long StartClipboardBytes(ulong element, DataFormat format)
        {
            if (format.Equals(DataFormat.Text)) return FerroImports.ClipboardGetText(element);
            var (kind, name) = NameOf(format);
            var known = Encoding.UTF8.GetBytes(name);
            fixed (byte* text = known) return FerroImports.ClipboardGetBytes(element, kind, text, known.Length);
        }

        /// <summary>A data object of FerroUI with what .NET has, which only takes values of the process where they have a form outside of it.</summary>
        internal static async Task<long> Make(IAsyncDataTransfer source)
        {
            var data = FerroImports.DataNew();
            foreach (var item in source.Items)
                foreach (var format in item.Formats)
                    if (format.Kind != DataFormatKind.InProcess) Add(data, format, await item.TryGetRawAsync(format));
            return data;
        }

        internal static long Make(IDataTransfer source)
        {
            var data = FerroImports.DataNew();
            foreach (var item in source.Items)
                foreach (var format in item.Formats)
                    if (format.Kind != DataFormatKind.InProcess) Add(data, format, item.TryGetRaw(format));
            return data;
        }

        private static unsafe void Add(long data, DataFormat format, object? value)
        {
            byte[]? bytes = value switch
            {
                string text => Encoding.UTF8.GetBytes(text),
                byte[] raw => raw,
                IStorageItem file => file.TryGetLocalPath() is { } path ? Encoding.UTF8.GetBytes(path) : null,
                Bitmap picture => Encoded(picture),
                _ => null,
            };
            if (bytes is null) return;
            fixed (byte* content = bytes)
            {
                if (format.Equals(DataFormat.Text)) FerroImports.DataAddText(data, content, bytes.Length);
                else if (value is IStorageItem) FerroImports.DataAddFile(data, content, bytes.Length);
                else
                {
                    var (kind, name) = NameOf(format);
                    var known = Encoding.UTF8.GetBytes(name);
                    fixed (byte* text = known) FerroImports.DataAddBytes(data, kind, text, known.Length, content, bytes.Length);
                }
            }
        }

        private static byte[] Encoded(Bitmap picture)
        {
            using var stream = new MemoryStream();
            picture.Save(stream);
            return stream.ToArray();
        }
    }

    /// <summary>The clipboard of the window of an element.</summary>
    internal sealed class FerroClipboard(Func<ulong> element) : IClipboard
    {
        /// <summary>Says that what is on the clipboard is what this process put there last, whose number it is.</summary>
        private static readonly DataFormat<byte[]> s_mark = DataFormat.CreateBytesApplicationFormat($"ferroui.{Guid.NewGuid():N}");
        private static IAsyncDataTransfer? s_last;

        public async Task ClearAsync()
        {
            Forget();
            await FerroOperation.Run(FerroImports.ClipboardClear(element()));
        }

        // FerroUI gives the platform the data itself.
        public Task FlushAsync() => Task.CompletedTask;

        public async Task SetDataAsync(IAsyncDataTransfer? dataTransfer)
        {
            if (dataTransfer is null)
            {
                await ClearAsync();
                return;
            }
            Forget();
            s_last = dataTransfer;
            var data = await FerroData.Make(dataTransfer);
            Mark(data);
            await FerroOperation.Run(FerroImports.ClipboardSet(element(), data));
        }

        private static unsafe void Mark(long data)
        {
            var name = Encoding.UTF8.GetBytes(s_mark.Identifier);
            byte one = 1;
            fixed (byte* text = name) FerroImports.DataAddBytes(data, 1, text, name.Length, &one, 1);
        }

        private static void Forget()
        {
            var last = s_last;
            s_last = null;
            last?.Dispose();
        }

        public async Task<IAsyncDataTransfer?> TryGetDataAsync() => await FerroData.OfClipboard(element());

        public async Task<IAsyncDataTransfer?> TryGetInProcessDataAsync()
            => s_last != null && await FerroData.OfClipboard(element()) is { } data && data.Formats.Contains(s_mark) ? s_last : null;
    }

    /// <summary>The launcher of the window of an element.</summary>
    internal sealed class FerroLauncher(Func<ulong> element) : ILauncher
    {
        public Task<bool> LaunchUriAsync(Uri uri)
        {
            ArgumentNullException.ThrowIfNull(uri);
            return uri.IsAbsoluteUri ? Launch(uri.AbsoluteUri, file: false) : Task.FromResult(false);
        }

        public Task<bool> LaunchFileAsync(IStorageItem storageItem)
        {
            ArgumentNullException.ThrowIfNull(storageItem);
            return storageItem.TryGetLocalPath() is { } path ? Launch(path, file: true) : Task.FromResult(false);
        }

        private async Task<bool> Launch(string what, bool file) => (await FerroOperation.Run(Start(Encoding.UTF8.GetBytes(what), file))).Value != 0;

        private unsafe long Start(byte[] what, bool file)
        {
            fixed (byte* text = what) return file ? FerroImports.LaunchFile(element(), text, what.Length) : FerroImports.LaunchUri(element(), text, what.Length);
        }
    }

    /// <summary>The pickers of the window of an element.</summary>
    internal sealed class FerroStorageProvider(Func<ulong> element) : IStorageProvider
    {
        private const int Open = 0, Save = 1, Folder = 2;

        public bool CanOpen => FerroImports.CanPick(element(), Open);
        public bool CanSave => FerroImports.CanPick(element(), Save);
        public bool CanPickFolder => FerroImports.CanPick(element(), Folder);

        public async Task<IReadOnlyList<IStorageFile>> OpenFilePickerAsync(FilePickerOpenOptions options)
            => Array.ConvertAll(await FerroOperation.Texts(Pick(Open, options, options.FileTypeFilter, options.SuggestedFileType, null, options.AllowMultiple ? 1 : 0)), path => (IStorageFile)new StorageFile(path));

        public async Task<OpenFilePickerResult> OpenFilePickerWithResultAsync(FilePickerOpenOptions options)
            => new() { Files = await OpenFilePickerAsync(options) };

        public async Task<IStorageFile?> SaveFilePickerAsync(FilePickerSaveOptions options)
        {
            int flags = options.ShowOverwritePrompt is { } prompt ? 2 | (prompt ? 4 : 0) : 0;
            return await FerroOperation.Texts(Pick(Save, options, options.FileTypeChoices, options.SuggestedFileType, options.DefaultExtension, flags)) is [var path, ..] ? new StorageFile(path) : null;
        }

        public async Task<SaveFilePickerResult> SaveFilePickerWithResultAsync(FilePickerSaveOptions options)
            => new() { File = await SaveFilePickerAsync(options) };

        public async Task<IReadOnlyList<IStorageFolder>> OpenFolderPickerAsync(FolderPickerOpenOptions options)
            => Array.ConvertAll(await FerroOperation.Texts(Pick(Folder, options, null, null, null, options.AllowMultiple ? 1 : 0)), path => (IStorageFolder)new StorageFolder(path));

        private unsafe long Pick(int kind, PickerOptions options, IReadOnlyList<FilePickerFileType>? types, FilePickerFileType? suggested, string? extension, int flags)
        {
            var lines = new StringBuilder();
            foreach (var type in types ?? [])
                lines.Append(type.Name).Append('|').AppendJoin(';', type.Patterns ?? []).Append('|').AppendJoin(';', type.MimeTypes ?? [])
                    .Append('|').AppendJoin(';', type.AppleUniformTypeIdentifiers ?? []).Append('\n');
            int first = suggested is null || types is null ? -1 : types.ToList().IndexOf(suggested);
            byte[] title = Bytes(options.Title), filter = Bytes(lines.ToString()), name = Bytes(options.SuggestedFileName),
                folder = Bytes(options.SuggestedStartLocation?.TryGetLocalPath()), suffix = Bytes(extension);
            fixed (byte* t = title, f = filter, n = name, d = folder, e = suffix)
                return FerroImports.Pick(element(), kind, t, title.Length, f, filter.Length, first, n, name.Length, d, folder.Length, e, suffix.Length, flags);
        }

        private static byte[] Bytes(string? text) => Encoding.UTF8.GetBytes(text ?? "");

        public Task<IStorageBookmarkFile?> OpenFileBookmarkAsync(string bookmark)
            => Task.FromResult<IStorageBookmarkFile?>(StorageItem.PathOf(bookmark) is { } path && File.Exists(path) ? new StorageFile(path) : null);

        public Task<IStorageBookmarkFolder?> OpenFolderBookmarkAsync(string bookmark)
            => Task.FromResult<IStorageBookmarkFolder?>(StorageItem.PathOf(bookmark) is { } path && Directory.Exists(path) ? new StorageFolder(path) : null);

        public Task<IStorageFile?> TryGetFileFromPathAsync(Uri filePath)
            => Task.FromResult<IStorageFile?>(filePath is { IsAbsoluteUri: true, IsFile: true } && File.Exists(filePath.LocalPath) ? new StorageFile(filePath.LocalPath) : null);

        public Task<IStorageFolder?> TryGetFolderFromPathAsync(Uri folderPath)
            => Task.FromResult<IStorageFolder?>(folderPath is { IsAbsoluteUri: true, IsFile: true } && Directory.Exists(folderPath.LocalPath) ? new StorageFolder(folderPath.LocalPath) : null);

        public Task<IStorageFolder?> TryGetWellKnownFolderAsync(WellKnownFolder wellKnownFolder)
        {
            var path = wellKnownFolder switch
            {
                WellKnownFolder.Desktop => Environment.GetFolderPath(Environment.SpecialFolder.Desktop),
                WellKnownFolder.Documents => Environment.GetFolderPath(Environment.SpecialFolder.MyDocuments),
                WellKnownFolder.Downloads => Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.UserProfile), "Downloads"),
                WellKnownFolder.Music => Environment.GetFolderPath(Environment.SpecialFolder.MyMusic),
                WellKnownFolder.Pictures => Environment.GetFolderPath(Environment.SpecialFolder.MyPictures),
                WellKnownFolder.Videos => Environment.GetFolderPath(Environment.SpecialFolder.MyVideos),
                _ => throw new ArgumentOutOfRangeException(nameof(wellKnownFolder), wellKnownFolder, null),
            };
            return Task.FromResult<IStorageFolder?>(Directory.Exists(path) ? new StorageFolder(path) : null);
        }
    }

    /// <summary>A file or a folder by its path.</summary>
    internal abstract class StorageItem(FileSystemInfo info) : IStorageBookmarkItem
    {
        private const string BookmarkStart = "ferroui.file.";

        public FileSystemInfo Info { get; private set; } = info;
        public string Name => Info.Name;
        public bool CanBookmark => true;
        public Uri Path => new UriBuilder(Uri.UriSchemeFile, string.Empty) { Path = Info.FullName.Replace("%", "%25") }.Uri;

        internal static IStorageItem Of(string path) => Directory.Exists(path) ? new StorageFolder(path) : new StorageFile(path);
        internal static string? PathOf(string bookmark) => bookmark.StartsWith(BookmarkStart, StringComparison.Ordinal)
            ? Encoding.UTF8.GetString(Convert.FromBase64String(bookmark[BookmarkStart.Length..])) : null;

        public Task<string?> SaveBookmarkAsync() => Task.FromResult<string?>(BookmarkStart + Convert.ToBase64String(Encoding.UTF8.GetBytes(Info.FullName)));
        public Task ReleaseBookmarkAsync() => Task.CompletedTask;

        public Task DeleteAsync()
        {
            if (Info is DirectoryInfo folder) folder.Delete(recursive: true);
            else Info.Delete();
            return Task.CompletedTask;
        }

        public Task<StorageItemProperties> GetBasicPropertiesAsync()
        {
            Info.Refresh();
            return Task.FromResult(Info.Exists ? new StorageItemProperties(Info is FileInfo file ? (ulong)file.Length : 0, Info.CreationTimeUtc, Info.LastAccessTimeUtc) : new StorageItemProperties());
        }

        public Task<IStorageFolder?> GetParentAsync()
            => Task.FromResult<IStorageFolder?>(((Info as FileInfo)?.Directory ?? (Info as DirectoryInfo)?.Parent) is { } parent ? new StorageFolder(parent.FullName) : null);

        public Task<IStorageItem?> MoveAsync(IStorageFolder destination)
        {
            if (destination.TryGetLocalPath() is not { } folder) return Task.FromResult<IStorageItem?>(null);
            var target = System.IO.Path.Combine(folder, Info.Name);
            if (Info is DirectoryInfo moved) moved.MoveTo(target);
            else ((FileInfo)Info).MoveTo(target);
            return Task.FromResult<IStorageItem?>(Of(target));
        }

        public void Dispose() { }
        public override string ToString() => Info.FullName;
    }

    internal sealed class StorageFile(string path) : StorageItem(new FileInfo(path)), IStorageBookmarkFile
    {
        public Task<Stream> OpenReadAsync() => Task.FromResult<Stream>(((FileInfo)Info).OpenRead());
        public Task<Stream> OpenWriteAsync() => Task.FromResult<Stream>(new FileStream(Info.FullName, FileMode.Create, FileAccess.Write, FileShare.Write));
    }

    internal sealed class StorageFolder(string path) : StorageItem(new DirectoryInfo(path)), IStorageBookmarkFolder
    {
        private string At(string name) => System.IO.Path.Combine(Info.FullName, name);

        public async Task<IStorageFile?> CreateFileAsync(string name)
        {
            await using (File.Create(At(name))) { }
            return new StorageFile(At(name));
        }

        public Task<IStorageFolder?> CreateFolderAsync(string name)
        {
            Directory.CreateDirectory(At(name));
            return Task.FromResult<IStorageFolder?>(new StorageFolder(At(name)));
        }

        public Task<IStorageFile?> GetFileAsync(string name) => Task.FromResult<IStorageFile?>(File.Exists(At(name)) ? new StorageFile(At(name)) : null);
        public Task<IStorageFolder?> GetFolderAsync(string name) => Task.FromResult<IStorageFolder?>(Directory.Exists(At(name)) ? new StorageFolder(At(name)) : null);

        public async IAsyncEnumerable<IStorageItem> GetItemsAsync()
        {
            await Task.CompletedTask;
            foreach (var item in ((DirectoryInfo)Info).EnumerateFileSystemInfos()) yield return Of(item.FullName);
        }
    }
}

namespace Avalonia.Platform.Storage
{
    public static partial class StorageProviderExtensions
    {
        public static Task<IStorageFile?> TryGetFileFromPathAsync(this IStorageProvider provider, string filePath)
            => UriOf(filePath) is { } uri ? provider.TryGetFileFromPathAsync(uri) : Task.FromResult<IStorageFile?>(null);

        public static Task<IStorageFolder?> TryGetFolderFromPathAsync(this IStorageProvider provider, string folderPath)
            => UriOf(folderPath) is { } uri ? provider.TryGetFolderFromPathAsync(uri) : Task.FromResult<IStorageFolder?>(null);

        public static string? TryGetLocalPath(this IStorageItem item) => item switch
        {
            StorageItem known => known.Info.FullName,
            { Path: { IsAbsoluteUri: true, IsFile: true } path } => path.LocalPath,
            _ => null,
        };

        private static Uri? UriOf(string path) => Uri.TryCreate(path, UriKind.Absolute, out var uri) ? uri
            : string.IsNullOrEmpty(path) ? null : new Uri(Path.GetFullPath(path));
    }
}

namespace Avalonia.Input.Platform
{
    public static partial class ClipboardExtensions
    {
        public static async Task<IReadOnlyList<DataFormat>> GetDataFormatsAsync(this IClipboard clipboard)
        {
            using var data = await clipboard.TryGetDataAsync();
            return data?.Formats ?? [];
        }

        public static async Task<T?> TryGetValueAsync<T>(this IClipboard clipboard, DataFormat<T> format) where T : class
        {
            using var data = await clipboard.TryGetDataAsync();
            return data is null ? null : await data.TryGetValueAsync(format);
        }

        public static async Task<T[]?> TryGetValuesAsync<T>(this IClipboard clipboard, DataFormat<T> format) where T : class
        {
            using var data = await clipboard.TryGetDataAsync();
            return data is null ? null : await data.TryGetValuesAsync(format);
        }

        public static Task SetValueAsync<T>(this IClipboard clipboard, DataFormat<T> format, T? value) where T : class
            => clipboard.SetValuesAsync(format, value is null ? null : [value]);

        public static Task SetValuesAsync<T>(this IClipboard clipboard, DataFormat<T> format, IEnumerable<T>? values) where T : class
        {
            var data = new DataTransfer();
            foreach (var value in values ?? []) data.Add(DataTransferItem.Create(format, value));
            return data.Items.Count == 0 ? clipboard.ClearAsync() : clipboard.SetDataAsync(data);
        }

        public static Task<string?> TryGetTextAsync(this IClipboard clipboard) => clipboard.TryGetValueAsync(DataFormat.Text);
        public static Task<IStorageItem?> TryGetFileAsync(this IClipboard clipboard) => clipboard.TryGetValueAsync(DataFormat.File);
        public static Task<IStorageItem[]?> TryGetFilesAsync(this IClipboard clipboard) => clipboard.TryGetValuesAsync(DataFormat.File);
        public static Task<Bitmap?> TryGetBitmapAsync(this IClipboard clipboard) => clipboard.TryGetValueAsync(DataFormat.Bitmap);
        public static Task SetTextAsync(this IClipboard clipboard, string? text) => clipboard.SetValueAsync(DataFormat.Text, text);
        public static Task SetFileAsync(this IClipboard clipboard, IStorageItem? file) => clipboard.SetValueAsync(DataFormat.File, file);
        public static Task SetFilesAsync(this IClipboard clipboard, IEnumerable<IStorageItem>? files) => clipboard.SetValuesAsync(DataFormat.File, files);
        public static Task SetBitmapAsync(this IClipboard clipboard, Bitmap? bitmap) => clipboard.SetValueAsync(DataFormat.Bitmap, bitmap);
    }
}

namespace Avalonia.Input
{
    public static partial class AsyncDataTransferExtensions
    {
        public static bool Contains(this IAsyncDataTransfer dataTransfer, DataFormat format) => dataTransfer.Formats.Contains(format);
        public static IEnumerable<IAsyncDataTransferItem> GetItems(this IAsyncDataTransfer dataTransfer, DataFormat format) => dataTransfer.Items.Where(item => item.Contains(format));

        public static async Task<T?> TryGetValueAsync<T>(this IAsyncDataTransfer dataTransfer, DataFormat<T> format) where T : class
            => dataTransfer.GetItems(format).FirstOrDefault() is { } item ? await item.TryGetValueAsync(format) : null;

        public static async Task<T[]?> TryGetValuesAsync<T>(this IAsyncDataTransfer dataTransfer, DataFormat<T> format) where T : class
        {
            List<T>? values = null;
            foreach (var item in dataTransfer.GetItems(format))
                if (await item.TryGetValueAsync(format) is { } value) (values ??= []).Add(value);
            return values?.ToArray();
        }

        public static Task<string?> TryGetTextAsync(this IAsyncDataTransfer dataTransfer) => dataTransfer.TryGetValueAsync(DataFormat.Text);
        public static Task<Bitmap?> TryGetBitmapAsync(this IAsyncDataTransfer dataTransfer) => dataTransfer.TryGetValueAsync(DataFormat.Bitmap);
        public static Task<IStorageItem?> TryGetFileAsync(this IAsyncDataTransfer dataTransfer) => dataTransfer.TryGetValueAsync(DataFormat.File);
        public static Task<IStorageItem[]?> TryGetFilesAsync(this IAsyncDataTransfer dataTransfer) => dataTransfer.TryGetValuesAsync(DataFormat.File);
    }

    public static partial class AsyncDataTransferItemExtensions
    {
        public static bool Contains(this IAsyncDataTransferItem dataTransferItem, DataFormat format) => dataTransferItem.Formats.Contains(format);
        public static async Task<T?> TryGetValueAsync<T>(this IAsyncDataTransferItem dataTransferItem, DataFormat<T> format) where T : class
            => await dataTransferItem.TryGetRawAsync(format) as T;
        public static Task<string?> TryGetTextAsync(this IAsyncDataTransferItem dataTransferItem) => dataTransferItem.TryGetValueAsync(DataFormat.Text);
        public static Task<Bitmap?> TryGetBitmapAsync(this IAsyncDataTransferItem dataTransferItem) => dataTransferItem.TryGetValueAsync(DataFormat.Bitmap);
        public static Task<IStorageItem?> TryGetFileAsync(this IAsyncDataTransferItem dataTransferItem) => dataTransferItem.TryGetValueAsync(DataFormat.File);
    }

    public partial class DragEventArgs
    {
        private readonly Interactivity.Interactive? _target;
        private readonly Point _location;

        public DragEventArgs(Interactivity.RoutedEvent<DragEventArgs> routedEvent, IDataTransfer dataTransfer, Interactivity.Interactive target, Point targetLocation, KeyModifiers keyModifiers)
            : base(routedEvent)
            => (DataTransfer, _target, _location, KeyModifiers) = (dataTransfer, target, targetLocation, keyModifiers);

        public Point GetPosition(Visual relativeTo) => _target is null ? default : _target.TranslatePoint(_location, relativeTo) ?? default;
    }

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
            var before = Dragged;
            Dragged = dataTransfer;
            try
            {
                return (DragDropEffects)(await Avalonia.Platform.FerroOperation.Run(InputElement.StartDrag(triggerEvent, Avalonia.Platform.FerroData.Make(dataTransfer), allowedEffects))).Value;
            }
            finally
            {
                Dragged = before;
                dataTransfer.Dispose();
            }
        }
    }

    public partial class InputElement
    {
        /// <summary>The press a drag begins with, as FerroUI has it, whether its event is still being routed or not.</summary>
        internal static unsafe long StartDrag(PointerPressedEventArgs e, long data, DragDropEffects effects)
        {
            var input = new FerroInputEvent { Kind = (int)FerroInput.PointerPressed, Count = e.ClickCount };
            var root = Fill(ref input, e);
            return (e.Source as Visual ?? root) is { } element ? FerroImports.Drag(element.FerroHandle, &input, root?.FerroHandle ?? 0, data, (int)effects) : 0;
        }
    }
}
