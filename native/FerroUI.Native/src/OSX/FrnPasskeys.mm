// The `passkeys` feature of ferroui-native (FRN_PASSKEYS): without it nothing of the passkeys is
// compiled and the factory does not answer IFrnPasskeys.
#if FRN_PASSKEYS
#include "common.h"
#include "TopLevelImpl.h"
#include "FrnView.h"
#import <AuthenticationServices/AuthenticationServices.h>
#include <dlfcn.h>
#import <objc/message.h>

// Passkeys through AuthenticationServices (IFrnPasskeys, #1821, docs/porting/native-os-integration.md):
// the WebAuthn JSON of the options becomes a registration or assertion request of an
// ASAuthorizationPlatformPublicKeyCredentialProvider, performed by an ASAuthorizationController
// anchored to the window of the top level, and the credential becomes the WebAuthn JSON of the
// result. The library does not link AuthenticationServices: it is loaded by the first request, and
// its classes and constants are named at run time, so an application without passkeys loads none
// of it. A FerroUI addition.

static bool LoadAuthenticationServices()
{
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        dlopen("/System/Library/Frameworks/AuthenticationServices.framework/AuthenticationServices", RTLD_LAZY);
    });
    return NSClassFromString(@"ASAuthorizationPlatformPublicKeyCredentialProvider") != nil &&
        NSClassFromString(@"ASAuthorizationController") != nil;
}

// base64url without padding, the encoding of the binary members of the WebAuthn JSON.
static NSString* Base64Url(NSData* data)
{
    if (data == nil)
        return @"";
    NSString* text = [data base64EncodedStringWithOptions:0];
    text = [text stringByReplacingOccurrencesOfString:@"+" withString:@"-"];
    text = [text stringByReplacingOccurrencesOfString:@"/" withString:@"_"];
    return [text stringByReplacingOccurrencesOfString:@"=" withString:@""];
}

// Decodes base64url, with or without padding (standard base64 too); nil when it is not.
static NSData* FromBase64Url(id value)
{
    if (![value isKindOfClass:[NSString class]])
        return nil;
    NSMutableString* text = [(NSString*)value mutableCopy];
    [text replaceOccurrencesOfString:@"-" withString:@"+" options:0 range:NSMakeRange(0, text.length)];
    [text replaceOccurrencesOfString:@"_" withString:@"/" options:0 range:NSMakeRange(0, text.length)];
    while (text.length % 4 != 0)
        [text appendString:@"="];
    return [[NSData alloc] initWithBase64EncodedString:text options:0];
}

static id Member(id object, NSArray<NSString*>* path)
{
    for (NSString* key in path)
    {
        if (![object isKindOfClass:[NSDictionary class]])
            return nil;
        object = ((NSDictionary*)object)[key];
    }
    return object;
}

static NSString* TextMember(id object, NSArray<NSString*>* path)
{
    id value = Member(object, path);
    return [value isKindOfClass:[NSString class]] ? value : nil;
}

// The `authenticatorAttachment` of a credential (macOS 13.5), or nil.
static NSString* AttachmentName(id credential)
{
    if (![credential respondsToSelector:@selector(attachment)])
        return nil;
    NSInteger attachment = ((NSInteger (*)(id, SEL))objc_msgSend)(credential, @selector(attachment));
    return attachment == 0 ? @"platform" : attachment == 1 ? @"cross-platform" : nil;
}

static NSString* JsonText(NSDictionary* object)
{
    NSData* data = [NSJSONSerialization dataWithJSONObject:object options:0 error:nil];
    return data != nil ? [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] : nil;
}

// The window of a top level, the presentation anchor of the request.
static NSWindow* WindowOf(const ComPtr<IFrnTopLevel>& topLevel)
{
    auto impl = topLevel.dynamicCast<TopLevelImpl>();
    NSWindow* window = impl ? impl->View.window : nil;
    return window != nil ? window : [NSApp keyWindow];
}

API_AVAILABLE(macos(12.0))
@interface FrnPasskeyDelegate : NSObject <ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding>
- (instancetype)initWithEvents:(const ComPtr<IFrnPasskeyEvents>&)events window:(NSWindow*)window;
- (void)perform:(ASAuthorizationRequest*)request;
- (void)cancel;
@end

@implementation FrnPasskeyDelegate
{
    // Null once the request reported its end or was cancelled.
    ComPtr<IFrnPasskeyEvents> _events;
    __weak NSWindow* _window;
    // Kept until the request ends: the controller keeps its delegate weakly.
    ASAuthorizationController* _controller;
}

- (instancetype)initWithEvents:(const ComPtr<IFrnPasskeyEvents>&)events window:(NSWindow*)window
{
    self = [super init];
    if (self != nil)
    {
        _events = events;
        _window = window;
    }
    return self;
}

- (void)perform:(ASAuthorizationRequest*)request
{
    _controller = [[NSClassFromString(@"ASAuthorizationController") alloc] initWithAuthorizationRequests:@[ request ]];
    _controller.delegate = self;
    _controller.presentationContextProvider = self;
    [_controller performRequests];
}

- (void)cancel
{
    _events = nullptr;
    ASAuthorizationController* controller = _controller;
    _controller = nil;
    if (@available(macOS 13.0, *))
        [controller cancel];
}

- (void)completeWithCredential:(NSString*)credentialId userHandle:(NSString*)userHandle json:(NSDictionary*)json
{
    ComPtr<IFrnPasskeyEvents> events = _events;
    _events = nullptr;
    _controller = nil;
    NSString* text = JsonText(json);
    if (events == nullptr)
        return;
    if (text == nil)
        events->Failed(FrnPasskeyErrorPlatform, "the result could not be written as JSON");
    else
        events->Completed(credentialId.UTF8String, userHandle.length > 0 ? userHandle.UTF8String : nullptr, text.UTF8String);
}

- (void)authorizationController:(ASAuthorizationController*)controller
    didCompleteWithAuthorization:(ASAuthorization*)authorization
{
    id credential = authorization.credential;
    Class registrationClass = NSClassFromString(@"ASAuthorizationPlatformPublicKeyCredentialRegistration");
    Class assertionClass = NSClassFromString(@"ASAuthorizationPlatformPublicKeyCredentialAssertion");
    NSString* attachment = AttachmentName(credential);
    if (registrationClass != nil && [credential isKindOfClass:registrationClass])
    {
        ASAuthorizationPlatformPublicKeyCredentialRegistration* registration = credential;
        NSString* identifier = Base64Url(registration.credentialID);
        NSMutableDictionary* json = [@{
            @"id" : identifier,
            @"rawId" : identifier,
            @"type" : @"public-key",
            @"response" : @{
                @"clientDataJSON" : Base64Url(registration.rawClientDataJSON),
                @"attestationObject" : Base64Url(registration.rawAttestationObject),
                @"transports" : @[ @"hybrid", @"internal" ],
            },
            @"clientExtensionResults" : @{},
        } mutableCopy];
        if (attachment != nil)
            json[@"authenticatorAttachment"] = attachment;
        [self completeWithCredential:identifier userHandle:nil json:json];
    }
    else if (assertionClass != nil && [credential isKindOfClass:assertionClass])
    {
        ASAuthorizationPlatformPublicKeyCredentialAssertion* assertion = credential;
        NSString* identifier = Base64Url(assertion.credentialID);
        NSString* userHandle = assertion.userID.length > 0 ? Base64Url(assertion.userID) : nil;
        NSMutableDictionary* response = [@{
            @"clientDataJSON" : Base64Url(assertion.rawClientDataJSON),
            @"authenticatorData" : Base64Url(assertion.rawAuthenticatorData),
            @"signature" : Base64Url(assertion.signature),
        } mutableCopy];
        if (userHandle != nil)
            response[@"userHandle"] = userHandle;
        NSMutableDictionary* json = [@{
            @"id" : identifier,
            @"rawId" : identifier,
            @"type" : @"public-key",
            @"response" : response,
            @"clientExtensionResults" : @{},
        } mutableCopy];
        if (attachment != nil)
            json[@"authenticatorAttachment"] = attachment;
        [self completeWithCredential:identifier userHandle:userHandle json:json];
    }
    else
    {
        [self failWith:FrnPasskeyErrorPlatform message:@"the system returned another kind of credential"];
    }
}

- (void)authorizationController:(ASAuthorizationController*)controller didCompleteWithError:(NSError*)error
{
    FrnPasskeyError kind = FrnPasskeyErrorPlatform;
    // ASAuthorizationErrorDomain, named by value: the library does not link the framework.
    if ([error.domain isEqualToString:@"com.apple.AuthenticationServices.AuthorizationError"])
    {
        switch (error.code)
        {
            case 1001: kind = FrnPasskeyErrorCancelled; break;          // ASAuthorizationErrorCanceled
            case 1003: kind = FrnPasskeyErrorNoCredentials; break;      // ASAuthorizationErrorNotHandled
            case 1006: kind = FrnPasskeyErrorAlreadyRegistered; break;  // ASAuthorizationErrorMatchedExcludedCredential
            default: break;
        }
    }
    [self failWith:kind message:error.localizedDescription];
}

- (void)failWith:(FrnPasskeyError)kind message:(NSString*)message
{
    ComPtr<IFrnPasskeyEvents> events = _events;
    _events = nullptr;
    _controller = nil;
    if (events != nullptr)
        events->Failed(kind, message.UTF8String);
}

- (ASPresentationAnchor)presentationAnchorForAuthorizationController:(ASAuthorizationController*)controller
{
    return _window;
}

@end

// A passkey request that runs: cancels its controller, also when the framework releases it first.
class API_AVAILABLE(macos(12.0)) FrnPasskeyRequest : public ComSingleObject<IFrnPasskeyRequest, &IID_IFrnPasskeyRequest>
{
    FrnPasskeyDelegate* _delegate;

public:
    FORWARD_IUNKNOWN()

    FrnPasskeyRequest(FrnPasskeyDelegate* delegate) : _delegate(delegate) {}

    virtual ~FrnPasskeyRequest() override
    {
        [_delegate cancel];
    }

    virtual void Cancel() override
    {
        START_COM_CALL;
        [_delegate cancel];
    }
};

static HRESULT Fail(const ComPtr<IFrnPasskeyEvents>& events, FrnPasskeyError kind, NSString* message)
{
    events->Failed(kind, message.UTF8String);
    return S_OK;
}

API_AVAILABLE(macos(12.0))
static NSArray* Descriptors(id list, Class descriptorClass, bool* valid)
{
    NSMutableArray* descriptors = [NSMutableArray new];
    if (descriptorClass == nil || ![list isKindOfClass:[NSArray class]])
        return descriptors;
    for (id item in (NSArray*)list)
    {
        NSData* identifier = FromBase64Url(Member(item, @[ @"id" ]));
        if (identifier == nil)
        {
            *valid = false;
            return nil;
        }
        [descriptors addObject:[[descriptorClass alloc] initWithCredentialID:identifier]];
    }
    return descriptors;
}

// IFrnPasskeys::CreatePasskey and GetPasskey of the factory (main.mm). The outcome goes to `events`,
// on the main thread; an error found here is reported at once.
HRESULT FrnStartPasskeyRequest(bool create, const ComPtr<IFrnTopLevel>& topLevel, const char* optionsJson,
                               const ComPtr<IFrnPasskeyEvents>& events, ComPtr<IFrnPasskeyRequest>& ppv)
{
    @autoreleasepool
    {
        if (!events)
            return E_INVALIDARG;
        ppv = nullptr;
        if (!LoadAuthenticationServices())
            return Fail(events, FrnPasskeyErrorNotSupported, @"AuthenticationServices has no passkeys on this system");
        if (@available(macOS 12.0, *))
        {
            NSData* data = optionsJson != nullptr ? [NSData dataWithBytes:optionsJson length:strlen(optionsJson)] : nil;
            id options = data != nil ? [NSJSONSerialization JSONObjectWithData:data options:0 error:nil] : nil;
            if (![options isKindOfClass:[NSDictionary class]])
                return Fail(events, FrnPasskeyErrorInvalidOptions, @"the options are not a JSON object");

            NSString* rpId = create ? TextMember(options, @[ @"rp", @"id" ]) : TextMember(options, @[ @"rpId" ]);
            NSData* challenge = FromBase64Url(Member(options, @[ @"challenge" ]));
            if (rpId == nil)
                return Fail(events, FrnPasskeyErrorInvalidOptions, create ? @"the options have no rp.id" : @"the options have no rpId");
            if (challenge == nil)
                return Fail(events, FrnPasskeyErrorInvalidOptions, @"the challenge is not base64url");

            Class descriptorClass = NSClassFromString(@"ASAuthorizationPlatformPublicKeyCredentialDescriptor");
            ASAuthorizationPlatformPublicKeyCredentialProvider* provider =
                [[NSClassFromString(@"ASAuthorizationPlatformPublicKeyCredentialProvider") alloc]
                    initWithRelyingPartyIdentifier:rpId];
            ASAuthorizationRequest* request = nil;
            bool valid = true;
            if (create)
            {
                NSString* userName = TextMember(options, @[ @"user", @"name" ]);
                NSData* userId = FromBase64Url(Member(options, @[ @"user", @"id" ]));
                if (userName == nil || userId == nil)
                    return Fail(events, FrnPasskeyErrorInvalidOptions, @"the options have no user.name or no base64url user.id");
                ASAuthorizationPlatformPublicKeyCredentialRegistrationRequest* registration =
                    [provider createCredentialRegistrationRequestWithChallenge:challenge name:userName userID:userId];
                NSString* displayName = TextMember(options, @[ @"user", @"displayName" ]);
                if (displayName != nil)
                    registration.displayName = displayName;
                NSString* verification = TextMember(options, @[ @"authenticatorSelection", @"userVerification" ]);
                registration.userVerificationPreference = verification != nil ? verification : @"preferred";
                NSString* attestation = TextMember(options, @[ @"attestation" ]);
                registration.attestationPreference = attestation != nil ? attestation : @"none";
                NSArray* excluded = Descriptors(Member(options, @[ @"excludeCredentials" ]), descriptorClass, &valid);
                if (!valid)
                    return Fail(events, FrnPasskeyErrorInvalidOptions, @"an id of excludeCredentials is not base64url");
                // excludedCredentials came with macOS 14.4.
                if (@available(macOS 14.4, *))
                {
                    if (excluded.count > 0)
                        registration.excludedCredentials = excluded;
                }
                request = registration;
            }
            else
            {
                ASAuthorizationPlatformPublicKeyCredentialAssertionRequest* assertion =
                    [provider createCredentialAssertionRequestWithChallenge:challenge];
                NSString* verification = TextMember(options, @[ @"userVerification" ]);
                assertion.userVerificationPreference = verification != nil ? verification : @"preferred";
                NSArray* allowed = Descriptors(Member(options, @[ @"allowCredentials" ]), descriptorClass, &valid);
                if (!valid)
                    return Fail(events, FrnPasskeyErrorInvalidOptions, @"an id of allowCredentials is not base64url");
                if (allowed.count > 0)
                    assertion.allowedCredentials = allowed;
                request = assertion;
            }

            FrnPasskeyDelegate* delegate = [[FrnPasskeyDelegate alloc] initWithEvents:events window:WindowOf(topLevel)];
            ppv = comnew<FrnPasskeyRequest>(delegate);
            [delegate perform:request];
            return S_OK;
        }
        return Fail(events, FrnPasskeyErrorNotSupported, @"passkeys need macOS 12");
    }
}

bool FrnIsPasskeySupported()
{
    if (@available(macOS 12.0, *))
        return LoadAuthenticationServices();
    return false;
}

#endif // FRN_PASSKEYS
