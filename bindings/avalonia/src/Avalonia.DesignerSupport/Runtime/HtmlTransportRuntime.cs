using System;
using System.Runtime.CompilerServices;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using Avalonia.Remote.Protocol;
using Avalonia.Remote.Protocol.Viewport;
using FerroUI.Avalonia.Interop;

namespace Avalonia.DesignerSupport.Remote.HtmlTransport
{
    // The page, its server, the frames and the input are those of FerroUI (`managed_designer.rs`); the connection to the designer is an object of .NET.
    public unsafe class HtmlWebSocketTransport : IAvaloniaRemoteTransportConnection
    {
        private static readonly DefaultMessageTypeResolver s_classes = new();
        private readonly IAvaloniaRemoteTransportConnection _signalTransport;
        private readonly FerroOwned _ferro;
        private Action<IAvaloniaRemoteTransportConnection, object> _onMessage;
        private Action<IAvaloniaRemoteTransportConnection, Exception> _onException;

        public HtmlWebSocketTransport(IAvaloniaRemoteTransportConnection signalTransport, Uri listenUri)
        {
            if (listenUri.Scheme != "http") throw new ArgumentException("URI scheme is not HTTP.", nameof(listenUri));
            _signalTransport = signalTransport;
            // The threads of the page are there until the process ends, as those of the original.
            ulong transport;
            FerroNative.Check(FerroImports.HtmlTransport(listenUri.OriginalString, &Hear, (void*)GCHandle.ToIntPtr(GCHandle.Alloc(this)), &transport));
            _ferro = new(transport);
        }

        public event Action<IAvaloniaRemoteTransportConnection, object> OnMessage
        {
            add { if (_onMessage == null) _signalTransport.OnMessage += Forward; _onMessage += value; }
            remove { _onMessage -= value; if (_onMessage == null) _signalTransport.OnMessage -= Forward; }
        }

        public event Action<IAvaloniaRemoteTransportConnection, Exception> OnException
        {
            add { if (_onException == null) _signalTransport.OnException += Forward; _onException += value; }
            remove { _onException -= value; if (_onException == null) _signalTransport.OnException -= Forward; }
        }

        private void Forward(IAvaloniaRemoteTransportConnection signal, object message) => _onMessage?.Invoke(this, message);
        private void Forward(IAvaloniaRemoteTransportConnection signal, Exception exception) => _onException?.Invoke(this, exception);

        public void Start()
        {
            FerroNative.Check(FerroImports.HtmlTransportRun(_ferro.Handle, true));
            _signalTransport.Start();
        }

        public void Dispose() => FerroNative.Check(FerroImports.HtmlTransportRun(_ferro.Handle, false));

        public Task Send(object data)
        {
            if (data is not FrameMessage frame) return data is RequestViewportResizeMessage ? Task.CompletedTask : _signalTransport.Send(data);
            var size = stackalloc[] { frame.Width, frame.Height, frame.Stride };
            var dpi = stackalloc[] { frame.DpiX, frame.DpiY };
            fixed (byte* bytes = frame.Data) FerroNative.Check(FerroImports.HtmlTransportFrame(_ferro.Handle, frame.SequenceId, size, dpi, bytes, frame.Data.Length));
            return Task.CompletedTask;
        }

        [UnmanagedCallersOnly(CallConvs = [typeof(CallConvCdecl)])]
        private static void Hear(void* owner, byte isForDesigner, byte* type, byte* document, long length)
        {
            try
            {
                var transport = (HtmlWebSocketTransport)GCHandle.FromIntPtr((nint)owner).Target!;
                var message = Metsys.Bson.Deserializer.Deserialize(new ReadOnlySpan<byte>(document, (int)length).ToArray(), s_classes.GetByGuid(*(Guid*)type));
                if (isForDesigner != 0) transport._signalTransport.Send(message);
                else transport._onMessage?.Invoke(transport, message);
            }
            catch (Exception e) { FerroElementBridge.Failed(e); }
        }
    }
}
