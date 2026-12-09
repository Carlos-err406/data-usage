#import <AppKit/AppKit.h>

typedef bool (*ApplyThrottle)(const char *, char *, size_t);

// Rust owns validation, saving and the privileged helper. This window only
// collects text; the callback returns an error without discarding the fields.
void data_usage_throttle_editor(const char *initial, ApplyThrottle apply) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        // A CLI-launched AppKit window has no default Edit menu. Install the
        // responder-chain shortcuts so text fields support Cmd+A/C/V/Z.
        NSMenu *menu = [[NSMenu alloc] init];
        NSMenuItem *editItem = [[NSMenuItem alloc] initWithTitle:@"Edit" action:NULL keyEquivalent:@""];
        NSMenu *editMenu = [[NSMenu alloc] initWithTitle:@"Edit"];
        NSArray *editActions = @[@[@"Undo", @"undo:", @"z"], @[@"Cut", @"cut:", @"x"],
            @[@"Copy", @"copy:", @"c"], @[@"Paste", @"paste:", @"v"], @[@"Select All", @"selectAll:", @"a"]];
        for (NSArray<NSString *> *entry in editActions) {
            [editMenu addItemWithTitle:entry[0] action:NSSelectorFromString(entry[1]) keyEquivalent:entry[2]];
        }
        editItem.submenu = editMenu;
        [menu addItem:editItem];
        NSApp.mainMenu = menu;
        NSAlert *alert = [[NSAlert alloc] init];
        alert.messageText = @"Customize throttling";
        alert.informativeText = @"Limit the connection for all apps on this Mac.";
        [alert addButtonWithTitle:@"Apply"];
        [alert addButtonWithTitle:@"Cancel"];
        NSView *form = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 420, 240)];
        NSArray<NSString *> *values = [[NSString stringWithUTF8String:initial] componentsSeparatedByString:@"\t"];
        NSArray<NSString *> *labels = @[@"Download", @"Upload", @"Added latency", @"Packet loss"];
        NSArray<NSString *> *units = @[@"Kbit/s", @"Kbit/s", @"ms round trip", @"% each direction"];
        NSMutableArray<NSTextField *> *fields = [NSMutableArray array];
        for (NSUInteger i = 0; i < 4; i++) {
            CGFloat y = 206 - i * 38;
            NSTextField *label = [NSTextField labelWithString:labels[i]];
            label.frame = NSMakeRect(0, y, 114, 24);
            [form addSubview:label];
            NSTextField *field = [[NSTextField alloc] initWithFrame:NSMakeRect(120, y, 142, 24)];
            field.stringValue = values[i];
            field.accessibilityLabel = [NSString stringWithFormat:@"%@ (%@)", labels[i], units[i]];
            [form addSubview:field];
            [fields addObject:field];
            NSTextField *unit = [NSTextField labelWithString:units[i]];
            unit.frame = NSMakeRect(272, y, 148, 24);
            unit.textColor = NSColor.secondaryLabelColor;
            [form addSubview:unit];
        }
        NSTextField *hint = [NSTextField wrappingLabelWithString:@"Speeds are in kilobits per second. 0 means unlimited.\nLatency and packet loss can both be 0."];
        hint.frame = NSMakeRect(0, 48, 420, 36);
        hint.font = [NSFont systemFontOfSize:11];
        hint.textColor = NSColor.secondaryLabelColor;
        [form addSubview:hint];
        NSTextField *error = [NSTextField wrappingLabelWithString:@""];
        error.frame = NSMakeRect(0, 0, 420, 44);
        error.font = [NSFont systemFontOfSize:11];
        error.textColor = NSColor.systemRedColor;
        [form addSubview:error];
        alert.accessoryView = form;
        for (NSUInteger i = 0; i + 1 < fields.count; i++) fields[i].nextKeyView = fields[i+1];
        fields.lastObject.nextKeyView = alert.buttons.firstObject;
        [alert.window setInitialFirstResponder:fields.firstObject];
        [NSApp activateIgnoringOtherApps:YES];
        while ([alert runModal] == NSAlertFirstButtonReturn) {
            NSMutableArray<NSString *> *input = [NSMutableArray array];
            for (NSTextField *field in fields) [input addObject:field.stringValue];
            char message[2048] = {0};
            if (apply([input componentsJoinedByString:@"\t"].UTF8String, message, sizeof(message))) break;
            error.stringValue = [NSString stringWithUTF8String:message] ?: @"Could not apply throttling.";
        }
    }
}
