using System;
using System.Threading.Tasks;
using Avalonia.UnitTests;

namespace Avalonia.Base.UnitTests;

[OwnDispatcher]
public partial class DispatcherTests
{
    /// <summary>The suite runs in a headless session, which waits for a test on the dispatcher it had before the test brought its own.
    /// So the other thread ends here, and the test has nothing left to wait for.</summary>
    private static class ThreadRunHelper
    {
        public static Task RunOnDedicatedThread(Action action)
        {
            Avalonia.UnitTests.ThreadRunHelper.RunOnDedicatedThreadAndWait(action);
            return Task.CompletedTask;
        }
    }
}
