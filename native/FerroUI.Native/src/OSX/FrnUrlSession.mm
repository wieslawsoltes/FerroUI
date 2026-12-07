#include "common.h"

// The URL session of the downloads of the framework (IFrnUrlSession, #1906): the data tasks of one
// NSURLSession of the default configuration (the shared URL cache and cookie storage, App Transport
// Security), whose delegate collects the body of each task and reports it to its events on a serial
// operation queue of the session. A FerroUI addition (docs/porting/memory-and-lifetimes.md,
// section 1).

// The events and the body of a task that runs.
@interface FrnUrlDownloadState : NSObject
{
@public
    ComPtr<IFrnUrlDownloadEvents> Events;
    NSMutableData* Body;
}
@end

@implementation FrnUrlDownloadState
@end

@interface FrnUrlSessionDelegate : NSObject <NSURLSessionDataDelegate>
// Registers the events of a task before it resumes, so that its first callback finds them.
- (void)addTask:(NSURLSessionTask*)task events:(IFrnUrlDownloadEvents*)events;
@end

@implementation FrnUrlSessionDelegate
{
    // The tasks that run, by their identifier; read and changed under @synchronized (self).
    NSMutableDictionary<NSNumber*, FrnUrlDownloadState*>* _downloads;
}

- (instancetype)init
{
    self = [super init];
    if (self != nil)
        _downloads = [NSMutableDictionary new];
    return self;
}

- (void)addTask:(NSURLSessionTask*)task events:(IFrnUrlDownloadEvents*)events
{
    FrnUrlDownloadState* state = [FrnUrlDownloadState new];
    state->Events = events;
    state->Body = [NSMutableData new];
    @synchronized (self)
    {
        _downloads[@(task.taskIdentifier)] = state;
    }
}

- (FrnUrlDownloadState*)stateOfTask:(NSURLSessionTask*)task remove:(bool)remove
{
    @synchronized (self)
    {
        NSNumber* key = @(task.taskIdentifier);
        FrnUrlDownloadState* state = _downloads[key];
        if (remove)
            [_downloads removeObjectForKey:key];
        return state;
    }
}

- (void)URLSession:(NSURLSession*)session dataTask:(NSURLSessionDataTask*)dataTask didReceiveData:(NSData*)data
{
    FrnUrlDownloadState* state = [self stateOfTask:dataTask remove:false];
    if (state == nil)
        return;
    [state->Body appendData:data];
    state->Events->Progress((int64_t)state->Body.length, dataTask.countOfBytesExpectedToReceive);
}

- (void)URLSession:(NSURLSession*)session task:(NSURLSessionTask*)task didCompleteWithError:(NSError*)error
{
    FrnUrlDownloadState* state = [self stateOfTask:task remove:true];
    if (state == nil)
        return;
    if (error != nil)
    {
        int code = [error.domain isEqualToString:NSURLErrorDomain] ? (int)error.code : 0;
        state->Events->Failed(code, error.localizedDescription.UTF8String);
        return;
    }
    if (state->Body.length > INT_MAX)
    {
        state->Events->Failed(NSURLErrorDataLengthExceedsMaximum, "The response is too large.");
        return;
    }
    int status = 0;
    if ([task.response isKindOfClass:[NSHTTPURLResponse class]])
        status = (int)((NSHTTPURLResponse*)task.response).statusCode;
    state->Events->Completed(status, state->Body.bytes, (int)state->Body.length);
}

@end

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

static NSURLSession* s_session;
static FrnUrlSessionDelegate* s_sessionDelegate;

// The session of the downloads, made by the first one.
static NSURLSession* UrlSession()
{
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        s_sessionDelegate = [FrnUrlSessionDelegate new];
        NSOperationQueue* queue = [NSOperationQueue new];
        queue.maxConcurrentOperationCount = 1;
        queue.name = @"FerroUI URL session";
        s_session = [NSURLSession sessionWithConfiguration:[NSURLSessionConfiguration defaultSessionConfiguration]
                                                  delegate:s_sessionDelegate
                                             delegateQueue:queue];
    });
    return s_session;
}

// IFrnUrlSession::StartDownload of the factory (main.mm).
HRESULT FrnStartUrlDownload(const char* url, IFrnUrlDownloadEvents* events, IFrnUrlDownload** ppv)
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
        [s_sessionDelegate addTask:task events:events];
        *ppv = new FrnUrlDownload(task);
        [task resume];
        return S_OK;
    }
}
