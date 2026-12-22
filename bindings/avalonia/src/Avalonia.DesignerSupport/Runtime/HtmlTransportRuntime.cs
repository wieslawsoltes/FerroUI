using System;
using Avalonia.Remote.Protocol;
using FerroUI.Avalonia.Interop;

namespace Avalonia.DesignerSupport.Remote.HtmlTransport
{
    // FerroUI has the page, its server, the frames and the input (`managed_designer.rs`); the connection to the designer is an object of .NET.
    public unsafe partial class HtmlWebSocketTransport
    {
        private static readonly DefaultMessageTypeResolver s_classes = new();
        private readonly FerroOwned _ferro;

        private static void Hear(HtmlWebSocketTransport transport, bool isForDesigner, Guid* type, byte* document, int length)
        {
            var message = Metsys.Bson.Deserializer.Deserialize(new ReadOnlySpan<byte>(document, length).ToArray(), s_classes.GetByGuid(*type));
            if (isForDesigner) transport._signalTransport.Send(message);
            else transport.OnSignalTransportMessage(transport._signalTransport, message);
        }
    }
}
