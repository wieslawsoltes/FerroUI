// The `image-fetcher` feature of ferroui-native (FRN_IMAGE_FETCHER): without it nothing of the
// URL session fetcher is compiled into the whole-archive Objective-C library.
#if FRN_IMAGE_FETCHER
// Not common.h: it defines a category of NSScreen, and every file that includes it links another
// copy of its method (an Objective-C method is never stripped).
#include "comimpl.h"
#include "ferro-native.h"
#import <Foundation/Foundation.h>
#include <climits>
#include <objc/runtime.h>
#include <os/lock.h>
#include <unordered_map>

// The URL session of the downloads of the framework (FrnStartUrlDownload, #1906): the data tasks of
// one NSURLSession of the default configuration (the shared URL cache and cookie storage, App
// Transport Security), whose delegate collects the body of each task and reports it to its events
// on a serial operation queue of the session. A FerroUI addition (docs/porting/memory-and-lifetimes.md,
// section 1).
//
// Only the fetcher of the images of the network calls FrnStartUrlDownload, and the fetcher is linked
// only by an application that loads an image (docs/binary-size.md, section 4.36). Everything here is
// reached from that function: the delegate is a class made at run time by the first download, not
// an Objective-C class of the library (those are always linked), and the state of the tasks is a
// table of C++, so an application that downloads nothing keeps none of it.

namespace
{
// The events and the body of a task that runs.
struct FrnUrlDownloadState
{
    ComPtr<IFrnUrlDownloadEvents> Events;
    NSMutableData* Body;
};

// The tasks that run, by their identifier, under the lock: a task is added before it resumes and
// removed by its last callback on the queue of the session.
os_unfair_lock s_downloadsLock = OS_UNFAIR_LOCK_INIT;

std::unordered_map<NSUInteger, FrnUrlDownloadState>& Downloads()
{
    // Made by the first download and kept for the process: no destructor at exit.
    static auto* downloads = new std::unordered_map<NSUInteger, FrnUrlDownloadState>();
    return *downloads;
}

// The state of `task`, taken out of the table when `remove` is set.
bool StateOfTask(NSURLSessionTask* task, bool remove, FrnUrlDownloadState& state)
{
    os_unfair_lock_lock(&s_downloadsLock);
    auto& downloads = Downloads();
    auto found = downloads.find(task.taskIdentifier);
    bool present = found != downloads.end();
    if (present)
    {
        state = found->second;
        if (remove)
            downloads.erase(found);
    }
    os_unfair_lock_unlock(&s_downloadsLock);
    return present;
}

// `URLSession:dataTask:didReceiveData:` of the delegate.
void DidReceiveData(id, SEL, NSURLSession*, NSURLSessionDataTask* dataTask, NSData* data)
{
    FrnUrlDownloadState state;
    if (!StateOfTask(dataTask, false, state))
        return;
    // The body is one object shared with the table: appended in place.
    [state.Body appendData:data];
    state.Events->Progress((int64_t)state.Body.length, dataTask.countOfBytesExpectedToReceive);
}

// `URLSession:task:didCompleteWithError:` of the delegate.
void DidCompleteWithError(id, SEL, NSURLSession*, NSURLSessionTask* task, NSError* error)
{
    FrnUrlDownloadState state;
    if (!StateOfTask(task, true, state))
        return;
    if (error != nil)
    {
        int code = [error.domain isEqualToString:NSURLErrorDomain] ? (int)error.code : 0;
        state.Events->Failed(code, error.localizedDescription.UTF8String);
        return;
    }
    if (state.Body.length > INT_MAX)
    {
        state.Events->Failed(NSURLErrorDataLengthExceedsMaximum, "The response is too large.");
        return;
    }
    int status = 0;
    if ([task.response isKindOfClass:[NSHTTPURLResponse class]])
        status = (int)((NSHTTPURLResponse*)task.response).statusCode;
    state.Events->Completed(status, state.Body.bytes, (int)state.Body.length);
}

// The class of the delegate of the session, made at run time: an NSObject with the two methods of
// NSURLSessionDataDelegate it answers.
Class UrlSessionDelegateClass()
{
    Class delegateClass = objc_allocateClassPair([NSObject class], "FerroUIUrlSessionDelegate", 0);
    if (delegateClass == Nil)
        return objc_getClass("FerroUIUrlSessionDelegate");
    class_addMethod(delegateClass, @selector(URLSession:dataTask:didReceiveData:), (IMP)DidReceiveData, "v@:@@@");
    class_addMethod(delegateClass, @selector(URLSession:task:didCompleteWithError:), (IMP)DidCompleteWithError,
                    "v@:@@@");
    if (Protocol* protocol = objc_getProtocol("NSURLSessionDataDelegate"))
        class_addProtocol(delegateClass, protocol);
    objc_registerClassPair(delegateClass);
    return delegateClass;
}

// The session of the downloads, made by the first one.
NSURLSession* UrlSession()
{
    static NSURLSession* session;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        id delegate = [[UrlSessionDelegateClass() alloc] init];
        NSOperationQueue* queue = [NSOperationQueue new];
        queue.maxConcurrentOperationCount = 1;
        queue.name = @"FerroUI URL session";
        // The session keeps its delegate until it is invalidated, which it never is.
        session = [NSURLSession sessionWithConfiguration:[NSURLSessionConfiguration defaultSessionConfiguration]
                                                delegate:delegate
                                           delegateQueue:queue];
    });
    return session;
}

// A download that runs: cancels its task.
class FrnUrlDownload : public ComSingleObject<IFrnUrlDownload, &IID_IFrnUrlDownload>
{
    NSURLSessionDataTask* _task;

public:
    FORWARD_IUNKNOWN()

    FrnUrlDownload(NSURLSessionDataTask* task) : _task(task) {}

    virtual void Cancel() override
    {
        // NSURLSessionTask is thread-safe: the framework cancels from the main thread while the
        // delegate runs on the queue of the session.
        [_task cancel];
    }
};
}

// Starts a data task for `url` (an absolute URL) whose reports go to `events`; fails when it is not
// a URL of the system. Called by the fetcher of the images of the network (mac_os_image_fetcher.rs).
extern "C" HRESULT FrnStartUrlDownload(const char* url, IFrnUrlDownloadEvents* events, IFrnUrlDownload** ppv)
{
    @autoreleasepool
    {
        if (url == nullptr || events == nullptr || ppv == nullptr)
            return E_INVALIDARG;
        NSString* string = [NSString stringWithUTF8String:url];
        NSURL* nsUrl = string != nil ? [NSURL URLWithString:string] : nil;
        if (nsUrl == nil)
            return E_INVALIDARG;
        NSURLSessionDataTask* task = [UrlSession() dataTaskWithURL:nsUrl];
        // The events of the task are known before it resumes, so that its first callback finds them.
        ComPtr<IFrnUrlDownloadEvents> retainedEvents;
        retainedEvents._microcom_attach(events, false);
        os_unfair_lock_lock(&s_downloadsLock);
        Downloads()[task.taskIdentifier] = FrnUrlDownloadState { std::move(retainedEvents), [NSMutableData new] };
        os_unfair_lock_unlock(&s_downloadsLock);
        *ppv = comnew<FrnUrlDownload>(task)._microcom_detach();
        [task resume];
        return S_OK;
    }
}
#endif
