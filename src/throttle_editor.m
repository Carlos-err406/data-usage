#import <AppKit/AppKit.h>
#import <math.h>

typedef bool (*ApplyThrottle)(const char *, char *, size_t);
static NSArray<NSString *> *speedUnits(void) { return @[@"Kbit/s", @"Mbit/s", @"KB/s", @"MB/s"]; }
static double multiplier(NSInteger unit) { return (double[]){1, 1000, 8, 8000}[unit]; }
static NSString *number(double value) {
    NSString *s = [NSString stringWithFormat:@"%.9f", value];
    while ([s hasSuffix:@"0"]) s = [s substringToIndex:s.length - 1];
    return [s hasSuffix:@"."] ? [s substringToIndex:s.length - 1] : s;
}
static NSTextField *label(NSView *view, NSString *text, NSRect frame) {
    NSTextField *field = [NSTextField labelWithString:text];
    field.frame = frame;
    [view addSubview:field];
    return field;
}

@interface ThrottleEditor : NSObject <NSWindowDelegate>
@property NSWindow *window;
@property NSMutableArray<NSTextField *> *fields;
@property NSMutableArray<NSPopUpButton *> *units;
@property NSTextField *error;
@property NSUserDefaults *preferences;
@property ApplyThrottle apply;
@end

@implementation ThrottleEditor
- (void)cancel:(id)sender { [NSApp stopModal]; }
- (BOOL)windowShouldClose:(NSWindow *)sender { [NSApp stopModal]; return NO; }
- (void)changeUnit:(NSPopUpButton *)sender {
    NSUInteger row = [self.units indexOfObject:sender];
    NSTextField *field = self.fields[row];
    NSScanner *scanner = [NSScanner scannerWithString:field.stringValue];
    scanner.locale = [NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"];
    double value;
    if (![scanner scanDouble:&value] || !scanner.isAtEnd || !isfinite(value) || value < 0) {
        [sender selectItemAtIndex:sender.tag];
        self.error.stringValue = @"Enter a valid speed before changing its unit.";
        return;
    }
    field.stringValue = number(value * multiplier(sender.tag) / multiplier(sender.indexOfSelectedItem));
    sender.tag = sender.indexOfSelectedItem;
    self.error.stringValue = @"";
}
- (void)applySettings:(id)sender {
    NSArray *input = @[self.fields[0].stringValue, self.units[0].titleOfSelectedItem,
        self.fields[1].stringValue, self.units[1].titleOfSelectedItem,
        self.fields[2].stringValue, self.fields[3].stringValue];
    char message[2048] = {0};
    if (self.apply([input componentsJoinedByString:@"\t"].UTF8String, message, sizeof(message))) {
        [self.preferences setObject:@[self.units[0].titleOfSelectedItem, self.units[1].titleOfSelectedItem]
                            forKey:@"throttleSpeedUnits"];
        [NSApp stopModal];
    } else {
        self.error.stringValue = [NSString stringWithUTF8String:message] ?: @"Could not apply throttling.";
    }
}
@end

void data_usage_throttle_editor(const char *initial, ApplyThrottle apply) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        NSMenu *menu = [[NSMenu alloc] init];
        NSMenuItem *editItem = [[NSMenuItem alloc] initWithTitle:@"Edit" action:NULL keyEquivalent:@""];
        NSMenu *editMenu = [[NSMenu alloc] initWithTitle:@"Edit"];
        for (NSArray<NSString *> *entry in @[@[@"Undo", @"undo:", @"z"], @[@"Cut", @"cut:", @"x"],
            @[@"Copy", @"copy:", @"c"], @[@"Paste", @"paste:", @"v"], @[@"Select All", @"selectAll:", @"a"]]) {
            [editMenu addItemWithTitle:entry[0] action:NSSelectorFromString(entry[1]) keyEquivalent:entry[2]];
        }
        editItem.submenu = editMenu;
        [menu addItem:editItem];
        NSApp.mainMenu = menu;

        ThrottleEditor *editor = [[ThrottleEditor alloc] init];
        editor.apply = apply;
        editor.preferences = [[NSUserDefaults alloc] initWithSuiteName:@"com.carlos.data-usage"];
        editor.fields = [NSMutableArray array];
        editor.units = [NSMutableArray array];
        editor.window = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 440, 332)
            styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
            backing:NSBackingStoreBuffered defer:NO];
        editor.window.title = @"Customize throttling";
        editor.window.releasedWhenClosed = NO;
        editor.window.delegate = editor;
        NSView *form = editor.window.contentView;
        label(form, @"Limit the connection for all apps on this Mac.", NSMakeRect(24, 288, 392, 20))
            .textColor = NSColor.secondaryLabelColor;
        NSArray<NSString *> *values = [[NSString stringWithUTF8String:initial] componentsSeparatedByString:@"\t"];
        NSArray *savedUnits = [editor.preferences stringArrayForKey:@"throttleSpeedUnits"];
        NSArray<NSString *> *labels = @[@"Download", @"Upload", @"Added latency", @"Packet loss"];
        for (NSUInteger i = 0; i < 4; i++) {
            CGFloat y = (CGFloat[]){244, 206, 150, 112}[i];
            label(form, labels[i], NSMakeRect(24, y, 112, 24));
            NSTextField *field = [[NSTextField alloc] initWithFrame:NSMakeRect(144, y, 144, 24)];
            field.stringValue = values[i];
            field.accessibilityLabel = labels[i];
            [form addSubview:field];
            [editor.fields addObject:field];
            if (i < 2) {
                NSPopUpButton *unit = [[NSPopUpButton alloc] initWithFrame:NSMakeRect(298, y - 1, 118, 26) pullsDown:NO];
                [unit addItemsWithTitles:speedUnits()];
                if (savedUnits.count == 2 && [speedUnits() containsObject:savedUnits[i]]) [unit selectItemWithTitle:savedUnits[i]];
                unit.tag = unit.indexOfSelectedItem;
                field.stringValue = number(values[i].doubleValue / multiplier(unit.tag));
                unit.accessibilityLabel = [labels[i] stringByAppendingString:@" unit"];
                unit.target = editor;
                unit.action = @selector(changeUnit:);
                [form addSubview:unit];
                [editor.units addObject:unit];
            } else {
                label(form, i == 2 ? @"ms round trip" : @"% each direction", NSMakeRect(300, y, 116, 24))
                    .textColor = NSColor.secondaryLabelColor;
            }
        }
        NSBox *separator = [[NSBox alloc] initWithFrame:NSMakeRect(24, 186, 392, 1)];
        separator.boxType = NSBoxSeparator;
        [form addSubview:separator];
        NSTextField *hint = label(form, @"0 speed means unlimited. Latency and loss can also be 0.", NSMakeRect(24, 80, 392, 18));
        hint.font = [NSFont systemFontOfSize:11];
        hint.textColor = NSColor.secondaryLabelColor;
        editor.error = [NSTextField wrappingLabelWithString:@""];
        editor.error.frame = NSMakeRect(24, 43, 392, 32);
        editor.error.font = [NSFont systemFontOfSize:11];
        editor.error.textColor = NSColor.systemRedColor;
        editor.error.accessibilityLabel = @"Validation error";
        [form addSubview:editor.error];
        NSButton *cancel = [NSButton buttonWithTitle:@"Cancel" target:editor action:@selector(cancel:)];
        cancel.frame = NSMakeRect(230, 10, 90, 28);
        cancel.keyEquivalent = @"\e";
        [form addSubview:cancel];
        NSButton *confirm = [NSButton buttonWithTitle:@"Apply" target:editor action:@selector(applySettings:)];
        confirm.frame = NSMakeRect(326, 10, 90, 28);
        confirm.keyEquivalent = @"\r";
        [form addSubview:confirm];
        NSArray<NSView *> *order = @[editor.fields[0], editor.units[0], editor.fields[1], editor.units[1], editor.fields[2], editor.fields[3], cancel, confirm];
        for (NSUInteger i = 0; i < order.count; i++) order[i].nextKeyView = order[(i + 1) % order.count];
        [editor.window setInitialFirstResponder:editor.fields[0]];
        [editor.window center];
        [editor.window makeKeyAndOrderFront:nil];
        [NSApp activateIgnoringOtherApps:YES];
        [NSApp runModalForWindow:editor.window];
        [editor.window orderOut:nil];
    }
}
