using System;
using System.Collections.Concurrent;
using System.Net;
using System.Net.Http;
using System.Net.Sockets;
using System.Threading.Tasks;
using Avalonia.DesignerSupport.Remote.HtmlTransport;
using Avalonia.Remote.Protocol;
using Avalonia.Remote.Protocol.Designer;
using Avalonia.Remote.Protocol.Viewport;

namespace FerroUI.Avalonia.Tests;

/// <summary>The page of the previewer, which FerroUI serves, between two connections of .NET.</summary>
internal static partial class Program
{
    /// <summary>A connection to a designer that keeps what it is given.</summary>
    private sealed class DesignerConnection : IAvaloniaRemoteTransportConnection
    {
        public readonly ConcurrentQueue<object> Sent = new();
        public int Starts;
        public event Action<IAvaloniaRemoteTransportConnection, object>? OnMessage;
        public event Action<IAvaloniaRemoteTransportConnection, Exception>? OnException;
        public bool IsHeard => OnMessage != null || OnException != null;
        public Task Send(object data) { Sent.Enqueue(data); return Task.CompletedTask; }
        public void Start() => Starts++;
        public void Dispose() { }
        public void Say(object message) => OnMessage?.Invoke(this, message);
        public void Fail(Exception error) => OnException?.Invoke(this, error);
    }

    private static void TestPreviewer()
    {
        using var free = new TcpListener(IPAddress.Loopback, 0);
        free.Start();
        var address = $"http://127.0.0.1:{((IPEndPoint)free.LocalEndpoint).Port}/";
        free.Stop();
        var designer = new DesignerConnection();
        object? heard = null, sender = null;
        Exception? failed = null;
        void Hear(IAvaloniaRemoteTransportConnection from, object message) => (sender, heard) = (from, message);
        void Fail(IAvaloniaRemoteTransportConnection from, Exception error) => (sender, failed) = (from, error);

        using var transport = new HtmlWebSocketTransport(designer, new Uri(address));
        Assert(designer.Sent.TryDequeue(out var started) && (started as HtmlTransportStartedMessage)?.Uri == address, $"The designer knows the address of the page, got {started}");
        transport.OnMessage += Hear;
        transport.OnException += Fail;
        transport.Start();
        Assert(sender == transport && heard is ClientSupportedPixelFormatsMessage { Formats: [PixelFormat.Rgba8888] } && designer.Starts == 1, $"The application knows what the page takes, got {heard}");

        // What the designer says comes from the transport, and what is not for the page goes to the designer.
        var (xaml, result, error) = (new UpdateXamlMessage { Xaml = "<Border />" }, new UpdateXamlResultMessage(), new InvalidOperationException());
        designer.Say(xaml);
        designer.Fail(error);
        Assert(sender == transport && heard == xaml && failed == error, $"The transport hands on what the designer says, got {heard}, {failed}");
        Wait(transport.Send(result));
        Wait(transport.Send(new FrameMessage { SequenceId = 1, Format = PixelFormat.Rgba8888, Width = 1, Height = 1, Stride = 4, DpiX = 96, DpiY = 96, Data = [1, 2, 3, 4] }));
        Assert(designer.Sent.TryDequeue(out var sent) && sent == result && designer.Sent.IsEmpty, $"A frame is for the page, other messages are for the designer, got {sent}");
        using (var client = new HttpClient())
            Assert(Wait(client.GetStringAsync(address)).Contains("<html", StringComparison.OrdinalIgnoreCase), "The page is there");

        transport.OnMessage -= Hear;
        transport.OnException -= Fail;
        Assert(!designer.IsHeard, "Nobody hears the designer any more");
    }
}
