// The `system-pickers` feature of ferroui-native (FRN_SYSTEM_PICKERS): without it nothing of the
// panels is compiled, the top-level does not answer IFrnPickerPanels and the controls show their
// drawn flyouts.
#if FRN_SYSTEM_PICKERS
#import <AppKit/AppKit.h>
#include "FrnPickerPanels.h"

static unsigned int ToArgb(NSColor* color)
{
    NSColor* srgb = [color colorUsingColorSpace:[NSColorSpace sRGBColorSpace]];
    if (srgb == nil)
        return 0;
    CGFloat red = 0, green = 0, blue = 0, alpha = 0;
    [srgb getRed:&red green:&green blue:&blue alpha:&alpha];
    auto channel = [](CGFloat value) {
        return static_cast<unsigned int>(lround(fmin(fmax(value, 0.0), 1.0) * 255.0));
    };
    return (channel(alpha) << 24) | (channel(red) << 16) | (channel(green) << 8) | channel(blue);
}

enum class PickerPanel
{
    None,
    Color,
    Font,
};

@implementation FrnPickerPanels
{
    PickerPanel _panel;
    ComPtr<IFrnPickerPanelEvents> _events;
    bool _changed;
    NSColor* _color;
    NSFont* _font;
}

+ (FrnPickerPanels*)shared
{
    static FrnPickerPanels* shared = nil;
    if (shared == nil)
        shared = [[FrnPickerPanels alloc] init];
    return shared;
}

// The panel of the picker in use: no longer observed, its target released.
- (void)releasePanel
{
    NSNotificationCenter* center = [NSNotificationCenter defaultCenter];
    if (_panel == PickerPanel::Color)
    {
        NSColorPanel* panel = [NSColorPanel sharedColorPanel];
        [center removeObserver:self name:NSWindowWillCloseNotification object:panel];
        [panel setTarget:nil];
        [panel setAction:nil];
    }
    else if (_panel == PickerPanel::Font)
    {
        NSFontManager* manager = [NSFontManager sharedFontManager];
        NSFontPanel* panel = [manager fontPanel:NO];
        if (panel != nil)
            [center removeObserver:self name:NSWindowWillCloseNotification object:panel];
        [manager setTarget:nil];
    }
    _panel = PickerPanel::None;
    _events = nullptr;
    _changed = false;
    _color = nil;
    _font = nil;
}

- (void)showColor:(NSColor*)color showsAlpha:(bool)showsAlpha events:(const ComPtr<IFrnPickerPanelEvents>&)events
{
    [self finish];
    NSColorPanel* panel = [NSColorPanel sharedColorPanel];
    [panel setShowsAlpha:showsAlpha];
    [panel setColor:color];
    // The color is set before the panel reports to this object.
    _panel = PickerPanel::Color;
    _events = events;
    _color = color;
    [panel setTarget:self];
    [panel setAction:@selector(colorChanged:)];
    [panel setContinuous:YES];
    [[NSNotificationCenter defaultCenter] addObserver:self
                                             selector:@selector(panelWillClose:)
                                                 name:NSWindowWillCloseNotification
                                               object:panel];
    [panel makeKeyAndOrderFront:nil];
}

- (void)colorChanged:(NSColorPanel*)sender
{
    if (_panel != PickerPanel::Color)
        return;
    _color = [sender color];
    _changed = true;
}

- (void)showFontFamily:(NSString*)familyName size:(double)size events:(const ComPtr<IFrnPickerPanelEvents>&)events
{
    [self finish];
    NSFontManager* manager = [NSFontManager sharedFontManager];
    CGFloat pointSize = size > 0 ? size : [NSFont systemFontSize];
    NSFont* font = nil;
    if ([familyName length] > 0)
        font = [manager fontWithFamily:familyName traits:0 weight:5 size:pointSize];
    if (font == nil)
        font = [NSFont systemFontOfSize:pointSize];
    _panel = PickerPanel::Font;
    _events = events;
    _font = font;
    // The panel sends changeFont: to the target of the font manager.
    [manager setTarget:self];
    [manager setSelectedFont:font isMultiple:NO];
    NSFontPanel* panel = [manager fontPanel:YES];
    [[NSNotificationCenter defaultCenter] addObserver:self
                                             selector:@selector(panelWillClose:)
                                                 name:NSWindowWillCloseNotification
                                               object:panel];
    [manager orderFrontFontPanel:self];
}

- (void)changeFont:(id)sender
{
    if (_panel != PickerPanel::Font || _font == nil)
        return;
    _font = [sender convertFont:_font];
    _changed = true;
}

// The user closed the panel: the picker gets the last value.
- (void)panelWillClose:(NSNotification*)notification
{
    [self finish];
}

// The picker of the panel gets its last value, and the panel is released: when the user closes
// it, and when another picker takes the panels.
- (void)finish
{
    ComPtr<IFrnPickerPanelEvents> events = _events;
    PickerPanel panel = _panel;
    bool changed = _changed;
    NSColor* color = _color;
    NSFont* font = _font;
    [self releasePanel];
    if (events == nullptr)
        return;
    if (panel == PickerPanel::Color)
    {
        events->ColorPanelClosed(changed, color != nil ? ToArgb(color) : 0);
    }
    else if (panel == PickerPanel::Font)
    {
        NSString* family = [font familyName];
        events->FontPanelClosed(changed, family != nil ? [family UTF8String] : nullptr,
                                font != nil ? [font pointSize] : 0);
    }
}

- (void)close
{
    PickerPanel panel = _panel;
    [self releasePanel];
    // The notification of the close finds no picker.
    if (panel == PickerPanel::Color)
        [[NSColorPanel sharedColorPanel] orderOut:nil];
    else if (panel == PickerPanel::Font)
        [[[NSFontManager sharedFontManager] fontPanel:NO] orderOut:nil];
}

@end

#endif // FRN_SYSTEM_PICKERS
