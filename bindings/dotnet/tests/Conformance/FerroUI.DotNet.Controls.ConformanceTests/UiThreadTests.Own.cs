using System;
using System.Threading.Tasks;
using Avalonia.Controls.UnitTests.Primitives;
using Avalonia.Threading;
using Xunit;

namespace Avalonia.Controls.UnitTests;

/// <summary>FerroUI has one UI thread: a test that starts an application on another thread fails at once and changes nothing, so the
/// tests after it run as they would without it.</summary>
public sealed class UiThreadTests
{
    [Fact]
    public async Task A_Test_On_Another_Thread_Leaves_Nothing_Behind()
    {
        var thread = Dispatcher.UIThread;
        for (int i = 0; i < 5; i++)
        {
            using (var selecting = new SelectingItemsControlTests())
                await Assert.ThrowsAsync<InvalidOperationException>(selecting.MoveSelection_Wrap_Does_Not_Hang_With_No_Focusable_Controls);
            Assert.Same(thread, Dispatcher.UIThread);
            Assert.True(Dispatcher.UIThread.CheckAccess());
            using (var table = new TableViewTests()) table.Container_For_Each_Item_Is_TableViewRow();
            using (var table = new TableViewTests()) table.Row_Has_One_Cell_Per_Column();
        }
    }
}
