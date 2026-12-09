#import <AppKit/AppKit.h>
#include <stdlib.h>
#include <string.h>

// An 80 x 22 point template, rendered at Retina resolution. Return malloc-owned
// base64 so Rust can release it without retaining any Objective-C objects.
char *data_usage_title_image(const char *text, bool throttled) {
    @autoreleasepool {
        NSFont *font = [NSFont fontWithName:@"Menlo-Regular" size:12];
        NSString *title = [NSString stringWithUTF8String:text];
        if (!font || !title) return NULL;
        NSBitmapImageRep *rep = [[NSBitmapImageRep alloc]
            initWithBitmapDataPlanes:NULL pixelsWide:160 pixelsHigh:44
            bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO
            colorSpaceName:NSDeviceRGBColorSpace bytesPerRow:0 bitsPerPixel:0];
        if (!rep) return NULL;
        rep.size = NSMakeSize(80, 22);
        NSGraphicsContext *context = [NSGraphicsContext graphicsContextWithBitmapImageRep:rep];
        if (!context) return NULL;
        [NSGraphicsContext saveGraphicsState];
        @try {
            NSGraphicsContext.currentContext = context;
            [title drawAtPoint:NSMakePoint(0, 3) withAttributes:@{
                NSFontAttributeName:font, NSForegroundColorAttributeName:NSColor.blackColor
            }];
            if (throttled) {
                NSImage *symbol = [NSImage imageWithSystemSymbolName:@"tortoise.fill"
                                          accessibilityDescription:nil];
                if (!symbol) return NULL;
                CGFloat height = 11 * symbol.size.height / symbol.size.width;
                [symbol drawInRect:NSMakeRect(0, 21 - height, 11, height)];
            }
        } @finally {
            [NSGraphicsContext restoreGraphicsState];
        }
        NSData *png = [rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        NSString *encoded = [png base64EncodedStringWithOptions:0];
        return encoded ? strdup(encoded.UTF8String) : NULL;
    }
}
