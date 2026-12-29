using System;
using FerroUI.Remote.Protocol;
using FerroUI.DotNet.Interop;

namespace FerroUI.DesignerSupport.Remote.HtmlTransport
{
    // FerroUI has the page, its server, the frames and the input (`managed_designer.rs`); the connection to the designer is an object of .NET.
    public partial class HtmlWebSocketTransport
    {
        internal static readonly DefaultMessageTypeResolver s_classes = new();
        private readonly FerroOwned _ferro;

        private static void Hear(HtmlWebSocketTransport transport, bool isForDesigner, object message)
        {
            if (isForDesigner) transport._signalTransport.Send(message);
            else transport.OnSignalTransportMessage(transport._signalTransport, message);
        }
    }
}
