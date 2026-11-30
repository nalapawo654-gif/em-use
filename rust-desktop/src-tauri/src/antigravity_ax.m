#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <Foundation/Foundation.h>
#include <pthread.h>
#include <stdatomic.h>
#include <string.h>

// No app activation, keystrokes, clipboard or system-wide AX enumeration. Only
// the target window's sidebar button and the Settings view are used.
static pthread_mutex_t readerLock = PTHREAD_MUTEX_INITIALIZER;
static _Atomic(uint64_t) generation;

void emuse_antigravity_desktop_cancel(void) {
    atomic_fetch_add(&generation, 1);
}

typedef struct {
    uint64_t epoch;
    NSTimeInterval deadline;
    unsigned remaining;
} ReadBudget;

static NSTimeInterval uptime(void) { return NSProcessInfo.processInfo.systemUptime; }

static BOOL available(ReadBudget *b) {
    return b->epoch == atomic_load(&generation) && b->remaining > 0 && uptime() < b->deadline;
}

static AXUIElementRef prepare(ReadBudget *b, id element) {
    if (!element || !available(b)) return NULL;
    AXUIElementRef ref = (__bridge AXUIElementRef)element;
    if (CFGetTypeID(ref) != AXUIElementGetTypeID()) return NULL;
    --b->remaining;
    AXUIElementSetMessagingTimeout(ref, 0.18f);
    return ref;
}

static id attribute(ReadBudget *b, id element, CFStringRef key) {
    AXUIElementRef ref = prepare(b, element);
    if (!ref) return nil;
    CFTypeRef value = NULL;
    if (AXUIElementCopyAttributeValue(ref, key, &value) != kAXErrorSuccess) return nil;
    return CFBridgingRelease(value);
}

static NSArray *children(ReadBudget *b, id element, CFIndex maxCount, BOOL tail) {
    AXUIElementRef ref = prepare(b, element);
    if (!ref) return @[];
    CFIndex start = 0;
    if (tail) {
        CFIndex count = 0;
        if (AXUIElementGetAttributeValueCount(ref, kAXChildrenAttribute, &count) != kAXErrorSuccess) return @[];
        start = MAX(0, count - maxCount);
    }
    CFArrayRef result = NULL;
    if (AXUIElementCopyAttributeValues(ref, kAXChildrenAttribute, start, maxCount, &result) != kAXErrorSuccess) return @[];
    return CFBridgingRelease(result) ?: @[];
}

static NSString *stringValue(id value) {
    if (![value isKindOfClass:NSString.class] || [value length] > 2048) return nil;
    return [value stringByTrimmingCharactersInSet:NSCharacterSet.whitespaceAndNewlineCharacterSet];
}

static NSString *role(ReadBudget *b, id node) {
    return stringValue(attribute(b, node, kAXRoleAttribute));
}

static BOOL isContainer(NSString *r) {
    return [r isEqual:@"AXGroup"] || [r isEqual:@"AXWebArea"] || [r isEqual:@"AXScrollArea"] || [r isEqual:@"AXSplitGroup"] || [r isEqual:@"AXLayoutArea"] || [r isEqual:@"AXSheet"] || [r isEqual:@"AXTabGroup"];
}

static BOOL named(ReadBudget *b, id node, NSArray<NSString *> *names) {
    const CFStringRef keys[] = {kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute};
    for (unsigned i = 0; i < 3; ++i) {
        NSString *text = stringValue(attribute(b, node, keys[i]));
        if (text && [names containsObject:text]) return YES;
    }
    return NO;
}

static NSString *label(ReadBudget *b, id node) {
    const CFStringRef keys[] = {kAXTitleAttribute, kAXDescriptionAttribute, kAXValueAttribute};
    for (unsigned i = 0; i < 3; ++i) {
        NSString *s = stringValue(attribute(b, node, keys[i]));
        if (s.length) return s;
    }
    return @"";
}

// Enumerate peer web areas in the native Electron window without inspecting
// their contents. The first WebArea may be an empty placeholder.
static void collectWebAreas(ReadBudget *b, id node, int depth, NSMutableArray *areas) {
    if (!depth || areas.count >= 8) return;
    for (id child in children(b, node, 12, NO)) {
        NSString *r = role(b, child);
        if ([r isEqual:@"AXWebArea"]) [areas addObject:child];
        else if (isContainer(r)) collectWebAreas(b, child, depth - 1, areas);
    }
}

// Browser accessibility exposes its generic containers' accessible names
// through AXTitle or AXDescription. Never request AXValue inside a workspace
// while looking for structural landmarks: only the Settings view needs values.
static BOOL shellNamed(ReadBudget *b, id node, NSArray *names) {
    for (NSString *key in @[(__bridge NSString *)kAXTitleAttribute, (__bridge NSString *)kAXDescriptionAttribute]) {
        NSString *name = stringValue(attribute(b, node, (__bridge CFStringRef)key));
        if (name && [names containsObject:name]) return YES;
    }
    return NO;
}

static id settingsOverlay(ReadBudget *b, id branch, int depth) {
    if (!depth || !available(b)) return nil;
    if (shellNamed(b, branch, @[@"Settings", @"设置"])) return branch;
    if (shellNamed(b, branch, @[@"Sidebar", @"侧边栏"])) return nil;
    // Only follow structural containers in the outer sibling overlay. Fields,
    // transcripts, links and other document elements are never traversed.
    for (id node in [children(b, branch, 8, NO) reverseObjectEnumerator]) {
        if (!isContainer(role(b, node))) continue;
        id panel = settingsOverlay(b, node, depth - 1);
        if (panel) return panel;
    }
    return nil;
}

// When a Settings control owns focus, its parent chain identifies the modal
// even if the compositor leaves the underlying conversation mounted. Only walk
// upward from buttons; never inspect the contents of the focused control.
static id focusedSettings(ReadBudget *b, id app, id window) {
    id focus = attribute(b, app, kAXFocusedUIElementAttribute);
    NSString *focusRole = role(b, focus);
    if (![focusRole isEqual:@"AXButton"] && ![focusRole isEqual:@"AXRadioButton"]) return nil;
    BOOL sameWindow = [window isEqual:attribute(b, focus, kAXWindowAttribute)];
    id panel = nil;
    id current = focus;
    for (int i = 0; i < 32 && available(b); ++i) {
        id parent = attribute(b, current, kAXParentAttribute);
        if (!parent || [current isEqual:parent]) break;
        if ([parent isEqual:window]) return panel;
        if (!panel && isContainer(role(b, parent)) && shellNamed(b, parent, @[@"Settings", @"设置"])) {
            panel = parent;
            if (sameWindow) return panel;
        }
        current = parent;
    }
    return nil;
}

static id findShell(ReadBudget *b, id app, id window, BOOL *isSettings) {
    id focusedPanel = focusedSettings(b, app, window);
    if (focusedPanel) {
        *isSettings = YES;
        return focusedPanel;
    }
    NSMutableArray *areas = [NSMutableArray array];
    collectWebAreas(b, window, 14, areas);
    id sidebar = nil;
    for (id area in areas) {
        NSMutableArray *outerSiblings = [NSMutableArray array];
        id current = area;
        for (int depth = 0; current && depth < 14; ++depth) {
            NSMutableArray *wrappers = [NSMutableArray array];
            id sidebarHere = nil;
            for (id child in children(b, current, 10, NO)) {
                NSString *r = role(b, child);
                if (!isContainer(r) || [r isEqual:@"AXWebArea"]) continue;
                if (shellNamed(b, child, @[@"Settings", @"设置"])) {
                    *isSettings = YES;
                    return child;
                }
                if (shellNamed(b, child, @[@"Sidebar", @"侧边栏"])) sidebarHere = child;
                [wrappers addObject:child];
            }
            if (sidebarHere) {
                // Prune all peers of Sidebar, including the conversation pane.
                // A modal can be a sibling of an OUTER workspace container.
                sidebar = sidebarHere;
                for (id branch in [outerSiblings reverseObjectEnumerator]) {
                    id panel = settingsOverlay(b, branch, 8);
                    if (panel) {
                        *isSettings = YES;
                        return panel;
                    }
                }
                break;
            }
            current = wrappers.firstObject;
            for (NSUInteger i = 1; i < wrappers.count; ++i) {
                if (outerSiblings.count < 24) [outerSiblings addObject:wrappers[i]];
            }
        }
    }
    *isSettings = NO;
    return sidebar;
}

static id button(ReadBudget *b, NSArray *nodes, NSArray<NSString *> *names) {
    for (id node in nodes) {
        NSString *r = role(b, node);
        if (([r isEqual:@"AXButton"] || [r isEqual:@"AXRadioButton"]) && named(b, node, names)) return node;
    }
    return nil;
}

// Only call this on a Settings heading, a quota row, or a profile button.
// Prefer leaf text: some versions expose one aggregate label on the parent,
// others split the row's label, reset message and percent into separate leaves.
static NSString *rowText(ReadBudget *b, id node, int depth) {
    if (!node || !available(b)) return @"";
    NSString *r = role(b, node);
    if ([r isEqual:@"AXStaticText"] || [r isEqual:@"AXProgressIndicator"] || depth == 0) {
        id value = attribute(b, node, kAXValueAttribute);
        NSString *text = stringValue(value);
        return text.length ? text : label(b, node);
    }
    NSMutableArray *parts = [NSMutableArray array];
    for (id child in children(b, node, 16, NO)) {
        NSString *cr = role(b, child);
        if ([cr isEqual:@"AXTextField"] || [cr isEqual:@"AXTextArea"] || [cr isEqual:@"AXImage"]) continue;
        NSString *part = rowText(b, child, depth - 1);
        if (part.length && ![part isEqual:parts.lastObject]) [parts addObject:part];
    }
    NSString *text = [parts componentsJoinedByString:@" "];
    return text.length ? text : label(b, node);
}

static NSString *emailIn(NSString *text) {
    static NSRegularExpression *regex;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        regex = [NSRegularExpression regularExpressionWithPattern:@"[A-Z0-9.!#$%&'*+/=?^_`{|}~-]+@[A-Z0-9.-]+\\.[A-Z]{2,}" options:NSRegularExpressionCaseInsensitive error:nil];
    });
    NSRange range = [regex rangeOfFirstMatchInString:text options:0 range:NSMakeRange(0, text.length)];
    return range.location != NSNotFound ? [text substringWithRange:range] : nil;
}

static BOOL has(NSString *s, NSString *phrase) {
    return s.length && [s rangeOfString:phrase options:NSCaseInsensitiveSearch].location != NSNotFound;
}

static BOOL isModels(NSString *s) {
    return has(s, @"Models & Usage") || has(s, @"Models and Usage") || has(s, @"模型与用量") || has(s, @"模型和用量");
}

// Chromium sometimes coalesces an anonymous group into its parent. Walk only
// the Settings container's layout wrappers, and test for named controls there.
static id findButton(ReadBudget *b, id root, NSArray *names, int depth) {
    if (!root || depth < 0) return nil;
    NSArray *head = children(b, root, 20, NO);
    id found = button(b, head, names);
    if (found || !depth) return found;
    for (id child in head) {
        NSString *r = role(b, child);
        if (isContainer(r) || [r isEqual:@"AXHeading"]) {
            id match = findButton(b, child, names, depth - 1);
            if (match) return match;
        }
    }
    return nil;
}

static id navigationModels(ReadBudget *b, id section) {
    NSArray *head = children(b, section, 10, NO);
    BOOL hasHeading = NO;
    for (id item in head) {
        if ([role(b,item) isEqual:@"AXHeading"] && named(b,item,@[@"Settings",@"设置"])) { hasHeading=YES; break; }
    }
    if (!hasHeading) return nil;
    return findButton(b, section, @[@"Models", @"模型"], 1);
}

static id settingsLayout(ReadBudget *b, id settings, id __autoreleasing *modelsButton) {
    id current = settings;
    for (int depth=0; current && depth < 9; ++depth) {
        // In the coalesced layout the nav heading/buttons and the page are
        // direct siblings. In Chromium's complete tree they live in two panes.
        id models = navigationModels(b, current);
        if (models) { *modelsButton = models; return current; }
        id leading = nil;
        for (id child in children(b, current, 8, NO)) {
            if (!isContainer(role(b, child))) continue;
            if (!leading) leading = child;
            id modelsInPane = navigationModels(b, child);
            if (modelsInPane && children(b,current,8,NO).count >= 2 && ![current isEqual:settings]) {
                *modelsButton = modelsInPane; return current;
            }
        }
        current = leading;
    }
    return nil;
}

static id pageContainer(ReadBudget *b, id layout) {
    for (id node in [children(b, layout, 4, YES) reverseObjectEnumerator]) {
        if (isContainer(role(b, node))) return node;
    }
    return nil;
}

static id firstHeading(ReadBudget *b, id root, int depth) {
    if (!depth) return nil;
    for (id child in children(b, root, 8, NO)) {
        NSString *r = role(b, child);
        if ([r isEqual:@"AXHeading"]) return child;
        if (isContainer(r)) {
            id heading = firstHeading(b, child, depth-1);
            if (heading) return heading;
        }
    }
    return nil;
}

static NSString *pageHeading(ReadBudget *b, id page) {
    id heading = firstHeading(b, page, 6);
    NSString *title = label(b, heading);
    return title.length ? title : rowText(b, heading, 2);
}

// Only run this traversal inside a verified Models & Usage page. Real Chromium
// trees can split a displayed row across static-text descendants and anonymous
// wrappers; collect those visible leaves in document order.
static void pageEntries(ReadBudget *b, id root, int depth, NSMutableArray *entries) {
    if (!depth || entries.count >= 160) return;
    for (id child in children(b, root, 64, NO)) {
        NSString *r = role(b, child);
        if ([r isEqual:@"AXHeading"]) {
            NSString *title = label(b, child);
            [entries addObject:@[@YES, title.length ? title : rowText(b, child, 2)]];
        } else if ([r isEqual:@"AXStaticText"] || [r isEqual:@"AXProgressIndicator"]) {
            NSString *text = rowText(b, child, 1);
            if (text.length) [entries addObject:@[@NO, text]];
        } else if (isContainer(r)) {
            NSUInteger before = entries.count;
            pageEntries(b, child, depth-1, entries);
            if (before == entries.count) {
                NSString *text = label(b, child);
                if (text.length) [entries addObject:@[@NO, text]];
            }
        }
        if (!available(b) || entries.count >= 160) break;
    }
}

static NSDictionary *status(NSString *value) { return @{@"status":value}; }

static NSString *profileEmail(ReadBudget *b, id layout, id page, BOOL *signedOut) {
    NSString *email = nil;
    // The profile is the button directly preceding the right-hand page. Never
    // infer an identity from documentation links, feedback, or project names.
    NSArray *tail = children(b, layout, 12, YES);
    NSUInteger pageIndex = [tail indexOfObject:page];
    if (pageIndex != NSNotFound && pageIndex > 0) {
        id profile = tail[pageIndex - 1];
        if (isContainer(role(b, profile))) {
            // In the two-pane tree the profile is the final child of the nav pane.
            profile = children(b, profile, 1, YES).lastObject;
        }
        if ([role(b, profile) isEqual:@"AXButton"]) {
            email = emailIn(label(b, profile)) ?: emailIn(rowText(b, profile, 3));
            if (signedOut && !email) *signedOut = named(b, profile, @[@"Sign in", @"Sign in with Google", @"登录", @"使用 Google 账号登录"]);
        }
    }
    return email;
}

static NSDictionary *sample(ReadBudget *b, id layout, id page) {
    BOOL signedOut = NO;
    NSString *email = profileEmail(b, layout, page, &signedOut);
    if (!email) return status(signedOut ? @"signed-out" : @"waiting");
    NSMutableArray *groups = [NSMutableArray array];
    NSMutableArray *rows = nil;
    NSMutableString *pendingRow = nil;
    NSMutableString *plan = [NSMutableString string];
    BOOL inPlan = NO;
    NSMutableArray *entries = [NSMutableArray array];
    pageEntries(b, page, 7, entries);
    for (NSArray *entry in entries) {
        NSString *text = entry[1];
        if ([entry[0] boolValue]) {
            rows = nil;
            pendingRow = nil;
            inPlan = [text caseInsensitiveCompare:@"Plan"] == NSOrderedSame || [text isEqual:@"套餐"];
            if ((has(text, @"models") || has(text,@"模型")) && !isModels(text) && (has(text, @"gemini") || has(text, @"claude") || has(text, @"gpt"))) {
                rows = [NSMutableArray array];
                [groups addObject:@{@"label":text,@"rows":rows}];
            }
        } else if (inPlan && plan.length < 400) {
            if (plan.length || has(text, @"Your plan") || has(text, @"当前套餐")) {
                if (plan.length) [plan appendString:@" "];
                [plan appendString:text];
            }
        } else if (rows) {
            NSString *rowLabel = text.lowercaseString;
            BOOL start = [rowLabel hasPrefix:@"weekly limit"] || [rowLabel hasPrefix:@"five hour limit"] || [rowLabel hasPrefix:@"5 hour limit"] || [rowLabel hasPrefix:@"每周限额"] || [rowLabel hasPrefix:@"5 小时限额"];
            if (start) {
                pendingRow = [text mutableCopy];
                [rows addObject:pendingRow];
            } else if (pendingRow && pendingRow.length < 1200) {
                [pendingRow appendFormat:@" %@",text];
            }
            if (pendingRow && [text rangeOfString:@"[0-9]+(?:\\.[0-9]+)? ?%" options:NSRegularExpressionSearch].location != NSNotFound) pendingRow = nil;
        }
    }
    if (![email isEqual:profileEmail(b, layout, page, NULL)]) return status(@"waiting");
    if (!available(b)) return status(@"busy");
    return @{@"status":@"sample", @"email":email, @"planText":plan, @"groups":groups};
}

static BOOL containsQuotaPercentage(NSDictionary *result) {
    for (NSDictionary *group in result[@"groups"]) {
        for (NSString *row in group[@"rows"]) {
            if ([row hasSuffix:@"%"]) return YES;
        }
    }
    return NO;
}

static id activeWindow(ReadBudget *b, id app) {
    for (id value in @[attribute(b, app, kAXFocusedWindowAttribute) ?: NSNull.null,
                       attribute(b, app, kAXMainWindowAttribute) ?: NSNull.null]) {
        if (value != NSNull.null && [role(b, value) isEqual:@"AXWindow"]) return value;
    }
    // Electron may temporarily return its AXApplication as its own window.
    NSArray *windows = attribute(b, app, kAXWindowsAttribute);
    if ([windows isKindOfClass:NSArray.class]) {
        for (id value in [windows subarrayWithRange:NSMakeRange(0, MIN(windows.count, 8))]) {
            if ([role(b, value) isEqual:@"AXWindow"]) return value;
        }
    }
    return nil;
}

static BOOL isFrontmost(NSRunningApplication *target) {
    return target.active || NSWorkspace.sharedWorkspace.frontmostApplication.processIdentifier == target.processIdentifier;
}

static BOOL mayNavigate(ReadBudget *b, NSRunningApplication *target, int mode, id app, id window) {
    return available(b) && mode != 0 && !target.terminated &&
        (mode != 2 || !isFrontmost(target)) &&
        [window isEqual:activeWindow(b, app)];
}

static BOOL press(ReadBudget *b, id node) {
    AXUIElementRef ref = prepare(b, node);
    return ref && AXUIElementPerformAction(ref, kAXPressAction) == kAXErrorSuccess;
}

// When the user cancels immediately after our Settings press, Chromium may
// still be mounting that panel. Give it a separate bounded cleanup window.
static void restoreSettings(NSRunningApplication *target, int mode, id app, id window,
                            id ownedShell, NSString *initialHeading, BOOL changedTab, BOOL reachedModels) {
    ReadBudget cleanup = {atomic_load(&generation), uptime() + 0.85, 1000};
    while (mayNavigate(&cleanup, target, mode, app, window)) {
        BOOL inSettings = NO;
        id shell = findShell(&cleanup, app, window, &inSettings);
        if (ownedShell && ![shell isEqual:ownedShell]) return;
        if (inSettings && shell) {
            id ignored = nil;
            id layout = settingsLayout(&cleanup, shell, &ignored);
            NSString *heading = pageHeading(&cleanup, pageContainer(&cleanup, layout));
            if (heading.length) {
                // If cancellation happened before observing the opened page,
                // only recognize the newly opened default General page.
                BOOL expected = initialHeading.length ? [heading isEqual:initialHeading]
                        : [@[@"General", @"常规", @"通用"] containsObject:heading];
                if (reachedModels) expected = isModels(heading);
                else if (changedTab && isModels(heading)) expected = YES;
                if (!expected) return;
                id close = button(&cleanup, children(&cleanup, shell, 8, NO), @[@"Close", @"关闭"]);
                if (!close) close = findButton(&cleanup, shell, @[@"Close", @"关闭"], 2);
                if (close && mayNavigate(&cleanup, target, mode, app, window)) press(&cleanup, close);
                return;
            }
        }
        [NSThread sleepForTimeInterval:0.08];
    }
}

static NSDictionary *readWindow(ReadBudget *b, NSRunningApplication *target, int mode, id app, id window) {
    // A manual refresh permits navigation while the app is already in front.
    // If it starts behind another app, switching to Antigravity is a takeover.
    int navigationMode = mode == 1 && target && !isFrontmost(target) ? 2 : mode;
    BOOL inSettings = NO;
    id shell = findShell(b, app, window, &inSettings);
    if (!shell && available(b) && app) {
        // Electron documents this flag for third-party accessibility clients.
        // It requests Chromium's AX tree without activating the window or
        // changing the user's system-wide assistive technology preferences.
        AXUIElementRef ref = prepare(b, app);
        if (ref && AXUIElementSetAttributeValue(ref, CFSTR("AXManualAccessibility"), kCFBooleanTrue) == kAXErrorSuccess) {
            for (int i = 0; i < 8 && !shell && available(b); ++i) {
                [NSThread sleepForTimeInterval:0.10];
                window = activeWindow(b, app);
                if (window) shell = findShell(b, app, window, &inSettings);
            }
        }
    }
    if (!shell) return status(window ? @"waiting" : @"window-unavailable");
    BOOL opened = NO;
    id ownedShell = nil;
    NSString *initialHeading = nil;
    BOOL changedTab = NO;
    BOOL reachedModels = NO;
    @try {
        if (!inSettings) {
            // Antigravity can host external browser views in this same process. Use
            // the app's own sidebar navigation fingerprint before pressing Settings.
            BOOL appNavigation = NO;
            for (id node in children(b, shell, 16, NO)) {
                NSString *r = role(b, node);
                if (([r isEqual:@"AXLink"] || [r isEqual:@"AXButton"]) &&
                    named(b, node, @[@"New Conversation", @"Automations", @"Customizations", @"新建对话", @"自动化", @"自定义"])) {
                    appNavigation = YES;
                    break;
                }
            }
            if (!appNavigation) return status(@"waiting");
            id open = button(b, children(b, shell, 8, YES), @[@"Settings", @"设置"]);
            if (!open) return status(@"waiting");
            if (!mode || (navigationMode == 2 && isFrontmost(target))) return status(@"sidebar");
            if (!mayNavigate(b, target, navigationMode, app, window)) return status(@"busy");
            if (!press(b, open)) return status(@"unavailable");
            opened = YES;
            for (int i = 0; i < 12; ++i) {
                [NSThread sleepForTimeInterval:0.10];
                if (!mayNavigate(b, target, navigationMode, app, window)) return status(@"busy");
                shell = findShell(b, app, window, &inSettings);
                if (shell && inSettings) { ownedShell = shell; break; }
            }
            if (!inSettings || !shell) return status(@"waiting");
        }
        id models = nil;
        id layout = settingsLayout(b, shell, &models);
        id page = layout ? pageContainer(b, layout) : nil;
        initialHeading = page ? pageHeading(b, page) : @"";
        NSString *currentHeading = initialHeading;
        NSDictionary *result = status(@"waiting");
        if (!opened && initialHeading.length && !isModels(initialHeading)) return status(@"settings-in-use");
        reachedModels = isModels(initialHeading);
        if (!isModels(currentHeading) && opened && models && currentHeading.length) {
            if (!mayNavigate(b, target, navigationMode, app, window)) return status(@"busy");
            if (!press(b, models)) return status(@"unavailable");
            changedTab = YES;
            for (int i = 0; i < 12; ++i) {
                [NSThread sleepForTimeInterval:0.10];
                if (!mayNavigate(b, target, navigationMode, app, window)) return status(@"busy");
                BOOL stillSettings = NO;
                id observed = findShell(b, app, window, &stillSettings);
                if (!stillSettings || ![observed isEqual:shell]) return status(@"busy");
                layout = settingsLayout(b, observed, &models);
                page = layout ? pageContainer(b, layout) : nil;
                currentHeading = page ? pageHeading(b, page) : @"";
                if (isModels(currentHeading)) { reachedModels = YES; break; }
                if (currentHeading.length && ![currentHeading isEqual:initialHeading]) return status(@"busy");
            }
        }
        if (isModels(currentHeading)) {
            if (mode == 1) {
                id refresh = findButton(b, page, @[@"Refresh quota and credits data", @"刷新配额和积分数据"], 5);
                if (refresh && mayNavigate(b, target, navigationMode, app, window) && press(b, refresh)) {
                    // This is a read of the app's rendered result, even after asking it
                    // to refresh; the app owns the network request and its freshness.
                    [NSThread sleepForTimeInterval:0.35];
                    BOOL stillSettings = NO;
                    id observed = findShell(b, app, window, &stillSettings);
                    if (!stillSettings || ![observed isEqual:shell]) return status(@"busy");
                    layout = settingsLayout(b, observed, &models);
                    page = layout ? pageContainer(b, layout) : nil;
                    if (!page || !isModels(pageHeading(b, page))) return status(@"busy");
                }
            }
            result = sample(b, layout, page);
            // The profile and Models heading can mount before the quota request
            // finishes. Keep our panel open briefly for the asynchronously rendered rows.
            for (int retry = 0; mode && retry < 6 && [result[@"status"] isEqual:@"sample"]
                    && !containsQuotaPercentage(result); ++retry) {
                const NSTimeInterval delay = 0.20 + retry * 0.12;
                if (!available(b) || uptime() + delay + 0.25 >= b->deadline) break;
                [NSThread sleepForTimeInterval:delay];
                if (!mayNavigate(b, target, navigationMode, app, window)) return status(@"busy");
                BOOL stillSettings = NO;
                id observed = findShell(b, app, window, &stillSettings);
                if (!stillSettings || ![observed isEqual:shell]) return status(@"busy");
                layout = settingsLayout(b, observed, &models);
                page = layout ? pageContainer(b, layout) : nil;
                if (!page || !isModels(pageHeading(b, page))) return status(@"busy");
                result = sample(b, layout, page);
            }
        }
        return available(b) ? result : status(@"busy");
    } @finally {
        if (opened) restoreSettings(target, navigationMode, app, window, ownedShell, initialHeading, changedTab, reachedModels);
    }
}

static char *encoded(NSDictionary *result) {
    NSData *json = [NSJSONSerialization dataWithJSONObject:result options:0 error:nil];
    NSString *string = json ? [[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding] : nil;
    return strdup(string.UTF8String ?: "{\"status\":\"unavailable\"}");
}

char *emuse_antigravity_desktop_read(int mode) {
    @autoreleasepool {
        if (mode < 0 || mode > 2) return encoded(status(@"unavailable"));
        if (pthread_mutex_trylock(&readerLock) != 0) return encoded(status(@"busy"));
        @try {
            uint64_t epoch = atomic_load(&generation);
            NSRunningApplication *target = [NSRunningApplication runningApplicationsWithBundleIdentifier:@"com.google.antigravity"].firstObject;
            if (!target || target.terminated) return encoded(status(@"closed"));
            BOOL trusted = mode == 1 ? AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)@{(__bridge NSString *)kAXTrustedCheckOptionPrompt:@YES}) : AXIsProcessTrusted();
            if (!trusted) return encoded(status(@"permission"));
            ReadBudget budget = {epoch, uptime() + 5.0, mode ? 16000u : 4200u};
            id app = CFBridgingRelease(AXUIElementCreateApplication(target.processIdentifier));
            id window = activeWindow(&budget, app);
            return encoded(readWindow(&budget, target, mode, app, window));
        } @catch (NSException *exception) {
            return encoded(status(@"unavailable"));
        } @finally {
            pthread_mutex_unlock(&readerLock);
        }
    }
}
