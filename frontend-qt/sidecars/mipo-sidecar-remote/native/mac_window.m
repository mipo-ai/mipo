#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <CoreGraphics/CoreGraphics.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <Security/Security.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static char *dup_json_obj(id obj) {
    if (!obj) return strdup("{}");
    NSError *err = nil;
    NSData *data = [NSJSONSerialization dataWithJSONObject:obj options:0 error:&err];
    if (!data || err) return strdup("{}");
    NSString *s = [[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding];
    return strdup(s ? s.UTF8String : "{}");
}

static NSArray<NSString *> *parse_str_array(const char *json_str) {
    if (!json_str || !*json_str) return @[];
    NSData *d = [NSData dataWithBytes:json_str length:strlen(json_str)];
    id obj = [NSJSONSerialization JSONObjectWithData:d options:0 error:nil];
    if (![obj isKindOfClass:[NSArray class]]) return @[];
    NSMutableArray<NSString *> *out = [NSMutableArray array];
    for (id item in (NSArray *)obj) {
        if ([item isKindOfClass:[NSString class]]) {
            NSString *t = [(NSString *)item stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
            if (t.length > 0) [out addObject:t];
        }
    }
    return out;
}

static BOOL is_adhoc_signed_internal(void) {
    SecCodeRef selfCode = NULL;
    if (SecCodeCopySelf(kSecCSDefaultFlags, &selfCode) != errSecSuccess || !selfCode) return NO;
    CFDictionaryRef info = NULL;
    BOOL adhoc = NO;
    if (SecCodeCopySigningInformation(selfCode, kSecCSSigningInformation, &info) == errSecSuccess && info) {
        NSNumber *flags = ((__bridge NSDictionary *)info)[(__bridge NSString *)kSecCodeInfoFlags];
        if (flags && (flags.unsignedIntValue & kSecCodeSignatureAdhoc)) adhoc = YES;
        CFRelease(info);
    }
    CFRelease(selfCode);
    return adhoc;
}

static NSArray<NSRunningApplication *> *find_running_apps(NSArray<NSString *> *names, NSArray<NSString *> *bundleIds) {
    NSMutableArray<NSRunningApplication *> *matched = [NSMutableArray array];
    NSMutableSet<NSNumber *> *seen = [NSMutableSet set];
    NSArray<NSRunningApplication *> *running = [NSWorkspace sharedWorkspace].runningApplications;

    for (NSString *bid in bundleIds) {
        for (NSRunningApplication *app in running) {
            if (app.bundleIdentifier && [app.bundleIdentifier caseInsensitiveCompare:bid] == NSOrderedSame) {
                NSNumber *k = @(app.processIdentifier);
                if (![seen containsObject:k]) { [seen addObject:k]; [matched addObject:app]; }
            }
        }
    }
    for (NSString *name in names) {
        NSString *clean = name.lowercaseString;
        for (NSRunningApplication *app in running) {
            NSString *loc = app.localizedName ? app.localizedName.lowercaseString : @"";
            NSString *bname = app.bundleURL ? app.bundleURL.URLByDeletingPathExtension.lastPathComponent.lowercaseString : @"";
            NSString *ename = app.executableURL ? app.executableURL.lastPathComponent.lowercaseString : @"";
            if ([loc isEqualToString:clean] || [bname isEqualToString:clean] || [ename isEqualToString:clean]) {
                NSNumber *k = @(app.processIdentifier);
                if (![seen containsObject:k]) { [seen addObject:k]; [matched addObject:app]; }
            }
        }
    }
    return matched;
}

static NSURL *find_installed_bundle_url(NSArray<NSString *> *names, NSArray<NSString *> *bundleIds) {
    NSWorkspace *ws = [NSWorkspace sharedWorkspace];
    for (NSString *bid in bundleIds) {
        NSURL *u = [ws URLForApplicationWithBundleIdentifier:bid];
        if (u) return u;
    }
    NSArray<NSString *> *roots = @[@"/Applications", [NSHomeDirectory() stringByAppendingPathComponent:@"Applications"]];
    NSFileManager *fm = [NSFileManager defaultManager];
    for (NSString *root in roots) {
        for (NSString *name in names) {
            NSString *b = [name.lowercaseString hasSuffix:@".app"] ? name : [name stringByAppendingString:@".app"];
            NSString *full = [root stringByAppendingPathComponent:b];
            if ([fm fileExistsAtPath:full]) return [NSURL fileURLWithPath:full];
        }
    }
    return nil;
}

static NSString *ax_copy_str(AXUIElementRef elem, CFStringRef attr) {
    if (!elem) return @"";
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(elem, attr, &val) != kAXErrorSuccess || !val) return @"";
    NSString *out = @"";
    if (CFGetTypeID(val) == CFStringGetTypeID()) {
        out = [(__bridge NSString *)val stringByTrimmingCharactersInSet:[NSCharacterSet whitespaceAndNewlineCharacterSet]];
    }
    CFRelease(val);
    return out;
}

static BOOL ax_copy_rect(AXUIElementRef win, CGRect *outRect) {
    CFTypeRef posRef = NULL, szRef = NULL;
    if (AXUIElementCopyAttributeValue(win, kAXPositionAttribute, &posRef) != kAXErrorSuccess || !posRef) return NO;
    if (AXUIElementCopyAttributeValue(win, kAXSizeAttribute, &szRef) != kAXErrorSuccess || !szRef) {
        CFRelease(posRef);
        return NO;
    }
    CGPoint pt = CGPointZero;
    CGSize sz = CGSizeZero;
    BOOL ok = (CFGetTypeID(posRef) == AXValueGetTypeID() && AXValueGetValue((AXValueRef)posRef, kAXValueTypeCGPoint, &pt))
           && (CFGetTypeID(szRef) == AXValueGetTypeID() && AXValueGetValue((AXValueRef)szRef, kAXValueTypeCGSize, &sz));
    CFRelease(posRef);
    CFRelease(szRef);
    if (ok && outRect) *outRect = CGRectMake(pt.x, pt.y, sz.width, sz.height);
    return ok;
}

static NSArray<NSDictionary *> *list_windows_internal(NSArray<NSString *> *names, NSArray<NSString *> *bundleIds) {
    NSArray<NSRunningApplication *> *apps = find_running_apps(names, bundleIds);
    if (apps.count == 0) return @[];

    NSMutableDictionary<NSNumber *, NSRunningApplication *> *pidMap = [NSMutableDictionary dictionary];
    for (NSRunningApplication *a in apps) pidMap[@(a.processIdentifier)] = a;

    NSMutableArray<NSDictionary *> *out = [NSMutableArray array];
    CFArrayRef infoArr = CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements, kCGNullWindowID);
    if (infoArr) {
        for (NSDictionary *dict in (__bridge NSArray *)infoArr) {
            NSNumber *pidNum = dict[(id)kCGWindowOwnerPID];
            NSRunningApplication *app = pidMap[pidNum];
            if (!app) continue;
            NSNumber *layer = dict[(id)kCGWindowLayer];
            if (layer && layer.intValue != 0) continue;
            NSDictionary *bounds = dict[(id)kCGWindowBounds];
            double x = [bounds[@"X"] doubleValue];
            double y = [bounds[@"Y"] doubleValue];
            double w = [bounds[@"Width"] doubleValue];
            double h = [bounds[@"Height"] doubleValue];
            if (w < 80 || h < 80) continue;
            NSString *title = dict[(id)kCGWindowName] ?: @"";
            NSString *appName = app.localizedName ?: (dict[(id)kCGWindowOwnerName] ?: @"");
            NSNumber *wid = dict[(id)kCGWindowNumber];
            [out addObject:@{
                @"id": [NSString stringWithFormat:@"%u", wid.unsignedIntValue],
                @"title": title.length > 0 ? title : appName,
                @"appName": appName,
                @"pid": @(app.processIdentifier),
                @"focused": @(app.isActive && out.count == 0),
                @"bounds": @{@"x": @((int)x), @"y": @((int)y), @"width": @((int)w), @"height": @((int)h)}
            }];
        }
        CFRelease(infoArr);
    }

    if (out.count == 0 && AXIsProcessTrusted()) {
        for (NSRunningApplication *app in apps) {
            AXUIElementRef appElem = AXUIElementCreateApplication(app.processIdentifier);
            if (!appElem) continue;
            CFTypeRef winsRef = NULL;
            if (AXUIElementCopyAttributeValue(appElem, kAXWindowsAttribute, &winsRef) == kAXErrorSuccess && winsRef) {
                if (CFGetTypeID(winsRef) == CFArrayGetTypeID()) {
                    CFArrayRef wins = (CFArrayRef)winsRef;
                    CFIndex n = CFArrayGetCount(wins);
                    for (CFIndex i = 0; i < n && i < 16; ++i) {
                        AXUIElementRef w = (AXUIElementRef)CFArrayGetValueAtIndex(wins, i);
                        CGRect r = CGRectZero;
                        if (!ax_copy_rect(w, &r) || r.size.width < 80 || r.size.height < 80) continue;
                        NSString *title = ax_copy_str(w, kAXTitleAttribute);
                        NSString *appName = app.localizedName ?: @"";
                        [out addObject:@{
                            @"id": [NSString stringWithFormat:@"ax:%d:%ld", app.processIdentifier, (long)i],
                            @"title": title.length > 0 ? title : appName,
                            @"appName": appName,
                            @"pid": @(app.processIdentifier),
                            @"focused": @(app.isActive && i == 0),
                            @"bounds": @{@"x": @((int)r.origin.x), @"y": @((int)r.origin.y), @"width": @((int)r.size.width), @"height": @((int)r.size.height)}
                        }];
                    }
                }
                CFRelease(winsRef);
            }
            CFRelease(appElem);
        }
    }
    return out;
}

static NSDictionary *pick_window(NSArray<NSDictionary *> *wins, NSString *winId, NSString *winTitle) {
    if (wins.count == 0) return nil;
    if (winId.length > 0) {
        for (NSDictionary *w in wins) {
            if ([w[@"id"] isEqualToString:winId]) return w;
        }
    }
    if (winTitle.length > 0) {
        NSString *low = winTitle.lowercaseString;
        for (NSDictionary *w in wins) {
            NSString *t = [(NSString *)w[@"title"] lowercaseString];
            if ([t isEqualToString:low] || [t containsString:low]) return w;
        }
    }
    return wins[0];
}

static void post_key_combo(CGKeyCode key, CGEventFlags flags) {
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    CGEventRef down = CGEventCreateKeyboardEvent(src, key, true);
    CGEventRef up = CGEventCreateKeyboardEvent(src, key, false);
    if (down) { CGEventSetFlags(down, flags); CGEventPost(kCGHIDEventTap, down); CFRelease(down); }
    usleep(22000);
    if (up) { CGEventSetFlags(up, flags); CGEventPost(kCGHIDEventTap, up); CFRelease(up); }
    if (src) CFRelease(src);
}

static void paste_text_via_clipboard(NSString *text) {
    if (text.length == 0) return;
    NSPasteboard *pb = [NSPasteboard generalPasteboard];
    NSString *prev = [pb stringForType:NSPasteboardTypeString];
    [pb clearContents];
    [pb setString:text forType:NSPasteboardTypeString];
    usleep(35000);
    post_key_combo((CGKeyCode)9, kCGEventFlagMaskCommand); // Cmd+V
    usleep(80000);
    if (prev) {
        [pb clearContents];
        [pb setString:prev forType:NSPasteboardTypeString];
    }
}

void mipo_remote_free_str(char *p) {
    if (p) free(p);
}

char *mipo_mac_os_info(void) {
    @autoreleasepool {
        NSOperatingSystemVersion v = [NSProcessInfo processInfo].operatingSystemVersion;
        NSString *ver = [NSString stringWithFormat:@"%ld.%ld.%ld", (long)v.majorVersion, (long)v.minorVersion, (long)v.patchVersion];
        return dup_json_obj(@{
            @"major": @((int)v.majorVersion),
            @"version": ver,
            @"axGranted": @(AXIsProcessTrusted() ? YES : NO),
            @"adhocSigned": @(is_adhoc_signed_internal() ? YES : NO)
        });
    }
}

int mipo_mac_open_privacy_settings(const char *pane_c, int prompt_ax) {
    @autoreleasepool {
        NSString *pane = pane_c ? [[NSString stringWithUTF8String:pane_c] lowercaseString] : @"accessibility";
        if ([pane isEqualToString:@"accessibility"] && prompt_ax) {
            NSDictionary *opts = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
            AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)opts);
        }
        NSString *urlStr = @"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";
        if ([pane isEqualToString:@"automation"]) {
            urlStr = @"x-apple.systempreferences:com.apple.preference.security?Privacy_Automation";
        } else if ([pane isEqualToString:@"screen"]) {
            urlStr = @"x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
        }
        NSURL *u = [NSURL URLWithString:urlStr];
        return [[NSWorkspace sharedWorkspace] openURL:u] ? 1 : 0;
    }
}

char *mipo_mac_list_windows(const char *names_json, const char *bundles_json) {
    @autoreleasepool {
        NSArray *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
        return dup_json_obj(wins);
    }
}

char *mipo_mac_front_window_title(const char *names_json, const char *bundles_json) {
    @autoreleasepool {
        NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
        if (wins.count == 0) return strdup("");
        NSString *t = wins[0][@"title"] ?: @"";
        return strdup(t.UTF8String);
    }
}

char *mipo_mac_focus_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c) {
    @autoreleasepool {
        NSArray<NSString *> *names = parse_str_array(names_json);
        NSArray<NSString *> *bundles = parse_str_array(bundles_json);
        NSArray<NSDictionary *> *wins = list_windows_internal(names, bundles);
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        NSDictionary *target = pick_window(wins, wid, wt);
        if (!target) {
            return dup_json_obj(@{@"ok": @NO, @"code": @"TARGET_WINDOW_NOT_FOUND", @"detail": @"未找到目标应用窗口"});
        }
        pid_t pid = [target[@"pid"] intValue];
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:pid];
        if (app) {
            [app activateWithOptions:NSApplicationActivateIgnoringOtherApps];
            usleep(60000);
        }
        return dup_json_obj(@{
            @"ok": @YES,
            @"matchedApp": target[@"appName"] ?: @"",
            @"windowId": target[@"id"] ?: @"",
            @"windowTitle": target[@"title"] ?: @""
        });
    }
}

static CGImageRef capture_via_screencapture(uint32_t cgWid) {
    NSString *tmpPath = [NSTemporaryDirectory() stringByAppendingPathComponent:
        [NSString stringWithFormat:@"mipo-cap-%@.png", [[NSUUID UUID] UUIDString]]];
    NSTask *task = [[NSTask alloc] init];
    task.executableURL = [NSURL fileURLWithPath:@"/usr/sbin/screencapture"];
    if (cgWid > 0) {
        task.arguments = @[@"-x", @"-o", @"-l", [NSString stringWithFormat:@"%u", cgWid], tmpPath];
    } else {
        task.arguments = @[@"-x", tmpPath];
    }
    NSError *err = nil;
    if (![task launchAndReturnError:&err]) return NULL;
    [task waitUntilExit];
    CGImageRef img = NULL;
    if (task.terminationStatus == 0) {
        NSURL *u = [NSURL fileURLWithPath:tmpPath];
        CGImageSourceRef src = CGImageSourceCreateWithURL((__bridge CFURLRef)u, NULL);
        if (src) {
            img = CGImageSourceCreateImageAtIndex(src, 0, NULL);
            CFRelease(src);
        }
    }
    [[NSFileManager defaultManager] removeItemAtPath:tmpPath error:nil];
    return img;
}

char *mipo_mac_capture_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, int max_width, int quality, int desktop_fallback) {
    @autoreleasepool {
        if (!CGPreflightScreenCaptureAccess()) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"CAPTURE_UNAVAILABLE",
                @"permissionNeeded": @YES,
                @"permissionPane": @"screen",
                @"detail": @"当前环境未授予录屏权限，请在「录屏与系统录音」中允许 MIPO HUB（已跳过重复弹窗）"
            });
        }
        NSArray<NSString *> *names = parse_str_array(names_json);
        NSArray<NSString *> *bundles = parse_str_array(bundles_json);
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        CGImageRef cgImg = NULL;
        NSString *scope = @"desktop";
        NSString *outWinId = @"";
        NSString *outWinTitle = @"";
        NSDictionary *bounds = @{};

        if (!desktop_fallback) {
            NSArray<NSDictionary *> *wins = list_windows_internal(names, bundles);
            NSDictionary *target = pick_window(wins, wid, wt);
            if (target) {
                uint32_t cgWid = (uint32_t)[target[@"id"] unsignedIntValue];
                if (cgWid > 0) {
                    cgImg = capture_via_screencapture(cgWid);
                    if (cgImg) {
                        scope = @"window";
                        outWinId = target[@"id"] ?: @"";
                        outWinTitle = target[@"title"] ?: @"";
                        bounds = target[@"bounds"] ?: @{};
                    }
                }
            }
        }
        if (!cgImg) {
            cgImg = capture_via_screencapture(0);
        }
        if (!cgImg) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"CAPTURE_UNAVAILABLE",
                @"permissionNeeded": @YES,
                @"permissionPane": @"screen",
                @"detail": @"当前环境无法抓取目标画面，请在「录屏与系统录音」中允许 MIPO HUB"
            });
        }

        size_t origW = CGImageGetWidth(cgImg);
        size_t origH = CGImageGetHeight(cgImg);
        size_t dstW = origW;
        size_t dstH = origH;
        if (max_width > 0 && (size_t)max_width < origW && origW > 0) {
            dstW = (size_t)max_width;
            dstH = (size_t)((double)origH * ((double)dstW / (double)origW));
            if (dstH < 1) dstH = 1;
        }

        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGContextRef ctx = CGBitmapContextCreate(NULL, dstW, dstH, 8, dstW * 4, cs, (CGBitmapInfo)kCGImageAlphaPremultipliedLast);
        CGContextSetInterpolationQuality(ctx, kCGInterpolationMedium);
        CGContextDrawImage(ctx, CGRectMake(0, 0, dstW, dstH), cgImg);
        CGImageRef scaled = CGBitmapContextCreateImage(ctx);
        CGContextRelease(ctx);
        CGColorSpaceRelease(cs);
        CGImageRelease(cgImg);

        // Compute 160px grayscale thumbnail for perceptual hash
        size_t thW = dstW < 160 ? (dstW < 16 ? 16 : dstW) : 160;
        size_t thH = dstW > 0 ? (size_t)((double)dstH * ((double)thW / (double)dstW)) : 16;
        if (thH < 1) thH = 1;
        NSMutableData *grayBuf = [NSMutableData dataWithLength:thW * thH];
        CGColorSpaceRef gcs = CGColorSpaceCreateDeviceGray();
        CGContextRef gctx = CGBitmapContextCreate(grayBuf.mutableBytes, thW, thH, 8, thW, gcs, (CGBitmapInfo)kCGImageAlphaNone);
        CGContextDrawImage(gctx, CGRectMake(0, 0, thW, thH), scaled);
        CGContextRelease(gctx);
        CGColorSpaceRelease(gcs);

        // Encode JPEG
        NSMutableData *jpgData = [NSMutableData data];
        CGImageDestinationRef dest = CGImageDestinationCreateWithData((__bridge CFMutableDataRef)jpgData, CFSTR("public.jpeg"), 1, NULL);
        if (dest) {
            NSDictionary *props = @{(__bridge NSString *)kCGImageDestinationLossyCompressionQuality: @((double)quality / 100.0)};
            CGImageDestinationAddImage(dest, scaled, (__bridge CFDictionaryRef)props);
            CGImageDestinationFinalize(dest);
            CFRelease(dest);
        }
        CGImageRelease(scaled);

        if (jpgData.length == 0) {
            return dup_json_obj(@{@"ok": @NO, @"code": @"ENCODE_FAILED", @"detail": @"压缩截图失败"});
        }
        return dup_json_obj(@{
            @"ok": @YES,
            @"captureScope": scope,
            @"windowId": outWinId,
            @"windowTitle": outWinTitle,
            @"windowBounds": bounds,
            @"width": @((int)dstW),
            @"height": @((int)dstH),
            @"jpegBase64": [jpgData base64EncodedStringWithOptions:0],
            @"thumbBase64": [grayBuf base64EncodedStringWithOptions:0]
        });
    }
}

char *mipo_mac_click_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, double nx, double ny, const char *button_c, int focus_first) {
    @autoreleasepool {
        if (!AXIsProcessTrusted() && !CGPreflightPostEventAccess()) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"ACCESSIBILITY_REQUIRED",
                @"permissionNeeded": @YES,
                @"permissionPane": @"accessibility",
                @"adhocSigned": @(is_adhoc_signed_internal()),
                @"detail": @"目标 Mac 未授予「辅助功能」权限，无法模拟鼠标点击。请打开系统设置授予 MIPO 辅助功能权限后重试。"
            });
        }
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        CGPoint pt = CGPointZero;
        NSString *matchedApp = @"Desktop";
        NSString *outWinId = @"desktop";
        NSString *outWinTitle = @"Desktop";

        if ([wid isEqualToString:@"desktop"]) {
            CGRect mainBounds = CGDisplayBounds(CGMainDisplayID());
            pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
        } else {
            NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
            NSDictionary *target = pick_window(wins, wid, wt);
            if (!target) {
                CGRect mainBounds = CGDisplayBounds(CGMainDisplayID());
                pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
            } else {
                if (focus_first) {
                    NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:[target[@"pid"] intValue]];
                    if (app) { [app activateWithOptions:NSApplicationActivateIgnoringOtherApps]; usleep(80000); }
                }
                NSDictionary *b = target[@"bounds"];
                pt = CGPointMake([b[@"x"] doubleValue] + [b[@"width"] doubleValue] * nx, [b[@"y"] doubleValue] + [b[@"height"] doubleValue] * ny);
                matchedApp = target[@"appName"] ?: @"";
                outWinId = target[@"id"] ?: @"";
                outWinTitle = target[@"title"] ?: @"";
            }
        }
        NSString *btn = button_c ? [[NSString stringWithUTF8String:button_c] lowercaseString] : @"left";
        BOOL isRight = [btn isEqualToString:@"right"];
        BOOL isMiddle = [btn isEqualToString:@"middle"];
        BOOL isDouble = [btn isEqualToString:@"double"];
        CGEventType dn = isRight ? kCGEventRightMouseDown : (isMiddle ? kCGEventOtherMouseDown : kCGEventLeftMouseDown);
        CGEventType up = isRight ? kCGEventRightMouseUp : (isMiddle ? kCGEventOtherMouseUp : kCGEventLeftMouseUp);
        CGMouseButton mb = isRight ? kCGMouseButtonRight : (isMiddle ? kCGMouseButtonCenter : kCGMouseButtonLeft);
        CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
        CGEventRef mv = CGEventCreateMouseEvent(src, kCGEventMouseMoved, pt, kCGMouseButtonLeft);
        if (mv) { CGEventPost(kCGHIDEventTap, mv); CFRelease(mv); usleep(8000); }
        int clicks = isDouble ? 2 : 1;
        for (int c = 1; c <= clicks; ++c) {
            CGEventRef e1 = CGEventCreateMouseEvent(src, dn, pt, mb);
            CGEventRef e2 = CGEventCreateMouseEvent(src, up, pt, mb);
            if (e1) { CGEventSetIntegerValueField(e1, kCGMouseEventClickState, c); CGEventPost(kCGHIDEventTap, e1); CFRelease(e1); }
            usleep(20000);
            if (e2) { CGEventSetIntegerValueField(e2, kCGMouseEventClickState, c); CGEventPost(kCGHIDEventTap, e2); CFRelease(e2); }
            if (c < clicks) usleep(30000);
        }
        if (src) CFRelease(src);
        return dup_json_obj(@{@"ok": @YES, @"matchedApp": matchedApp, @"windowId": outWinId, @"windowTitle": outWinTitle});
    }
}

char *mipo_mac_scroll_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, double nx, double ny, int dx, int dy) {
    @autoreleasepool {
        if (!AXIsProcessTrusted() && !CGPreflightPostEventAccess()) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"ACCESSIBILITY_REQUIRED",
                @"permissionNeeded": @YES,
                @"permissionPane": @"accessibility",
                @"adhocSigned": @(is_adhoc_signed_internal()),
                @"detail": @"目标 Mac 未授予「辅助功能」权限，无法模拟鼠标滚轮。"
            });
        }
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        CGPoint pt = CGPointZero;
        NSString *matchedApp = @"Desktop";
        NSString *outWinId = @"desktop";
        NSString *outWinTitle = @"Desktop";
        if ([wid isEqualToString:@"desktop"]) {
            CGRect mainBounds = CGDisplayBounds(CGMainDisplayID());
            pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
        } else {
            NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
            NSDictionary *target = pick_window(wins, wid, wt);
            if (target) {
                NSDictionary *b = target[@"bounds"];
                pt = CGPointMake([b[@"x"] doubleValue] + [b[@"width"] doubleValue] * nx, [b[@"y"] doubleValue] + [b[@"height"] doubleValue] * ny);
                matchedApp = target[@"appName"] ?: @"";
                outWinId = target[@"id"] ?: @"";
                outWinTitle = target[@"title"] ?: @"";
            } else {
                CGRect mainBounds = CGDisplayBounds(CGMainDisplayID());
                pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
            }
        }
        CGEventRef mv = CGEventCreateMouseEvent(NULL, kCGEventMouseMoved, pt, kCGMouseButtonLeft);
        if (mv) { CGEventPost(kCGHIDEventTap, mv); CFRelease(mv); }
        CGEventRef sc = CGEventCreateScrollWheelEvent(NULL, kCGScrollEventUnitPixel, 2, dy, dx);
        if (sc) { CGEventPost(kCGHIDEventTap, sc); CFRelease(sc); }
        return dup_json_obj(@{@"ok": @YES, @"matchedApp": matchedApp, @"windowId": outWinId, @"windowTitle": outWinTitle});
    }
}

static void dispatch_key_mode(NSString *mode, NSString *text, int auto_submit) {
    NSString *m = mode.lowercaseString;
    if ([m isEqualToString:@"focus"]) return;
    if ([m isEqualToString:@"enter"] || [m isEqualToString:@"return"]) { post_key_combo(36, 0); return; }
    if ([m isEqualToString:@"escape"] || [m isEqualToString:@"esc"]) { post_key_combo(53, 0); return; }
    if ([m isEqualToString:@"tab"]) { post_key_combo(48, 0); return; }
    if ([m isEqualToString:@"new_chat"]) { post_key_combo(45, kCGEventFlagMaskCommand); return; } // Cmd+N
    if ([m isEqualToString:@"cmd+enter"]) { post_key_combo(36, kCGEventFlagMaskCommand); return; }
    if (text.length > 0) {
        paste_text_via_clipboard(text);
        if (auto_submit) { usleep(40000); post_key_combo(36, 0); }
    }
}

char *mipo_mac_send_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, const char *mode_c, const char *text_c, int auto_submit, int click_anchor, double ax, double ay) {
    @autoreleasepool {
        if (!AXIsProcessTrusted() && !CGPreflightPostEventAccess()) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"ACCESSIBILITY_REQUIRED",
                @"permissionNeeded": @YES,
                @"permissionPane": @"accessibility",
                @"adhocSigned": @(is_adhoc_signed_internal()),
                @"detail": @"目标 Mac 未授予「辅助功能」权限，无法模拟键盘输入。"
            });
        }
        NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
        NSDictionary *target = pick_window(wins, win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"", win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"");
        if (!target) return dup_json_obj(@{@"ok": @NO, @"code": @"TARGET_WINDOW_NOT_FOUND", @"detail": @"未找到目标应用窗口"});
        NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:[target[@"pid"] intValue]];
        if (app) { [app activateWithOptions:NSApplicationActivateIgnoringOtherApps]; usleep(80000); }
        if (click_anchor && ax >= 0.0 && ax <= 1.0 && ay >= 0.0 && ay <= 1.0) {
            NSDictionary *b = target[@"bounds"];
            CGPoint pt = CGPointMake([b[@"x"] doubleValue] + [b[@"width"] doubleValue] * ax, [b[@"y"] doubleValue] + [b[@"height"] doubleValue] * ay);
            CGEventRef e1 = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, pt, kCGMouseButtonLeft);
            CGEventRef e2 = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp, pt, kCGMouseButtonLeft);
            CGEventPost(kCGHIDEventTap, e1); usleep(20000); CGEventPost(kCGHIDEventTap, e2);
            CFRelease(e1); CFRelease(e2);
            usleep(50000);
        }
        NSString *mode = mode_c ? [NSString stringWithUTF8String:mode_c] : @"text";
        NSString *txt = text_c ? [NSString stringWithUTF8String:text_c] : @"";
        if ([mode isEqualToString:@"key"]) {
            dispatch_key_mode(txt, @"", 0);
        } else {
            dispatch_key_mode(@"paste", txt, auto_submit);
        }
        return dup_json_obj(@{@"ok": @YES, @"matchedApp": target[@"appName"] ?: @"", @"windowId": target[@"id"] ?: @"", @"windowTitle": target[@"title"] ?: @""});
    }
}

char *mipo_mac_gui_inject(const char *names_json, const char *bundles_json, const char *text_c, const char *key_mode_c, int auto_submit) {
    @autoreleasepool {
        NSArray<NSString *> *names = parse_str_array(names_json);
        NSArray<NSString *> *bundles = parse_str_array(bundles_json);
        NSArray<NSRunningApplication *> *running = find_running_apps(names, bundles);
        NSRunningApplication *target = running.firstObject;
        if (!target) {
            NSURL *bundleUrl = find_installed_bundle_url(names, bundles);
            if (!bundleUrl) {
                return dup_json_obj(@{
                    @"ok": @NO,
                    @"code": @"TARGET_APP_NOT_FOUND",
                    @"detail": names.firstObject ?: @"",
                    @"axGranted": @(AXIsProcessTrusted() ? YES : NO),
                    @"adhocSigned": @(is_adhoc_signed_internal() ? YES : NO)
                });
            }
            [[NSWorkspace sharedWorkspace] openApplicationAtURL:bundleUrl configuration:[NSWorkspaceOpenConfiguration configuration] completionHandler:nil];
            usleep(350000);
            target = find_running_apps(names, bundles).firstObject;
            if (!target) {
                return dup_json_obj(@{
                    @"ok": @NO,
                    @"code": @"TARGET_APP_NOT_RUNNING",
                    @"detail": names.firstObject ?: @"",
                    @"axGranted": @(AXIsProcessTrusted() ? YES : NO),
                    @"adhocSigned": @(is_adhoc_signed_internal() ? YES : NO)
                });
            }
        }
        [target activateWithOptions:NSApplicationActivateIgnoringOtherApps];
        usleep(80000);
        NSString *keyMode = key_mode_c ? [NSString stringWithUTF8String:key_mode_c] : @"paste";
        if (![keyMode isEqualToString:@"focus"] && !AXIsProcessTrusted()) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"ACCESSIBILITY_REQUIRED",
                @"matchedApp": target.localizedName ?: @"",
                @"axGranted": @NO,
                @"adhocSigned": @(is_adhoc_signed_internal() ? YES : NO),
                @"detail": @"AXIsProcessTrusted() returned false"
            });
        }
        dispatch_key_mode(keyMode, text_c ? [NSString stringWithUTF8String:text_c] : @"", auto_submit);
        return dup_json_obj(@{
            @"ok": @YES,
            @"matchedApp": target.localizedName ?: @"",
            @"axGranted": @(AXIsProcessTrusted() ? YES : NO)
        });
    }
}

static void collect_ax_buttons(AXUIElementRef elem, NSMutableArray<NSString *> *buttons, int depth) {
    if (!elem || depth > 5 || buttons.count >= 12) return;
    NSString *role = ax_copy_str(elem, kAXRoleAttribute);
    if ([role isEqualToString:@"AXButton"]) {
        NSString *title = ax_copy_str(elem, kAXTitleAttribute);
        if (title.length == 0) title = ax_copy_str(elem, kAXDescriptionAttribute);
        if (title.length > 0 && ![buttons containsObject:title]) [buttons addObject:title];
        return;
    }
    CFTypeRef childrenRef = NULL;
    if (AXUIElementCopyAttributeValue(elem, kAXChildrenAttribute, &childrenRef) == kAXErrorSuccess && childrenRef) {
        if (CFGetTypeID(childrenRef) == CFArrayGetTypeID()) {
            CFArrayRef arr = (CFArrayRef)childrenRef;
            CFIndex n = CFArrayGetCount(arr);
            for (CFIndex i = 0; i < n && i < 40; ++i) {
                collect_ax_buttons((AXUIElementRef)CFArrayGetValueAtIndex(arr, i), buttons, depth + 1);
            }
        }
        CFRelease(childrenRef);
    }
}

char *mipo_mac_inspect_dialogs(const char *names_json, const char *bundles_json) {
    @autoreleasepool {
        if (!AXIsProcessTrusted()) return strdup("[]");
        NSArray<NSRunningApplication *> *apps = find_running_apps(parse_str_array(names_json), parse_str_array(bundles_json));
        NSMutableArray<NSDictionary *> *out = [NSMutableArray array];
        for (NSRunningApplication *app in apps) {
            AXUIElementRef appElem = AXUIElementCreateApplication(app.processIdentifier);
            if (!appElem) continue;
            CFTypeRef winsRef = NULL;
            if (AXUIElementCopyAttributeValue(appElem, kAXWindowsAttribute, &winsRef) == kAXErrorSuccess && winsRef) {
                if (CFGetTypeID(winsRef) == CFArrayGetTypeID()) {
                    CFArrayRef wins = (CFArrayRef)winsRef;
                    CFIndex n = CFArrayGetCount(wins);
                    for (CFIndex i = 0; i < n && i < 10; ++i) {
                        AXUIElementRef w = (AXUIElementRef)CFArrayGetValueAtIndex(wins, i);
                        NSString *subrole = ax_copy_str(w, kAXSubroleAttribute);
                        if ([subrole isEqualToString:@"AXDialog"] || [subrole isEqualToString:@"AXSystemDialog"] || [subrole isEqualToString:@"AXSheet"]) {
                            NSMutableArray<NSString *> *btns = [NSMutableArray array];
                            collect_ax_buttons(w, btns, 0);
                            if (btns.count > 0) {
                                [out addObject:@{
                                    @"title": ax_copy_str(w, kAXTitleAttribute),
                                    @"appName": app.localizedName ?: @"",
                                    @"buttons": btns
                                }];
                            }
                        }
                    }
                }
                CFRelease(winsRef);
            }
            CFRelease(appElem);
        }
        return dup_json_obj(out);
    }
}

static BOOL press_ax_button_named(AXUIElementRef elem, NSString *targetLabel, int depth) {
    if (!elem || depth > 5) return NO;
    NSString *role = ax_copy_str(elem, kAXRoleAttribute);
    if ([role isEqualToString:@"AXButton"]) {
        NSString *title = ax_copy_str(elem, kAXTitleAttribute);
        if (title.length == 0) title = ax_copy_str(elem, kAXDescriptionAttribute);
        if ([title caseInsensitiveCompare:targetLabel] == NSOrderedSame) {
            return AXUIElementPerformAction(elem, kAXPressAction) == kAXErrorSuccess;
        }
        return NO;
    }
    CFTypeRef childrenRef = NULL;
    BOOL clicked = NO;
    if (AXUIElementCopyAttributeValue(elem, kAXChildrenAttribute, &childrenRef) == kAXErrorSuccess && childrenRef) {
        if (CFGetTypeID(childrenRef) == CFArrayGetTypeID()) {
            CFArrayRef arr = (CFArrayRef)childrenRef;
            CFIndex n = CFArrayGetCount(arr);
            for (CFIndex i = 0; i < n && i < 40; ++i) {
                if (press_ax_button_named((AXUIElementRef)CFArrayGetValueAtIndex(arr, i), targetLabel, depth + 1)) {
                    clicked = YES;
                    break;
                }
            }
        }
        CFRelease(childrenRef);
    }
    return clicked;
}

char *mipo_mac_click_dialog(const char *names_json, const char *bundles_json, const char *button_c, const char *dialog_title_c) {
    @autoreleasepool {
        if (!AXIsProcessTrusted()) {
            return dup_json_obj(@{@"ok": @NO, @"code": @"ACCESSIBILITY_REQUIRED", @"detail": @"需要辅助功能权限以点击远程弹框"});
        }
        NSString *btnLabel = button_c ? [NSString stringWithUTF8String:button_c] : @"";
        NSString *dlgTitle = dialog_title_c ? [NSString stringWithUTF8String:dialog_title_c] : @"";
        NSArray<NSRunningApplication *> *apps = find_running_apps(parse_str_array(names_json), parse_str_array(bundles_json));
        for (NSRunningApplication *app in apps) {
            AXUIElementRef appElem = AXUIElementCreateApplication(app.processIdentifier);
            if (!appElem) continue;
            CFTypeRef winsRef = NULL;
            if (AXUIElementCopyAttributeValue(appElem, kAXWindowsAttribute, &winsRef) == kAXErrorSuccess && winsRef) {
                if (CFGetTypeID(winsRef) == CFArrayGetTypeID()) {
                    CFArrayRef wins = (CFArrayRef)winsRef;
                    CFIndex n = CFArrayGetCount(wins);
                    for (CFIndex i = 0; i < n && i < 10; ++i) {
                        AXUIElementRef w = (AXUIElementRef)CFArrayGetValueAtIndex(wins, i);
                        if (dlgTitle.length > 0 && ![ax_copy_str(w, kAXTitleAttribute) containsString:dlgTitle]) continue;
                        if (press_ax_button_named(w, btnLabel, 0)) {
                            CFRelease(winsRef); CFRelease(appElem);
                            return dup_json_obj(@{@"ok": @YES, @"matchedApp": app.localizedName ?: @""});
                        }
                    }
                }
                CFRelease(winsRef);
            }
            CFRelease(appElem);
        }
        return dup_json_obj(@{@"ok": @NO, @"code": @"DIALOG_BUTTON_NOT_FOUND", @"detail": @"未找到匹配的远程弹框按钮"});
    }
}
