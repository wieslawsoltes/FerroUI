#nullable enable
namespace Avalonia.Controls
{
    public unsafe partial class NativeControlHost
    {
        /// <summary>The handle in the room of a call (<c>managed_hosts.rs</c>): the object of an application, one whose control can be destroyed, or a plain one.</summary>
        private static IPlatformHandle HandleAt(double* room)
        {
            if (default(FerroHeld).Read(in *(FerroObjectForm*)room, 0) is IPlatformHandle own) return own;
            var handle = new Platform.FerroControlHandle(((ulong*)room)[2]);
            return room[3] != 0 ? handle : new PlatformHandle(handle.Handle, handle.HandleDescriptor);
        }

        /// <summary>Puts a handle there: one of FerroUI, or one of an application, which this keeps for as long as FerroUI has it.</summary>
        private void PutHandle(double* room, IPlatformHandle handle)
        {
            var known = FerroBound.NotNull(handle) as Platform.FerroControlHandle;
            ((ulong*)room)[2] = known?.FerroHandle ?? FerroImports.HostedHandle(KeepValue(handle), handle.Handle, handle.HandleDescriptor, &DestroyCalled, handle is Platform.INativeControlHostDestroyableControlHandle);
            room[3] = known is null ? 2 : 1;
        }
    }
}
