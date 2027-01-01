#include "common.h"
#include "FrnView.h"


static ComPtr<IFrnNativeControlHostTopLevelAttachment> CreateAttachment();

class FrnNativeControlHost :
    public ComSingleObject<IFrnNativeControlHost, &IID_IFrnNativeControlHost>
{
public:
    FORWARD_IUNKNOWN();
    NSView* View;
    FrnNativeControlHost(NSView* view)
    {
        View = view;
    }
    
    virtual HRESULT CreateDefaultChild(void* parent, void** retOut) override
    {
        @autoreleasepool
        {
            NSView* view = [NSView new];
            [view setWantsLayer: true];
            
            *retOut = (__bridge_retained void*)view;
            return S_OK;
        }
    };
    
    virtual ComPtr<IFrnNativeControlHostTopLevelAttachment> CreateAttachment() override
    {
        return ::CreateAttachment();
    };
    
    virtual void DestroyDefaultChild(void* child) override
    {
        // ARC will release the object for us
        #pragma clang diagnostic push
        #pragma clang diagnostic ignored "-Wunused-value"
        (__bridge_transfer NSView*) child;
        #pragma clang diagnostic pop
    }
    
    virtual void SetInputRegion(FrnRect* rects, int count) override
    {
        if([View isKindOfClass:[FrnView class]])
            [(FrnView*)View setNativeRegion:rects count:count];
    }
};

class FrnNativeControlHostTopLevelAttachment :
public ComSingleObject<IFrnNativeControlHostTopLevelAttachment, &IID_IFrnNativeControlHostTopLevelAttachment>
{
    NSView* _holder;
    NSView* _child;
    // The view of the top level, and whether the holder goes below it. The surface of that view
    // has no background: a place cleared in the scene shows what is below.
    __weak NSView* _top;
    bool _below = false;
    
    void Place()
    {
        NSView* top = _top;
        if(top == nil)
            return;
        NSView* outer = _below ? [top superview] : nil;
        NSView* parent = outer != nil ? outer : top;
        if([_holder superview] == parent)
            return;
        if(outer != nil)
        {
            [outer addSubview:_holder positioned:NSWindowBelow relativeTo:top];
            // The distance to the upper edge stays when the window is resized.
            [_holder setAutoresizingMask:[outer isFlipped] ? NSViewMaxYMargin : NSViewMinYMargin];
            // What the native view does not handle goes on to the top level, as from a child of it.
            [_holder setNextResponder:top];
        }
        else
        {
            [_holder setAutoresizingMask:NSViewNotSizable];
            [top addSubview:_holder];
        }
    }
public:
    FORWARD_IUNKNOWN();
    
    FrnNativeControlHostTopLevelAttachment()
    {
        _holder = [NSView new];
        [_holder setWantsLayer:true];
    }
    
    virtual ~FrnNativeControlHostTopLevelAttachment()
    {
        if(_child != nil && [_child superview] == _holder)
        {
            [_child removeFromSuperview];
        }
        
        if([_holder superview] != nil)
        {
            [_holder removeFromSuperview];
        }
    }
    
    virtual void* GetParentHandle() override
    {
        return (__bridge void*)_holder;
    };
    
    virtual HRESULT InitializeWithChildHandle(void* child) override
    {
        @autoreleasepool
        {
            if(_child != nil)
                return E_FAIL;
            _child = (__bridge NSView*)child;
            if(_child == nil)
                return E_FAIL;
            [_holder addSubview:_child];
            [_child setHidden: false];
            return S_OK;
        }
    };
    
    virtual HRESULT AttachTo(const ComPtr<IFrnNativeControlHost>& host) override
    {
        @autoreleasepool
        {
            if(host == nullptr)
            {
                [_holder removeFromSuperview];
                [_holder setHidden: true];
                _top = nil;
            }
            else
            {
                auto chost = host.dynamicCast<FrnNativeControlHost>();
                if(chost == nil || chost->View == nil)
                    return E_FAIL;
                [_holder setHidden:true];
                if(_top != chost->View)
                    [_holder removeFromSuperview];
                _top = chost->View;
                Place();
            }
            return S_OK;
        }
    };
    
    virtual void ShowInBounds(float x, float y, float width, float height) override
    {
        if(_child == nil)
            return;
        if(FrnInsidePotentialDeadlock::IsInside())
        {
            auto slf = comself(this);
            dispatch_async(dispatch_get_main_queue(), ^{
                slf->ShowInBounds(x, y, width, height);
            });
            return;
        }
        
        NSRect childFrame = {0, 0, width, height};
        NSRect holderFrame = {x, y, width, height};
        
        Place();
        NSView* parent = [_holder superview];
        NSView* top = _top;
        if(parent != nil && top != nil && parent != top)
            holderFrame = [parent convertRect:holderFrame fromView:top];
        
        [_child setFrame: childFrame];
        [_holder setFrame: holderFrame];
        [_holder setHidden: false];
        if([_holder superview] != nil)
            [[_holder superview] setNeedsDisplay:true];
    }
    
    virtual void HideWithSize(float width, float height) override
    {
        if(_child == nil)
            return;
        if(FrnInsidePotentialDeadlock::IsInside())
        {
            auto slf = comself(this);
            dispatch_async(dispatch_get_main_queue(), ^{
                slf->HideWithSize(width, height);
            });
            return;
        }
        
        NSRect frame = {0, 0, width, height};
        [_holder setHidden: true];
        [_child setFrame: frame];
    }
    
    virtual void SetBelowSurface(bool value) override
    {
        // The holder moves when the control is shown next, which follows.
        _below = value;
    }
    
    virtual void ReleaseChild() override
    {
        [_child removeFromSuperview];
        _child = nil;
    }
};

static ComPtr<IFrnNativeControlHostTopLevelAttachment> CreateAttachment()
{
    return comnew<FrnNativeControlHostTopLevelAttachment>();
}

extern ComPtr<IFrnNativeControlHost> CreateNativeControlHost(NSView* parent)
{
    return comnew<FrnNativeControlHost>(parent);
}
