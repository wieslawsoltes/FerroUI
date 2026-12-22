// What the original tests of text boxes use of the internals of the packages. The clipboard of a platform and its
// manager are the original files, which are linked: here they stand for the platform of an application.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Threading.Tasks;
using Avalonia.Controls;
using Avalonia.Controls.Presenters;
using Avalonia.Controls.Primitives;
using Avalonia.Input;
using Avalonia.Input.Platform;

namespace Avalonia.Headless
{
    /// <summary>A clipboard that keeps the data it is given, and stays their owner.</summary>
    internal sealed class HeadlessClipboardImplStub : IOwnedClipboardImpl
    {
        private IAsyncDataTransfer? _data;

        public Task<IAsyncDataTransfer?> TryGetDataAsync() => Task.FromResult<IAsyncDataTransfer?>(_data is null ? null : new Lent(_data));
        public Task<bool> IsCurrentOwnerAsync() => Task.FromResult(_data is not null);

        public Task SetDataAsync(IAsyncDataTransfer dataTransfer)
        {
            _data = dataTransfer;
            return Task.CompletedTask;
        }

        public Task ClearAsync()
        {
            _data?.Dispose();
            _data = null;
            return Task.CompletedTask;
        }

        /// <summary>The data for who reads them: to dispose this leaves them to the clipboard.</summary>
        private sealed class Lent(IAsyncDataTransfer data) : IAsyncDataTransfer
        {
            public IReadOnlyList<DataFormat> Formats => data.Formats;
            public IReadOnlyList<IAsyncDataTransferItem> Items => data.Items;
            void IDisposable.Dispose() { }
        }
    }
}

namespace Avalonia.UnitTests
{
    /// <summary>The canvas of the selection handles of a text, which FerroUI makes, where it is in the window.</summary>
    internal static class SelectionHandlesCompat
    {
        extension(TextPresenter presenter)
        {
            public Canvas? TextSelectionHandleCanvas => TextSelectorLayer.GetTextSelectorLayer(presenter)?.Children.OfType<Canvas>().FirstOrDefault();
        }

        extension(Canvas canvas)
        {
            public bool ShowHandles => canvas.IsVisible;
        }
    }
}
