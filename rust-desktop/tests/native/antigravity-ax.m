// Run against a dictionary-backed Accessibility tree. No system permission or
// running app is needed. Every AX operation on the simulated tree is local.
#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>

@interface SimulatedApp : NSObject
@property (getter=isActive) BOOL active;
@property (getter=isTerminated) BOOL terminated;
@property pid_t processIdentifier;
@end
@implementation SimulatedApp
@end

@interface SimulatedWorkspace : NSObject
@property (strong) SimulatedApp *frontmostApplication;
+ (instancetype)sharedWorkspace;
@end
@implementation SimulatedWorkspace
+ (instancetype)sharedWorkspace {
    static SimulatedWorkspace *instance;
    static dispatch_once_t once;
    dispatch_once(&once, ^{ instance = [SimulatedWorkspace new]; });
    return instance;
}
@end

static SimulatedApp *targetApp;
static NSMutableDictionary *profileNode;
static BOOL changeProfileDuringRead;
static BOOL delayQuotaRows;
static BOOL sawLoading;
static NSMutableDictionary *loadingSection;
static NSArray *loadedRows;
static NSTimeInterval rowsReadyAt;

static id value(AXUIElementRef ref, CFStringRef key) {
    NSDictionary *node = (__bridge NSDictionary *)ref;
    if (loadingSection && node == loadingSection && CFEqual(key, kAXChildrenAttribute)) {
        if (NSProcessInfo.processInfo.systemUptime >= rowsReadyAt) {
            loadingSection[@"AXChildren"] = loadedRows;
            loadingSection = nil;
        } else {
            sawLoading = YES;
        }
    }
    if ([node[@"private"] boolValue]) {
        BOOL structuralName = CFEqual(key, kAXRoleAttribute) || CFEqual(key, kAXTitleAttribute)
                || CFEqual(key, kAXDescriptionAttribute);
        NSCAssert(structuralName, @"Accessed conversation contents");
    }
    if (changeProfileDuringRead && [node[@"AXDescription"] isEqual:@"84%"]
        && CFEqual(key, kAXValueAttribute)) {
        profileNode[@"AXChildren"] = @[];
        profileNode[@"AXDescription"] = @"switched@example.test";
    }
    return node[(__bridge NSString *)key];
}

static AXError copyAttribute(AXUIElementRef ref, CFStringRef key, CFTypeRef *out) {
    id result = value(ref, key);
    if (!result) return kAXErrorNoValue;
    *out = CFBridgingRetain(result);
    return kAXErrorSuccess;
}

static AXError copyChildren(AXUIElementRef ref, CFStringRef key, CFIndex pos,
                            CFIndex count, CFArrayRef *out) {
    NSArray *children = value(ref, key) ?: @[];
    if (pos > (CFIndex)children.count) return kAXErrorIllegalArgument;
    NSRange slice = NSMakeRange(pos, MIN(count, (CFIndex)children.count - pos));
    *out = (CFArrayRef)CFBridgingRetain([children subarrayWithRange:slice]);
    return kAXErrorSuccess;
}

static AXError childCount(AXUIElementRef ref, CFStringRef key, CFIndex *count) {
    *count = [value(ref, key) count];
    return kAXErrorSuccess;
}

static AXError simulatePress(AXUIElementRef ref, CFStringRef action);
#define NSWorkspace SimulatedWorkspace
#define AXUIElementGetTypeID CFDictionaryGetTypeID
#define AXUIElementCopyAttributeValue copyAttribute
#define AXUIElementCopyAttributeValues copyChildren
#define AXUIElementGetAttributeValueCount childCount
#define AXUIElementSetMessagingTimeout(a,b) ((void)0)
#define AXUIElementPerformAction simulatePress
#define AXUIElementSetAttributeValue(a,b,c) kAXErrorAttributeUnsupported
#import "../../src-tauri/src/antigravity_ax.m"

static NSMutableDictionary *node(NSString *roleName, NSString *name, NSArray *children) {
    return [@{@"AXRole":roleName, @"AXDescription":name, @"AXChildren":children} mutableCopy];
}
static id group(NSArray *children) { return node(@"AXGroup", @"", children); }
static id title(NSString *name) { return node(@"AXHeading", name, @[]); }
static id paragraph(NSString *name) { return node(@"AXStaticText", name, @[]); }
static id control(NSString *name) { return node(@"AXButton", name, @[]); }

static id wrap(id element, int depth) {
    for (int i = 0; i < depth; ++i) element = group(@[element]);
    return element;
}

static NSArray *windowTree(id shell) {
    id emptyWebArea = node(@"AXWebArea", @"", @[]);
    id fullWebArea = node(@"AXWebArea", @"", @[wrap(shell, 7)]);
    return @[wrap(group(@[emptyWebArea, fullWebArea]), 6)];
}

static id quotaPage(void) {
    NSString *reset = @"You have used some of your weekly limit, it will fully refresh in 6 days.";
    id modelsHeading = node(@"AXHeading", @"Models & Usage", @[control(@"Refresh quota and credits data")]);
    NSArray *rows = @[
        title(@"Gemini Models"), paragraph(@"Weekly Limit Remaining"), paragraph(reset),
        paragraph(@"84%"), paragraph(@"unrelated footer"), paragraph(@"Five Hour Limit Remaining 36%"),
        title(@"Claude and GPT models"), group(@[paragraph(@"Weekly Limit Remaining"), paragraph(@"50%")]),
        paragraph(@"Five Hour Limit Remaining"), paragraph(@"next reset"), paragraph(@"0%")
    ];
    id section = group(rows);
    if (delayQuotaRows) {
        loadingSection = section;
        loadedRows = rows;
        loadingSection[@"AXChildren"] = @[];
        rowsReadyAt = NSProcessInfo.processInfo.systemUptime + 0.55;
    }
    return wrap(group(@[modelsHeading, title(@"Plan"), paragraph(@"Your plan:"),
                        paragraph(@"Google AI Pro"), section]), 2);
}

static id profile(void) {
    profileNode = node(@"AXButton", @"", @[paragraph(@"Example"), paragraph(@"fixture@example.test")]);
    return profileNode;
}

static NSMutableDictionary *pageSlot;
static id settingsPanel(BOOL split, id page) {
    pageSlot = group(@[page]);
    NSArray *controls = @[title(@"Settings"), group(@[control(@"General")]),
                          group(@[control(@"Models")]), profile()];
    id panes = split ? group(@[group(controls), pageSlot]) : group([controls arrayByAddingObject:pageSlot]);
    return node(@"AXGroup", @"Settings", @[control(@"Close"), wrap(panes, 2)]);
}

static id sidebarTree(void) {
    id sidebar = node(@"AXGroup", @"Sidebar", @[
        node(@"AXLink", @"New Conversation", @[]), control(@"Automations"), control(@"Settings")
    ]);
    NSMutableDictionary *conversation = node(@"AXGroup", @"Conversation", @[node(@"AXTextArea", @"", @[])]);
    conversation[@"private"] = @YES;
    return group(@[sidebar, conversation]);
}

static NSMutableDictionary *window;
static NSMutableArray *presses;
static BOOL overlayLayout;
static BOOL cancelOnOpen;
static BOOL takeOverOnModels;

static AXError simulatePress(AXUIElementRef ref, CFStringRef action) {
    NSCAssert(CFEqual(action, kAXPressAction), @"Unexpected AX action");
    NSString *name = value(ref, kAXDescriptionAttribute);
    [presses addObject:name];
    if ([name isEqual:@"Settings"]) {
        id panel = settingsPanel(YES, group(@[title(@"General")]));
        if (overlayLayout) {
            // Chromium keeps the entire conversation view mounted underneath a
            // sibling modal, and the leading workspace path still finds Sidebar.
            panel = group(@[wrap(sidebarTree(), 2), wrap(panel, 1)]);
        }
        window[@"AXChildren"] = windowTree(panel);
        if (cancelOnOpen) emuse_antigravity_desktop_cancel();
    } else if ([name isEqual:@"Models"]) {
        pageSlot[@"AXChildren"] = @[quotaPage()];
        if (takeOverOnModels) {
            targetApp.active = YES;
            SimulatedWorkspace.sharedWorkspace.frontmostApplication = targetApp;
        }
    } else if ([name isEqual:@"Close"]) {
        window[@"AXChildren"] = windowTree(sidebarTree());
    } else {
        NSCAssert([name isEqual:@"Refresh quota and credits data"], @"Unexpected control");
    }
    return kAXErrorSuccess;
}

static NSDictionary *readTree(int mode, id app, id current) {
    ReadBudget budget = {atomic_load(&generation), uptime() + 5, mode ? 16000u : 4200u};
    return readWindow(&budget, (NSRunningApplication *)(id)targetApp, mode, app, current);
}

static void assertSample(NSDictionary *result) {
    NSCAssert([result[@"status"] isEqual:@"sample"], @"Expected live sample");
    NSCAssert([result[@"email"] isEqual:@"fixture@example.test"], @"Missing profile");
    NSCAssert([result[@"planText"] isEqual:@"Your plan: Google AI Pro"], @"Wrong plan");
    NSArray *groups = result[@"groups"];
    NSCAssert(groups.count == 2, @"Wrong group count");
    NSCAssert([groups[0][@"rows"] count] == 2 && [groups[1][@"rows"] count] == 2, @"Wrong row count");
    NSString *weekly = groups[0][@"rows"][0];
    NSCAssert([weekly containsString:@"fully refresh"] && [weekly hasSuffix:@"84%"], @"Split row parsing");
    NSCAssert([groups[1][@"rows"][1] hasSuffix:@"0%"], @"Missing exhausted quota");
}

int main(void) {
    @autoreleasepool {
        targetApp = [SimulatedApp new];
        targetApp.processIdentifier = 100;
        SimulatedWorkspace.sharedWorkspace.frontmostApplication = [SimulatedApp new];
        presses = [NSMutableArray array];
        window = node(@"AXWindow", @"", @[]);
        NSDictionary *app = @{@"AXFocusedWindow":window};
        for (NSNumber *split in @[@NO, @YES]) {
            window[@"AXChildren"] = windowTree(settingsPanel(split.boolValue, quotaPage()));
            assertSample(readTree(0, app, window));
        }
        changeProfileDuringRead = YES;
        NSCAssert([readTree(0, app, window)[@"status"] isEqual:@"waiting"], @"Ambiguous account switch");
        changeProfileDuringRead = NO;
        profileNode[@"AXChildren"] = @[];
        profileNode[@"AXDescription"] = @"Account";
        NSCAssert([readTree(0, app, window)[@"status"] isEqual:@"waiting"], @"Missing email is inconclusive");
        profileNode[@"AXDescription"] = @"Sign in with Google";
        NSCAssert([readTree(0, app, window)[@"status"] isEqual:@"signed-out"], @"Visible signed-out state");

        window[@"AXChildren"] = windowTree(settingsPanel(YES, group(@[title(@"Appearance")])));
        NSCAssert([readTree(1, app, window)[@"status"] isEqual:@"settings-in-use"], @"User's Settings page");
        window[@"AXChildren"] = windowTree(sidebarTree());
        NSCAssert([readTree(0, app, window)[@"status"] isEqual:@"sidebar"], @"Passive sidebar");
        NSCAssert(presses.count == 0, @"Passive or unrelated tab triggered navigation");
        overlayLayout = YES;
        assertSample(readTree(1, app, window));
        NSArray *sequence = @[@"Settings", @"Models", @"Refresh quota and credits data", @"Close"];
        NSCAssert([presses isEqual:sequence], @"Refresh and restore action sequence");
        NSCAssert([readTree(0, app, window)[@"status"] isEqual:@"sidebar"], @"Failed to return to sidebar");

        [presses removeAllObjects];
        id panel = settingsPanel(YES, quotaPage());
        id peers = group(@[wrap(sidebarTree(), 2), wrap(panel, 1)]);
        window[@"AXChildren"] = windowTree(peers);
        assertSample(readTree(0, app, window));
        NSCAssert(presses.count == 0, @"Already-open overlay must remain intact");
        // Simulate Chromium exposing a focused button in an overlay while its
        // window's enumerable wrapper tree still presents only the workspace.
        NSMutableDictionary *focus = [@{@"AXRole": @"AXButton", @"AXParent": @{@"AXRole": @"AXGroup", @"AXParent": panel},
                     @"AXWindow": window} mutableCopy];
        window[@"AXChildren"] = windowTree(sidebarTree());
        NSDictionary *focusedApp = @{@"AXFocusedWindow":window, @"AXFocusedUIElement":focus};
        assertSample(readTree(0, focusedApp, window));
        focus[@"AXWindow"] = node(@"AXWindow", @"Other", @[]);
        NSCAssert([readTree(0, focusedApp, window)[@"status"] isEqual:@"sidebar"], @"Foreign window focus");
        cancelOnOpen = YES;
        NSCAssert([readTree(1, app, window)[@"status"] isEqual:@"busy"], @"Expected cancelled read");
        NSArray *cancelSequence = @[@"Settings", @"Close"];
        NSCAssert([presses isEqual:cancelSequence], @"Failed to restore immediately after cancel");

        cancelOnOpen = NO;
        [presses removeAllObjects];
        delayQuotaRows = YES;
        assertSample(readTree(2, app, window));
        NSCAssert(sawLoading, @"Must observe an account before its quota rows are ready");
        delayQuotaRows = NO;
        NSArray *automatic = @[@"Settings", @"Models", @"Close"];
        NSCAssert([presses isEqual:automatic], @"Background sync reads the existing quota");

        [presses removeAllObjects];
        takeOverOnModels = YES;
        NSCAssert([readTree(1, app, window)[@"status"] isEqual:@"busy"], @"Foreground takeover during manual read");
        NSArray *interrupted = @[@"Settings", @"Models"];
        NSCAssert([presses isEqual:interrupted], @"Navigated after foreground takeover");
        assertSample(readTree(0, app, window));
        window[@"AXChildren"] = windowTree(sidebarTree());
        NSCAssert([readTree(2, app, window)[@"status"] isEqual:@"sidebar"], @"Foreground background sync");
        NSCAssert([presses isEqual:interrupted], @"Background sync changed the foreground view");

        NSMutableDictionary *selfWindow = node(@"AXApplication", @"", @[]);
        // A fake AXApplication of the same role avoids a retain cycle.
        id application = node(@"AXApplication", @"", @[]);
        selfWindow[@"AXFocusedWindow"] = application;
        selfWindow[@"AXMainWindow"] = application;
        selfWindow[@"AXWindows"] = @[application];
        ReadBudget budget = {atomic_load(&generation), uptime() + 5, 4200};
        NSCAssert(!activeWindow(&budget, selfWindow), @"AXApplication is not an AXWindow");
        NSCAssert([readTree(0, selfWindow, nil)[@"status"] isEqual:@"window-unavailable"], @"No visible window");
    }
    return 0;
}
