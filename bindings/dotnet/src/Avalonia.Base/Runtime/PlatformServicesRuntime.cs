#nullable enable
// What the services of a window (`services` in `bind.json`) are asked with, files and folders, and the data of the clipboard and of drags.
using System.Runtime.ExceptionServices;
using Avalonia.Platform.Storage;

namespace Avalonia.Platform.Storage
{
    /// <summary>What FerroUI answered: a number, and texts or the bytes of a value.</summary>
    internal readonly record struct FerroAnswer(long Value, byte[] Bytes)
    {
        internal string[] Texts => Encoding.UTF8.GetString(Bytes).Split('\0')[..^1];
        internal IStorageItem? Item => Texts is [var found, ..] ? Found(found) : null;
        internal IReadOnlyList<T> All<T>() => Array.ConvertAll(Texts, static found => (T)Found(found));
        internal T? One<T>(IReadOnlyList<T>? among) where T : class => Value > 0 ? among?[(int)Value - 1] : null;
        internal static IStorageItem Found(string found) => FerroFiles.Find(found[0] == (char)FerroFound.Folder ? FerroStorage.Folder : FerroStorage.File, found[1..])!;
    }

    /// <summary>Waits for what an application or FerroUI gives.</summary>
    internal static class FerroGiven
    {
        internal static async void Read(Input.IAsyncDataTransferItem of, int format, long question)
        {
            try
            {
                var value = await of.TryGetRawAsync(of.Formats[format]);
                var path = (value as IStorageItem)?.TryGetLocalPath();
                Input.FerroData.Answer(question, value is byte[] ? FerroGives.Bytes : value is string ? FerroGives.Text : path != null ? FerroGives.File : value is Media.Imaging.Bitmap ? FerroGives.Picture : FerroGives.Nothing, (value as Media.Imaging.Bitmap)?.FerroHandle ?? 0, value as byte[] ?? Encoding.UTF8.GetBytes(value as string ?? path ?? ""));
            }
            catch (Exception e) { Input.FerroData.Answer(question, e); }
        }

        /// <summary>Has the clipboard of an application do what FerroUI asks.</summary>
        internal static async void Ask(Input.Platform.IClipboard of, FerroAsks asked, Input.IAsyncDataTransfer? data, long question)
        {
            try
            {
                await (asked switch { FerroAsks.Clear => of.ClearAsync(), FerroAsks.SetData => of.SetDataAsync(data), FerroAsks.Flush => of.FlushAsync(), _ => Task.CompletedTask });
                Input.FerroData.Answer(question, asked == FerroAsks.TryGetData ? await of.TryGetDataAsync() : asked == FerroAsks.TryGetInProcessData ? await of.TryGetInProcessDataAsync() : null);
            }
            catch (Exception e) { Input.FerroData.Answer(question, e); }
        }
    }

    /// <summary>Asks FerroUI: of a window, or of data by its number.</summary>
    internal abstract unsafe class FerroAsked(Func<ulong> of)
    {
        /// <summary>Added to what is asked, for the primary selection (<see cref="FerroAsks.OfPrimarySelection"/>).</summary>
        internal int Among { private get; init; }

        /// <summary>The answer to a question once it is read, and the number of the question for FerroUI (<see cref="OnEnded"/>).</summary>
        internal static (Task<T> Answer, long Token) Question<T>(Func<FerroAnswer, T> read)
        {
            var source = new TaskCompletionSource<T>();
            return (source.Task, GCHandle.ToIntPtr(GCHandle.Alloc((Action<FerroAnswer, Exception?>)Ended)));

            void Ended(FerroAnswer answer, Exception? error)
            {
                try { if (error is null) source.SetResult(read(answer)); }
                catch (Exception e) { error = e; }
                if (error != null) source.TrySetException(error);
            }
        }

        private protected Task<T> Ask<T>(FerroAsks asked, Func<FerroAnswer, T> read, ReadOnlySpan<string?> given)
        {
            var (answer, token) = Question(read);
            FerroImports.Ask((int)asked + Among, of(), Texts(given), &OnEnded, token);
            return answer;
        }

        /// <summary>The answer to a question FerroUI knows at once.</summary>
        private protected T Now<T>(FerroAsks asked, Func<FerroAnswer, T> read, ReadOnlySpan<string?> given) => Ask(asked, read, given).GetAwaiter().GetResult();

        internal static string Texts(ReadOnlySpan<string?> given) => string.Join('\0', given.ToArray().Select(static text => text ?? "\u0001"));
        internal static IEnumerable<string?> List<T>(IReadOnlyList<T>? items, Func<T, string?[]> texts) => items is null ? [null] : items.SelectMany(texts).Prepend($"{items.Count}");
        internal static string PlaceOf<T>(IReadOnlyList<T>? items, T? one) => $"{(one is null || items is null ? -1 : items.ToList().IndexOf(one))}";

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        internal static void OnEnded(long token, int status, long value, byte* bytes, long length)
        {
            var handle = GCHandle.FromIntPtr((nint)token);
            var ended = (Action<FerroAnswer, Exception?>)handle.Target!;
            var given = new ReadOnlySpan<byte>(bytes, (int)length).ToArray();
            handle.Free();
            ended(new(value, given), status == 0 ? null : FerroNative.Failure(status, Encoding.UTF8.GetString(given)));
        }
    }

    /// <summary>The files and folders FerroUI finds (`managed_storage.rs`). What they do is bound, but for the streams, which are those of .NET.</summary>
    internal static class FerroFiles
    {
        internal static IStorageItem? Of(ulong item) => item == 0 ? null : FerroImports.StorageIsFolder(item) ? new FerroStorageFolder(item) : new FerroStorageFile(item);

        internal static IStorageItem? Find(FerroStorage by, string? path) => Of(FerroImports.StorageFind((int)by, path));

        internal static string PathOf(IFerroOwned item)
        {
            var path = FerroImports.StorageFullName<byte>(item.FerroHandle);
            GC.KeepAlive(item);
            return Encoding.UTF8.GetString(path);
        }
    }

    internal partial class FerroStorageFile
    {
        public Task<Stream> OpenReadAsync() => Task.FromResult<Stream>(File.OpenRead(FerroFiles.PathOf(this)));
        public Task<Stream> OpenWriteAsync() => Task.FromResult<Stream>(new FileStream(FerroFiles.PathOf(this), FileMode.Create, FileAccess.Write, FileShare.Write));
    }
}

namespace Avalonia.Input
{
    /// <summary>Data FerroUI has, by its number: the formats are here, and a value crosses when somebody reads it. Data of an application is its object,
    /// which FerroUI asks in turn.</summary>
    internal sealed unsafe partial class FerroData(FerroAnswer answer) : FerroAsked(() => (ulong)answer.Value), IAsyncDataTransfer
    {
        private sealed class Item(FerroData data, int at, string[] formats) : IAsyncDataTransferItem
        {
            public IReadOnlyList<DataFormat> Formats => field ??= Array.ConvertAll(formats, FormatOf);
            public Task<object?> TryGetRawAsync(DataFormat format) => Formats.Contains(format) ? data.Ask(FerroAsks.TryGetRaw, answer => ValueOf(answer, format), [$"{at}", NameOf(format)]) : Task.FromResult<object?>(null);
        }

        public IReadOnlyList<IAsyncDataTransferItem> Items => field ??= [.. answer.Texts.Select((formats, at) => new Item(this, at, formats.Split('\n', StringSplitOptions.RemoveEmptyEntries)))];
        public IReadOnlyList<DataFormat> Formats => field ??= [.. Items.SelectMany(static item => item.Formats).Distinct()];
        public void Dispose() => Now(FerroAsks.Dispose, static _ => true, []);

        internal static IAsyncDataTransfer? Of(FerroAnswer answer) => answer.Value == 0 ? null : answer.Value < 0 ? Async(OwnOf(answer.Value)) : new FerroData(answer);
        internal static IDataTransfer Dragged(long data) => data < 0 ? (IDataTransfer)OwnOf(data) : new AsyncToSyncDataTransfer(new FerroData(new FerroData(new(data, [])).Now(FerroAsks.Dragged, static answer => answer, [])));

        private static object OwnOf(long data) => GCHandle.FromIntPtr((nint)(-data)).Target!;
        private static IAsyncDataTransfer Async(object data) => data as IAsyncDataTransfer ?? new SyncToAsyncDataTransfer((IDataTransfer)data);

        private static string NameOf(DataFormat format) => $"{(int)format.Kind + (format is DataFormat<string> && format.Kind < DataFormatKind.Universal ? 4 : 0)}{format.Identifier}";
        private static DataFormat FormatOf(string known) => (known[0], known[1..]) switch
        {
            ('0', var name) => DataFormat.CreateBytesApplicationFormat(name),
            ('1', var name) => DataFormat.CreateBytesPlatformFormat(name),
            (_, "Text") => DataFormat.Text,
            (_, "File") => DataFormat.File,
            _ => DataFormat.Bitmap,
        };

        private static object? ValueOf(FerroAnswer answer, DataFormat format) => answer.Value == 0 ? null : format switch
        {
            DataFormat<string> => Encoding.UTF8.GetString(answer.Bytes),
            DataFormat<IStorageItem> => FerroAnswer.Found(Encoding.UTF8.GetString(answer.Bytes)),
            DataFormat<Bitmap> => new Bitmap(new MemoryStream(answer.Bytes)),
            _ => answer.Bytes,
        };

        /// <summary>The object of an application for FerroUI, which has it until nobody needs it any more, with the formats of its items.</summary>
        internal static string Given(object data)
            => string.Join('\u0002', Async(data).Items.Select(static item => string.Join('\n', item.Formats.Select(NameOf))).Prepend($"{GCHandle.ToIntPtr(GCHandle.Alloc(data))}"));

        private long Number => answer.Value;

        private static void Read(object data, int item, int format, long question) => FerroGiven.Read(Async(data).Items[item], format, question);

        internal static void Answer(long question, FerroGives gives, ulong of, byte[] bytes) => FerroImports.DataAnswer(question, (int)gives, of, bytes);

        internal static void Answer(long question, IAsyncDataTransfer? data)
        {
            if (data is FerroData own) Answer(question, FerroGives.OwnData, (ulong)own.Number, []);
            else Answer(question, data is null ? FerroGives.Nothing : FerroGives.Data, 0, data is null ? [] : Encoding.UTF8.GetBytes(Given(data)));
        }

        /// <summary>Answers with a failure. FerroUI keeps an exception no clipboard is known for, and has it raised when no control handles it.</summary>
        internal static void Answer(long question, Exception e)
        {
            var why = e switch { TimeoutException => FerroGives.Timeout, OperationCanceledException => FerroGives.Canceled, UnauthorizedAccessException => FerroGives.AccessDenied, COMException => FerroGives.PlatformFailure, _ => FerroGives.Failure };
            Answer(question, why, why == FerroGives.Failure ? (ulong)GCHandle.ToIntPtr(GCHandle.Alloc(e)) : 0, Encoding.UTF8.GetBytes(e.Message));
        }

        /// <summary>Raises an exception as a method without a task does: in the context FerroUI is called in.</summary>
        private static void Raise(Exception e) => (SynchronizationContext.Current ?? new()).Post(static thrown => ((ExceptionDispatchInfo)thrown!).Throw(), ExceptionDispatchInfo.Capture(e));

        /// <summary>Starts a drag with the press as FerroUI has it, whether its event is still being routed or not.</summary>
        internal static Task<DragDropEffects> Drag(PointerPressedEventArgs e, IDataTransfer data, DragDropEffects effects)
        {
            var (input, root) = (new FerroInputEvent { Kind = (int)FerroInput.PointerPressed }, (Visual?)null);
            Interactivity.InputArguments.Of(typeof(PointerPressedEventArgs))!.Read(e, ref input, ref root);
            var (answer, token) = Question(static ended => (DragDropEffects)ended.Value);
            FerroImports.Drag((e.Source as Visual ?? root)?.FerroHandle ?? 0, &input, root?.FerroHandle ?? 0, Given(data), (int)effects, &OnEnded, token);
            return answer;
        }
    }

    public static partial class DragDrop
    {
        public static Task<DragDropEffects> DoDragDropAsync(PointerPressedEventArgs triggerEvent, IDataTransfer dataTransfer, DragDropEffects allowedEffects)
            => FerroData.Drag(FerroBound.NotNull(triggerEvent), FerroBound.NotNull(dataTransfer), allowedEffects);
    }
}

namespace Avalonia.Logging
{
    /// <summary>What FerroUI logs, for the sink of the application (<c>managed_log.rs</c>).</summary>
    internal static partial class NativeLog
    {
        /// <summary>FerroUI gives its events to the sink from now on, and asks only for those it may take.</summary>
        internal static void Follow(ILogSink? sink)
        {
            if (FerroNative.IsAvailable) FerroImports.LogFollow(sink is null ? -1 : (int)((sink as StringLogSink)?._level ?? LogEventLevel.Verbose));
        }

        private static bool Takes(LogEventLevel level, string area) => Logger.IsEnabled(level, area);

        private static void Log(LogEventLevel level, string area, AvaloniaObject? source, string template, string? values)
        {
            if (values is null) Logger.Sink?.Log(level, area, source, template);
            else Logger.Sink?.Log(level, area, source, template, values.Split('\0'));
        }
    }
}
