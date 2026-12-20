#nullable enable
// The messages an application shows over a window: cards in the panel of the manager's template, each closed by FerroUI.
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using Avalonia.Controls.Primitives;
using Avalonia.Threading;
using FerroUI.Avalonia.Interop;

namespace Avalonia.Controls.Notifications
{
    public partial class WindowNotificationManager
    {
        private readonly List<NotificationCard> _cards = new();
        private Panel? _items;

        public WindowNotificationManager() { }

        public WindowNotificationManager(TopLevel? host)
        {
            if (host is null) return;
            void Install()
            {
                if (Parent != null || AdornerLayer.GetAdornerLayer(host) is not { } layer) return;
                layer.Children.Add(this);
                AdornerLayer.SetAdornedElement(this, layer);
            }
            Install();
            // A window has its layers with its template.
            if (Parent is null) host.Loaded += (_, _) => Install();
        }

        private protected override void OnOwnTemplateApplied(TemplateAppliedEventArgs e)
        {
            base.OnOwnTemplateApplied(e);
            _items = e.NameScope.Find<Panel>("PART_Items");
            if (Items is { } items) foreach (var card in _cards) if (card.Parent is null) items.Children.Add(card);
        }

        /// <summary>The panel of the cards, in a template of .NET or of FerroUI.</summary>
        private unsafe Panel? Items
        {
            get
            {
                if (_items != null || FerroHandle is not (not 0 and var handle) || !FerroNative.IsAvailable) return _items;
                var name = "PART_Items"u8;
                fixed (byte* text = name) _items = Existing(FerroImports.Part(handle, text, name.Length), static () => new Panel());
                if (_items != null) ShowOwn(_items);
                return _items;
            }
        }

        public void Show(INotification content) => Show(content, content.Type, content.Expiration, content.OnClick, content.OnClose);

        public void Show(object content)
        {
            if (content is INotification notification) Show(notification);
            else Show(content, NotificationType.Information);
        }

        public void Show(object content, NotificationType type, TimeSpan? expiration = null, Action? onClick = null, Action? onClose = null, string[]? classes = null)
        {
            Dispatcher.UIThread.VerifyAccess();
            var card = new NotificationCard { Content = content, NotificationType = type };
            if (classes != null) card.Classes.AddRange(classes);
            card.NotificationClosed += (_, _) =>
            {
                onClose?.Invoke();
                _cards.Remove(card);
                _items?.Children.Remove(card);
            };
            card.PointerPressed += (_, _) => { onClick?.Invoke(); card.Close(); };
            _cards.Add(card);
            Items?.Children.Add(card);
            if (_cards.Count(known => !known.IsClosing) > MaxItems) _cards.First(known => !known.IsClosing).Close();
            if (expiration != TimeSpan.Zero) DispatcherTimer.RunOnce(card.Close, expiration ?? TimeSpan.FromSeconds(5));
        }

        public void Close(INotification notification) => Close((object)notification);

        public void Close(object content)
        {
            Dispatcher.UIThread.VerifyAccess();
            foreach (var card in _cards.Where(card => Equals(card.Content, content)).ToArray()) card.Close();
        }

        public void CloseAll()
        {
            Dispatcher.UIThread.VerifyAccess();
            foreach (var card in _cards.ToArray()) card.Close();
        }
    }
}

namespace Avalonia.Controls.Selection
{
    public static partial class SelectionModelExtensions
    {
        public static IDisposable BatchUpdate(this ISelectionModel model) => new BatchUpdateOperation(model);

        public partial struct BatchUpdateOperation
        {
            private ISelectionModel? _owner;
            public BatchUpdateOperation(ISelectionModel owner) => (_owner = owner).BeginBatchUpdate();

            public void Dispose()
            {
                _owner?.EndBatchUpdate();
                _owner = null;
            }
        }
    }
}
