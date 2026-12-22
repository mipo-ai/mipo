#import <AppKit/AppKit.h>
#import <ApplicationServices/ApplicationServices.h>
#import <CoreGraphics/CoreGraphics.h>
#import <CoreMedia/CoreMedia.h>
#import <CoreVideo/CoreVideo.h>
#import <Foundation/Foundation.h>
#import <ImageIO/ImageIO.h>
#import <ScreenCaptureKit/ScreenCaptureKit.h>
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

static BOOL wants_all_windows(NSArray<NSString *> *names, NSArray<NSString *> *bundleIds) {
    if (names.count == 0 && bundleIds.count == 0) return YES;
    for (NSString *n in names) {
        NSString *l = n.lowercaseString;
        if ([l isEqualToString:@"*"] || [l isEqualToString:@"desktop"] || [l isEqualToString:@"all"]) {
            return YES;
        }
    }
    return NO;
}

static NSArray<NSRunningApplication *> *find_running_apps(NSArray<NSString *> *names, NSArray<NSString *> *bundleIds) {
    NSMutableArray<NSRunningApplication *> *matched = [NSMutableArray array];
    NSMutableSet<NSNumber *> *seen = [NSMutableSet set];
    NSArray<NSRunningApplication *> *running = [NSWorkspace sharedWorkspace].runningApplications;

    if (wants_all_windows(names, bundleIds)) {
        for (NSRunningApplication *app in running) {
            if (app.activationPolicy == NSApplicationActivationPolicyRegular) {
                [matched addObject:app];
            }
        }
        return matched;
    }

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
            if (out.count >= 32) break;
        }
        CFRelease(infoArr);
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
    usleep(18000);
    if (up) { CGEventSetFlags(up, flags); CGEventPost(kCGHIDEventTap, up); CFRelease(up); }
    if (src) CFRelease(src);
}

static void type_unicode_text(NSString *text) {
    if (text.length == 0) return;
    CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
    NSUInteger len = text.length;
    NSUInteger idx = 0;
    while (idx < len) {
        NSUInteger chunk = MIN((NSUInteger)20, len - idx);
        UniChar buf[20];
        [text getCharacters:buf range:NSMakeRange(idx, chunk)];
        CGEventRef down = CGEventCreateKeyboardEvent(src, 0, true);
        CGEventRef up = CGEventCreateKeyboardEvent(src, 0, false);
        if (down) {
            CGEventKeyboardSetUnicodeString(down, chunk, buf);
            CGEventPost(kCGHIDEventTap, down);
            CFRelease(down);
        }
        if (up) {
            CGEventKeyboardSetUnicodeString(up, chunk, buf);
            CGEventPost(kCGHIDEventTap, up);
            CFRelease(up);
        }
        usleep(12000);
        idx += chunk;
    }
    if (src) CFRelease(src);
}

static void paste_text_via_clipboard(NSString *text) {
    if (text.length == 0) return;
    if (text.length <= 160 && [text rangeOfString:@"\n"].location == NSNotFound) {
        type_unicode_text(text);
        return;
    }
    NSPasteboard *pb = [NSPasteboard generalPasteboard];
    NSString *prev = [pb stringForType:NSPasteboardTypeString];
    [pb clearContents];
    [pb setString:text forType:NSPasteboardTypeString];
    usleep(30000);
    post_key_combo((CGKeyCode)9, kCGEventFlagMaskCommand);
    usleep(70000);
    if (prev) {
        [pb clearContents];
        [pb setString:prev forType:NSPasteboardTypeString];
    }
}

static BOOL live_ax_probe_uncached(void) {
    // Query tccd/AX without prompting and verify SystemWide AX element access directly
    // so a stale in-process CGPreflightPostEventAccess() negative cache on macOS 15/26/27
    // never blocks input after the user grants permission in System Settings.
    NSDictionary *noPrompt = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @NO};
    if (AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)noPrompt)) {
        return YES;
    }
    AXUIElementRef sysWide = AXUIElementCreateSystemWide();
    if (!sysWide) return NO;
    CFTypeRef focused = NULL;
    AXError axErr = AXUIElementCopyAttributeValue(sysWide, kAXFocusedApplicationAttribute, &focused);
    if (focused) CFRelease(focused);
    CFRelease(sysWide);
    return axErr != kAXErrorAPIDisabled && axErr != kAXErrorCannotComplete;
}

// Fast in-memory ScreenCaptureKit (macOS 14.0+) single-frame GPU capture — zero subprocesses, zero temp disk I/O!
static BOOL can_post_input_events(void) {
    if (AXIsProcessTrusted() || CGPreflightPostEventAccess()) {
        return YES;
    }
    return live_ax_probe_uncached();
}

static NSDictionary *ax_required_error(void) {
    return @{
        @"ok": @NO,
        @"code": @"ACCESSIBILITY_REQUIRED",
        @"permissionNeeded": @YES,
        @"permissionPane": @"accessibility",
        @"adhocSigned": @(is_adhoc_signed_internal()),
        @"detail": @"目标 Mac 未授予 MIPO HUB「辅助功能 / 设备控制和数据访问」权限，无法模拟键鼠操作。请点击右侧「打开授权设置」勾选 MIPO AI（更新版本或刚开启后若仍提示，请重新开关一次并重启目标 Mac 上的 MIPO HUB）。"
    };
}

static CGRect display_bounds_for_index(int display_index) {
    CGDirectDisplayID ids[16];
    uint32_t count = 0;
    if (CGGetActiveDisplayList(16, ids, &count) != kCGErrorSuccess || count == 0) {
        return CGDisplayBounds(CGMainDisplayID());
    }
    if (display_index < 0) {
        CGRect uni = CGDisplayBounds(ids[0]);
        for (uint32_t i = 1; i < count; ++i) {
            uni = CGRectUnion(uni, CGDisplayBounds(ids[i]));
        }
        return uni;
    }
    if ((uint32_t)display_index < count) {
        return CGDisplayBounds(ids[display_index]);
    }
    return CGDisplayBounds(ids[0]);
}

static SCShareableContent *sck_cached_content(BOOL force_refresh) API_AVAILABLE(macos(14.0)) {
    static SCShareableContent *cachedContent = nil;
    static CFAbsoluteTime cachedAt = 0;
    id lockObj = [NSProcessInfo processInfo];
    CFAbsoluteTime now = CFAbsoluteTimeGetCurrent();
    @synchronized(lockObj) {
        if (force_refresh) {
            cachedContent = nil;
            cachedAt = 0;
            return nil;
        }
        if (!CGPreflightScreenCaptureAccess()) {
            cachedContent = nil;
            cachedAt = 0;
            return nil;
        }
        if (cachedContent && (now - cachedAt) < 15.0) {
            return cachedContent;
        }
    }
    __block SCShareableContent *fresh = nil;
    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    [SCShareableContent getShareableContentExcludingDesktopWindows:NO
                                               onScreenWindowsOnly:YES
                                                 completionHandler:^(SCShareableContent *content, NSError *error) {
        if (!error && content) {
            fresh = content;
        }
        dispatch_semaphore_signal(sem);
    }];
    dispatch_time_t deadline = dispatch_time(DISPATCH_TIME_NOW, (int64_t)(2.5 * NSEC_PER_SEC));
    dispatch_semaphore_wait(sem, deadline);
    if (fresh) {
        @synchronized(lockObj) {
            cachedContent = fresh;
            cachedAt = CFAbsoluteTimeGetCurrent();
        }
    }
    return fresh;
}

API_AVAILABLE(macos(14.0))
@interface MipoSckStreamSession : NSObject <SCStreamOutput, SCStreamDelegate> {
    SCStream *_stream;
    dispatch_queue_t _sampleQueue;
    CGImageRef _latestFrame;
    CFAbsoluteTime _latestFrameAt;
    CFAbsoluteTime _lastConsumerAt;
    NSString *_targetKey;
    BOOL _running;
    BOOL _failed;
}
+ (instancetype)shared;
- (CGImageRef)captureFrameForWindow:(uint32_t)targetWid maxWidth:(int)maxWidth displayIndex:(int)displayIndex;
- (void)stopStream;
@end

API_AVAILABLE(macos(14.0))
@implementation MipoSckStreamSession

+ (instancetype)shared {
    static MipoSckStreamSession *inst = nil;
    static dispatch_once_t onceToken;
    dispatch_once(&onceToken, ^{
        inst = [[MipoSckStreamSession alloc] init];
    });
    return inst;
}

- (instancetype)init {
    self = [super init];
    if (self) {
        _sampleQueue = dispatch_queue_create("com.mipo.remote.sck.samples", DISPATCH_QUEUE_SERIAL);
        _latestFrame = NULL;
        _latestFrameAt = 0;
        _lastConsumerAt = 0;
        _targetKey = nil;
        _running = NO;
        _failed = NO;
    }
    return self;
}

- (void)dealloc {
    [self stopStream];
}

- (void)clearLatestFrameLocked {
    if (_latestFrame) {
        CGImageRelease(_latestFrame);
        _latestFrame = NULL;
    }
    _latestFrameAt = 0;
}

- (void)stopStream {
    SCStream *toStop = nil;
    @synchronized(self) {
        toStop = _stream;
        _stream = nil;
        _targetKey = nil;
        _running = NO;
        _failed = NO;
        [self clearLatestFrameLocked];
    }
    if (toStop) {
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [toStop stopCaptureWithCompletionHandler:^(NSError * _Nullable error) {
            (void)error;
            dispatch_semaphore_signal(sem);
        }];
        dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(1.2 * NSEC_PER_SEC)));
    }
}

- (void)stream:(SCStream *)stream didOutputSampleBuffer:(CMSampleBufferRef)sampleBuffer ofType:(SCStreamOutputType)type {
    (void)stream;
    if (type != SCStreamOutputTypeScreen || !sampleBuffer || !CMSampleBufferIsValid(sampleBuffer)) {
        return;
    }
    CVImageBufferRef imageBuffer = CMSampleBufferGetImageBuffer(sampleBuffer);
    if (!imageBuffer) {
        return;
    }
    CVPixelBufferLockBaseAddress(imageBuffer, kCVPixelBufferLock_ReadOnly);
    size_t w = CVPixelBufferGetWidth(imageBuffer);
    size_t h = CVPixelBufferGetHeight(imageBuffer);
    size_t bpr = CVPixelBufferGetBytesPerRow(imageBuffer);
    void *base = CVPixelBufferGetBaseAddress(imageBuffer);
    CGImageRef copied = NULL;
    if (base && w > 0 && h > 0 && bpr >= w * 4) {
        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGBitmapInfo bi = (CGBitmapInfo)(kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
        CGContextRef ctx = CGBitmapContextCreate(NULL, w, h, 8, w * 4, cs, bi);
        if (ctx) {
            CGDataProviderRef provider = CGDataProviderCreateWithData(NULL, base, bpr * h, NULL);
            if (provider) {
                CGImageRef srcImg = CGImageCreate(w, h, 8, 32, bpr, cs, bi, provider, NULL, false, kCGRenderingIntentDefault);
                if (srcImg) {
                    CGContextDrawImage(ctx, CGRectMake(0, 0, (CGFloat)w, (CGFloat)h), srcImg);
                    copied = CGBitmapContextCreateImage(ctx);
                    CGImageRelease(srcImg);
                }
                CGDataProviderRelease(provider);
            }
            CGContextRelease(ctx);
        }
        CGColorSpaceRelease(cs);
    }
    CVPixelBufferUnlockBaseAddress(imageBuffer, kCVPixelBufferLock_ReadOnly);

    if (copied) {
        BOOL shouldAutoStop = NO;
        @synchronized(self) {
            if (_running) {
                if (_latestFrame) CGImageRelease(_latestFrame);
                _latestFrame = copied;
                _latestFrameAt = CFAbsoluteTimeGetCurrent();
                if (_lastConsumerAt > 0 && (_latestFrameAt - _lastConsumerAt) > 35.0) {
                    shouldAutoStop = YES;
                }
            } else {
                CGImageRelease(copied);
            }
        }
        if (shouldAutoStop) {
            dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY, 0), ^{
                [self stopStream];
            });
        }
    }
}

- (void)stream:(SCStream *)stream didStopWithError:(NSError *)error {
    (void)error;
    @synchronized(self) {
        if (_stream == stream) {
            _stream = nil;
            _running = NO;
            _failed = YES;
        }
    }
}

- (BOOL)ensureStreamForWindow:(uint32_t)targetWid maxWidth:(int)maxWidth displayIndex:(int)displayIndex outFilter:(SCContentFilter * __autoreleasing *)outFilter outConfig:(SCStreamConfiguration * __autoreleasing *)outConfig {
    NSString *key = [NSString stringWithFormat:@"%u:%d:%d", targetWid, displayIndex, maxWidth];
    @synchronized(self) {
        _lastConsumerAt = CFAbsoluteTimeGetCurrent();
        if (_running && _stream && !_failed && [_targetKey isEqualToString:key]) {
            return YES;
        }
    }

    // Tear down any previous target stream before starting a fresh persistent SCStream.
    [self stopStream];

    SCShareableContent *content = sck_cached_content(NO);
    if (!content) {
        return NO;
    }
    SCContentFilter *filter = nil;
    CGFloat srcW = 1280.0;
    CGFloat srcH = 720.0;

    if (targetWid > 0) {
        for (SCWindow *w in content.windows) {
            if (w.windowID == targetWid) {
                filter = [[SCContentFilter alloc] initWithDesktopIndependentWindow:w];
                srcW = MAX(1.0, w.frame.size.width);
                srcH = MAX(1.0, w.frame.size.height);
                break;
            }
        }
    }
    if (!filter && targetWid == 0 && content.displays.count > 0) {
        NSUInteger idx = (displayIndex >= 0 && (NSUInteger)displayIndex < content.displays.count)
            ? (NSUInteger)displayIndex
            : 0;
        SCDisplay *disp = content.displays[idx];
        filter = [[SCContentFilter alloc] initWithDisplay:disp excludingWindows:@[]];
        srcW = MAX(1.0, (CGFloat)disp.width);
        srcH = MAX(1.0, (CGFloat)disp.height);
    }
    if (!filter) {
        sck_cached_content(YES);
        return NO;
    }

    SCStreamConfiguration *cfg = [[SCStreamConfiguration alloc] init];
    CGFloat dstW = srcW;
    CGFloat dstH = srcH;
    if (maxWidth > 0 && dstW > (CGFloat)maxWidth) {
        dstH = MAX(1.0, dstH * ((CGFloat)maxWidth / dstW));
        dstW = (CGFloat)maxWidth;
    }
    cfg.width = MAX((size_t)2, (size_t)dstW);
    cfg.height = MAX((size_t)2, (size_t)dstH);
    cfg.pixelFormat = kCVPixelFormatType_32BGRA;
    cfg.minimumFrameInterval = CMTimeMake(1, 15);
    cfg.queueDepth = 3;
    cfg.showsCursor = YES;
    cfg.scalesToFit = YES;

    if (outFilter) *outFilter = filter;
    if (outConfig) *outConfig = cfg;

    SCStream *stream = [[SCStream alloc] initWithFilter:filter configuration:cfg delegate:self];
    NSError *addErr = nil;
    if (![stream addStreamOutput:self type:SCStreamOutputTypeScreen sampleHandlerQueue:_sampleQueue error:&addErr] || addErr) {
        return NO;
    }

    @synchronized(self) {
        _stream = stream;
        _targetKey = key;
        _running = YES;
        _failed = NO;
        _lastConsumerAt = CFAbsoluteTimeGetCurrent();
        [self clearLatestFrameLocked];
    }

    __block BOOL startOk = NO;
    dispatch_semaphore_t sem = dispatch_semaphore_create(0);
    [stream startCaptureWithCompletionHandler:^(NSError * _Nullable err) {
        startOk = (err == nil);
        dispatch_semaphore_signal(sem);
    }];
    dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(2.5 * NSEC_PER_SEC)));

    if (!startOk) {
        @synchronized(self) {
            if (_stream == stream) {
                _stream = nil;
                _targetKey = nil;
                _running = NO;
                _failed = YES;
            }
        }
        return NO;
    }
    return YES;
}

- (CGImageRef)captureFrameForWindow:(uint32_t)targetWid maxWidth:(int)maxWidth displayIndex:(int)displayIndex {
    if (!CGPreflightScreenCaptureAccess()) {
        [self stopStream];
        return NULL;
    }
    SCContentFilter *filter = nil;
    SCStreamConfiguration *cfg = nil;
    if (![self ensureStreamForWindow:targetWid maxWidth:maxWidth displayIndex:displayIndex outFilter:&filter outConfig:&cfg]) {
        return NULL;
    }

    // Fast path: return latest frame already buffered by the persistent SCStream (zero new TCC checks).
    for (int i = 0; i < 16; i++) {
        @synchronized(self) {
            _lastConsumerAt = CFAbsoluteTimeGetCurrent();
            if (_latestFrame) {
                return CGImageRetain(_latestFrame);
            }
            if (!_running || _failed) {
                break;
            }
        }
        usleep(40000);
    }

    // Cold-start fallback for completely static screens before the first SCStream frame arrives.
    if (filter && cfg) {
        __block CGImageRef oneShot = NULL;
        dispatch_semaphore_t sem = dispatch_semaphore_create(0);
        [SCScreenshotManager captureImageWithFilter:filter
                                      configuration:cfg
                                  completionHandler:^(CGImageRef sampleImg, NSError *capErr) {
            if (!capErr && sampleImg) {
                oneShot = CGImageRetain(sampleImg);
            }
            dispatch_semaphore_signal(sem);
        }];
        dispatch_semaphore_wait(sem, dispatch_time(DISPATCH_TIME_NOW, (int64_t)(2.5 * NSEC_PER_SEC)));
        if (oneShot) {
            @synchronized(self) {
                if (_running && !_latestFrame) {
                    _latestFrame = CGImageRetain(oneShot);
                    _latestFrameAt = CFAbsoluteTimeGetCurrent();
                }
            }
            return oneShot;
        }
    }
    return NULL;
}

@end

static CGImageRef capture_via_sck(uint32_t targetWid, int max_width, int display_index) {
    if (@available(macOS 14.0, *)) {
        return [[MipoSckStreamSession shared] captureFrameForWindow:targetWid maxWidth:max_width displayIndex:display_index];
    }
    return NULL;
}

void mipo_host_mac_stop_stream(void) {
    @autoreleasepool {
        if (@available(macOS 14.0, *)) {
            [[MipoSckStreamSession shared] stopStream];
        }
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

void mipo_host_remote_free_str(char *p) {
    if (p) free(p);
}

char *mipo_host_mac_os_info(void) {
    @autoreleasepool {
        NSOperatingSystemVersion v = [NSProcessInfo processInfo].operatingSystemVersion;
        NSString *ver = [NSString stringWithFormat:@"%ld.%ld.%ld", (long)v.majorVersion, (long)v.minorVersion, (long)v.patchVersion];
        BOOL screenOk = CGPreflightScreenCaptureAccess();
        return dup_json_obj(@{
            @"major": @((int)v.majorVersion),
            @"version": ver,
            @"axGranted": @(can_post_input_events() ? YES : NO),
            @"screenGranted": @(screenOk ? YES : NO),
            @"adhocSigned": @(is_adhoc_signed_internal() ? YES : NO)
        });
    }
}

int mipo_host_mac_open_privacy_settings(const char *pane_c, int prompt_ax) {
    @autoreleasepool {
        NSString *pane = pane_c ? [[NSString stringWithUTF8String:pane_c] lowercaseString] : @"accessibility";
        if ([pane isEqualToString:@"accessibility"] && prompt_ax && !can_post_input_events()) {
            // Note: intentionally omit CGRequestPostEventAccess() here because calling it
            // permanently poisons SkyLight's in-process CGPreflightPostEventAccess() cache
            // to NO on macOS 15/26/27 even after the user enables Accessibility.
            NSDictionary *opts = @{(__bridge NSString *)kAXTrustedCheckOptionPrompt: @YES};
            AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)opts);
        } else if ([pane isEqualToString:@"screen"] && prompt_ax && !CGPreflightScreenCaptureAccess()) {
            CGRequestScreenCaptureAccess();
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

char *mipo_host_mac_list_displays(void) {
    @autoreleasepool {
        CGDirectDisplayID ids[16];
        uint32_t count = 0;
        if (CGGetActiveDisplayList(16, ids, &count) != kCGErrorSuccess || count == 0) {
            CGRect b = CGDisplayBounds(CGMainDisplayID());
            return dup_json_obj(@[@{
                @"index": @0,
                @"id": @((unsigned int)CGMainDisplayID()),
                @"name": @"主显示器",
                @"x": @((int)b.origin.x),
                @"y": @((int)b.origin.y),
                @"width": @((int)b.size.width),
                @"height": @((int)b.size.height),
                @"primary": @YES
            }]);
        }
        CGDirectDisplayID mainId = CGMainDisplayID();
        NSMutableArray<NSDictionary *> *out = [NSMutableArray arrayWithCapacity:count];
        for (uint32_t i = 0; i < count; ++i) {
            CGRect b = CGDisplayBounds(ids[i]);
            BOOL isPrimary = (ids[i] == mainId);
            [out addObject:@{
                @"index": @((int)i),
                @"id": @((unsigned int)ids[i]),
                @"name": isPrimary ? [NSString stringWithFormat:@"显示器 %u (主屏)", i + 1] : [NSString stringWithFormat:@"显示器 %u", i + 1],
                @"x": @((int)b.origin.x),
                @"y": @((int)b.origin.y),
                @"width": @((int)b.size.width),
                @"height": @((int)b.size.height),
                @"primary": @(isPrimary)
            }];
        }
        return dup_json_obj(out);
    }
}

char *mipo_host_mac_list_windows(const char *names_json, const char *bundles_json) {
    @autoreleasepool {
        NSArray *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
        return dup_json_obj(wins);
    }
}

char *mipo_host_mac_focus_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c) {
    @autoreleasepool {
        NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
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

char *mipo_host_mac_capture_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, int max_width, int quality, int desktop_fallback, int display_index) {
    @autoreleasepool {
        // Never fall through to /usr/sbin/screencapture or SCK when TCC Screen Recording is not granted:
        // doing so causes macOS to repeatedly pop the Screen Recording consent dialog on every poll.
        if (!CGPreflightScreenCaptureAccess()) {
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": @"CAPTURE_UNAVAILABLE",
                @"permissionNeeded": @YES,
                @"permissionPane": @"screen",
                @"adhocSigned": @(is_adhoc_signed_internal()),
                @"detail": @"当前 macOS 未授予录屏权限，无法抓取画面（请授权一次 MIPO HUB 录屏权限；若是本地源码自编译版本，请运行 scripts/macos-setup-local-codesign.sh 固定签名以避免重编后重复弹窗）"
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
        NSString *backend = @"sck_stream";
        BOOL hasSck = NO;
        if (@available(macOS 14.0, *)) {
            hasSck = YES;
        }

        if (!desktop_fallback) {
            NSArray<NSDictionary *> *wins = list_windows_internal(names, bundles);
            NSDictionary *target = pick_window(wins, wid, wt);
            if (target) {
                uint32_t cgWid = (uint32_t)[target[@"id"] unsignedIntValue];
                if (cgWid > 0) {
                    if (hasSck) {
                        cgImg = capture_via_sck(cgWid, max_width, display_index);
                    } else {
                        backend = @"screencapture";
                        cgImg = capture_via_screencapture(cgWid);
                    }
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
            if (hasSck) {
                backend = @"sck_stream";
                cgImg = capture_via_sck(0, max_width, display_index);
            } else {
                backend = @"screencapture";
                cgImg = capture_via_screencapture(0);
            }
            CGRect db = display_bounds_for_index(display_index);
            outWinId = @"desktop";
            outWinTitle = @"Desktop";
            bounds = @{
                @"x": @((int)db.origin.x),
                @"y": @((int)db.origin.y),
                @"width": @((int)db.size.width),
                @"height": @((int)db.size.height)
            };
        }
        if (!cgImg) {
            BOOL granted = CGPreflightScreenCaptureAccess();
            return dup_json_obj(@{
                @"ok": @NO,
                @"code": granted ? @"CAPTURE_TRANSIENT_EMPTY" : @"CAPTURE_UNAVAILABLE",
                @"permissionNeeded": @(!granted),
                @"permissionPane": @"screen",
                @"adhocSigned": @(is_adhoc_signed_internal()),
                @"detail": granted
                    ? @"ScreenCaptureKit 画面会话正在初始化，请稍候重试"
                    : @"当前 macOS 未授予录屏权限，无法抓取画面（切换到「Agent 对话」或「远程终端」模式无需录屏权限）"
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

        size_t thW = dstW < 160 ? (dstW < 16 ? 16 : dstW) : 160;
        size_t thH = dstW > 0 ? (size_t)((double)dstH * ((double)thW / (double)dstW)) : 16;
        if (thH < 1) thH = 1;
        NSMutableData *grayBuf = [NSMutableData dataWithLength:thW * thH];
        CGColorSpaceRef gcs = CGColorSpaceCreateDeviceGray();
        CGContextRef gctx = CGBitmapContextCreate(grayBuf.mutableBytes, thW, thH, 8, thW, gcs, (CGBitmapInfo)kCGImageAlphaNone);
        CGContextDrawImage(gctx, CGRectMake(0, 0, thW, thH), scaled);
        CGContextRelease(gctx);
        CGColorSpaceRelease(gcs);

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
            @"captureBackend": backend,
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

char *mipo_host_mac_click_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, double nx, double ny, const char *button_c, int focus_first, int display_index) {
    @autoreleasepool {
        if (!can_post_input_events()) {
            return dup_json_obj(ax_required_error());
        }
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        CGPoint pt = CGPointZero;
        NSString *matchedApp = @"Desktop";
        NSString *outWinId = @"desktop";
        NSString *outWinTitle = @"Desktop";

        if ([wid isEqualToString:@"desktop"]) {
            CGRect mainBounds = display_bounds_for_index(display_index);
            pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
        } else {
            NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
            NSDictionary *target = pick_window(wins, wid, wt);
            if (!target) {
                CGRect mainBounds = display_bounds_for_index(display_index);
                pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
            } else {
                if (focus_first) {
                    NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:[target[@"pid"] intValue]];
                    if (app) { [app activateWithOptions:NSApplicationActivateIgnoringOtherApps]; usleep(70000); }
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
        if (mv) {
            CGEventPost(kCGHIDEventTap, mv);
            CFRelease(mv);
            usleep(8000);
        }
        int clicks = isDouble ? 2 : 1;
        for (int c = 1; c <= clicks; ++c) {
            CGEventRef e1 = CGEventCreateMouseEvent(src, dn, pt, mb);
            CGEventRef e2 = CGEventCreateMouseEvent(src, up, pt, mb);
            if (e1) {
                CGEventSetIntegerValueField(e1, kCGMouseEventClickState, c);
                CGEventPost(kCGHIDEventTap, e1);
                CFRelease(e1);
            }
            usleep(18000);
            if (e2) {
                CGEventSetIntegerValueField(e2, kCGMouseEventClickState, c);
                CGEventPost(kCGHIDEventTap, e2);
                CFRelease(e2);
            }
            if (c < clicks) usleep(28000);
        }
        if (src) CFRelease(src);
        return dup_json_obj(@{@"ok": @YES, @"matchedApp": matchedApp, @"windowId": outWinId, @"windowTitle": outWinTitle});
    }
}

char *mipo_host_mac_mouse_event(int display_index, const char *kind_c, double nx, double ny, const char *button_c) {
    @autoreleasepool {
        if (!can_post_input_events()) {
            return dup_json_obj(ax_required_error());
        }
        CGRect bounds = display_bounds_for_index(display_index);
        CGPoint pt = CGPointMake(bounds.origin.x + bounds.size.width * nx, bounds.origin.y + bounds.size.height * ny);
        NSString *kind = kind_c ? [[NSString stringWithUTF8String:kind_c] lowercaseString] : @"move";
        NSString *btn = button_c ? [[NSString stringWithUTF8String:button_c] lowercaseString] : @"left";
        BOOL isRight = [btn isEqualToString:@"right"];
        BOOL isMiddle = [btn isEqualToString:@"middle"];
        CGMouseButton mb = isRight ? kCGMouseButtonRight : (isMiddle ? kCGMouseButtonCenter : kCGMouseButtonLeft);
        CGEventType evType = kCGEventMouseMoved;
        if ([kind isEqualToString:@"down"]) {
            evType = isRight ? kCGEventRightMouseDown : (isMiddle ? kCGEventOtherMouseDown : kCGEventLeftMouseDown);
        } else if ([kind isEqualToString:@"up"]) {
            evType = isRight ? kCGEventRightMouseUp : (isMiddle ? kCGEventOtherMouseUp : kCGEventLeftMouseUp);
        } else if ([kind isEqualToString:@"drag"]) {
            evType = isRight ? kCGEventRightMouseDragged : (isMiddle ? kCGEventOtherMouseDragged : kCGEventLeftMouseDragged);
        }
        CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
        CGEventRef ev = CGEventCreateMouseEvent(src, evType, pt, mb);
        if (ev) {
            CGEventPost(kCGHIDEventTap, ev);
            CFRelease(ev);
        }
        if (src) CFRelease(src);
        return dup_json_obj(@{@"ok": @YES, @"matchedApp": @"Desktop", @"windowId": @"desktop", @"windowTitle": @"Desktop"});
    }
}

char *mipo_host_mac_clipboard_get(void) {
    @autoreleasepool {
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        NSString *str = [pb stringForType:NSPasteboardTypeString] ?: @"";
        if (str.length > 65536) {
            str = [str substringToIndex:65536];
        }
        return dup_json_obj(@{@"ok": @YES, @"text": str});
    }
}

char *mipo_host_mac_clipboard_set(const char *text_c) {
    @autoreleasepool {
        NSString *text = text_c ? [NSString stringWithUTF8String:text_c] : @"";
        if (text.length > 65536) {
            text = [text substringToIndex:65536];
        }
        NSPasteboard *pb = [NSPasteboard generalPasteboard];
        [pb clearContents];
        BOOL ok = [pb setString:text forType:NSPasteboardTypeString];
        return dup_json_obj(@{@"ok": @(ok ? YES : NO), @"length": @(text.length)});
    }
}

char *mipo_host_mac_scroll_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, double nx, double ny, int dx, int dy, int display_index) {
    @autoreleasepool {
        if (!can_post_input_events()) {
            return dup_json_obj(ax_required_error());
        }
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        CGPoint pt = CGPointZero;
        NSString *matchedApp = @"Desktop";
        NSString *outWinId = @"desktop";
        NSString *outWinTitle = @"Desktop";
        if ([wid isEqualToString:@"desktop"]) {
            CGRect mainBounds = display_bounds_for_index(display_index);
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
                CGRect mainBounds = display_bounds_for_index(display_index);
                pt = CGPointMake(mainBounds.origin.x + mainBounds.size.width * nx, mainBounds.origin.y + mainBounds.size.height * ny);
            }
        }
        CGEventSourceRef src = CGEventSourceCreate(kCGEventSourceStateHIDSystemState);
        CGEventRef mv = CGEventCreateMouseEvent(src, kCGEventMouseMoved, pt, kCGMouseButtonLeft);
        if (mv) { CGEventPost(kCGHIDEventTap, mv); CFRelease(mv); }
        CGEventRef sc = CGEventCreateScrollWheelEvent(src, kCGScrollEventUnitPixel, 2, dy, dx);
        if (sc) { CGEventPost(kCGHIDEventTap, sc); CFRelease(sc); }
        if (src) CFRelease(src);
        return dup_json_obj(@{@"ok": @YES, @"matchedApp": matchedApp, @"windowId": outWinId, @"windowTitle": outWinTitle});
    }
}

static void dispatch_key_mode(NSString *mode, NSString *text, int auto_submit) {
    NSString *m = mode.lowercaseString;
    if ([m isEqualToString:@"focus"]) return;
    if ([m isEqualToString:@"enter"] || [m isEqualToString:@"return"]) { post_key_combo(36, 0); return; }
    if ([m isEqualToString:@"escape"] || [m isEqualToString:@"esc"]) { post_key_combo(53, 0); return; }
    if ([m isEqualToString:@"tab"]) { post_key_combo(48, 0); return; }
    if ([m isEqualToString:@"backspace"]) { post_key_combo(51, 0); return; }
    if ([m isEqualToString:@"space"]) { post_key_combo(49, 0); return; }
    if ([m isEqualToString:@"delete"]) { post_key_combo(117, 0); return; }
    if ([m isEqualToString:@"up"]) { post_key_combo(126, 0); return; }
    if ([m isEqualToString:@"down"]) { post_key_combo(125, 0); return; }
    if ([m isEqualToString:@"left"]) { post_key_combo(123, 0); return; }
    if ([m isEqualToString:@"right"]) { post_key_combo(124, 0); return; }
    if ([m isEqualToString:@"home"]) { post_key_combo(115, 0); return; }
    if ([m isEqualToString:@"end"]) { post_key_combo(119, 0); return; }
    if ([m isEqualToString:@"pageup"]) { post_key_combo(116, 0); return; }
    if ([m isEqualToString:@"pagedown"]) { post_key_combo(121, 0); return; }
    if ([m isEqualToString:@"new_chat"]) { post_key_combo(45, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"cmd+enter"]) { post_key_combo(36, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"ctrl+c"]) { post_key_combo(8, kCGEventFlagMaskControl); return; }
    if ([m isEqualToString:@"copy"] || [m isEqualToString:@"cmd+c"]) { post_key_combo(8, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"paste"] || [m isEqualToString:@"cmd+v"] || [m isEqualToString:@"ctrl+v"]) { post_key_combo(9, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"cut"] || [m isEqualToString:@"cmd+x"] || [m isEqualToString:@"ctrl+x"]) { post_key_combo(7, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"select_all"] || [m isEqualToString:@"cmd+a"] || [m isEqualToString:@"ctrl+a"]) { post_key_combo(0, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"undo"] || [m isEqualToString:@"cmd+z"] || [m isEqualToString:@"ctrl+z"]) { post_key_combo(6, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"redo"] || [m isEqualToString:@"cmd+shift+z"] || [m isEqualToString:@"ctrl+y"]) { post_key_combo(6, kCGEventFlagMaskCommand | kCGEventFlagMaskShift); return; }
    if ([m isEqualToString:@"save"] || [m isEqualToString:@"cmd+s"] || [m isEqualToString:@"ctrl+s"]) { post_key_combo(1, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"switch_app"] || [m isEqualToString:@"alt+tab"] || [m isEqualToString:@"cmd+tab"]) { post_key_combo(48, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"close_window"] || [m isEqualToString:@"alt+f4"] || [m isEqualToString:@"cmd+w"]) { post_key_combo(13, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"win"] || [m isEqualToString:@"meta"] || [m isEqualToString:@"spotlight"]) { post_key_combo(49, kCGEventFlagMaskCommand); return; }
    if ([m isEqualToString:@"show_desktop"]) { post_key_combo(103, 0); return; }
    if ([m isEqualToString:@"lock_screen"]) { post_key_combo(12, kCGEventFlagMaskCommand | kCGEventFlagMaskControl); return; }
    if (text.length > 0) {
        paste_text_via_clipboard(text);
        if (auto_submit) { usleep(35000); post_key_combo(36, 0); }
    }
}

char *mipo_host_mac_send_window(const char *names_json, const char *bundles_json, const char *win_id_c, const char *win_title_c, const char *mode_c, const char *text_c, int auto_submit, int click_anchor, double ax, double ay) {
    @autoreleasepool {
        if (!can_post_input_events()) {
            return dup_json_obj(ax_required_error());
        }
        NSString *wid = win_id_c ? [NSString stringWithUTF8String:win_id_c] : @"";
        NSString *wt = win_title_c ? [NSString stringWithUTF8String:win_title_c] : @"";
        NSDictionary *target = nil;
        if (![wid isEqualToString:@"desktop"]) {
            NSArray<NSDictionary *> *wins = list_windows_internal(parse_str_array(names_json), parse_str_array(bundles_json));
            target = pick_window(wins, wid, wt);
            if (target) {
                NSRunningApplication *app = [NSRunningApplication runningApplicationWithProcessIdentifier:[target[@"pid"] intValue]];
                if (app) { [app activateWithOptions:NSApplicationActivateIgnoringOtherApps]; usleep(70000); }
                if (click_anchor && ax >= 0.0 && ax <= 1.0 && ay >= 0.0 && ay <= 1.0) {
                    NSDictionary *b = target[@"bounds"];
                    CGPoint pt = CGPointMake([b[@"x"] doubleValue] + [b[@"width"] doubleValue] * ax, [b[@"y"] doubleValue] + [b[@"height"] doubleValue] * ay);
                    CGEventRef e1 = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseDown, pt, kCGMouseButtonLeft);
                    CGEventRef e2 = CGEventCreateMouseEvent(NULL, kCGEventLeftMouseUp, pt, kCGMouseButtonLeft);
                    CGEventPost(kCGHIDEventTap, e1); usleep(18000); CGEventPost(kCGHIDEventTap, e2);
                    CFRelease(e1); CFRelease(e2);
                    usleep(45000);
                }
            }
        }
        NSString *mode = mode_c ? [NSString stringWithUTF8String:mode_c] : @"text";
        NSString *txt = text_c ? [NSString stringWithUTF8String:text_c] : @"";
        if ([mode isEqualToString:@"key"]) {
            dispatch_key_mode(txt, @"", 0);
        } else {
            dispatch_key_mode(@"paste", txt, auto_submit);
        }
        return dup_json_obj(@{
            @"ok": @YES,
            @"matchedApp": target ? (target[@"appName"] ?: @"") : @"Desktop",
            @"windowId": target ? (target[@"id"] ?: @"") : @"desktop",
            @"windowTitle": target ? (target[@"title"] ?: @"") : @"Desktop"
        });
    }
}

char *mipo_host_mac_gui_inject(const char *names_json, const char *bundles_json, const char *text_c, const char *key_mode_c, int auto_submit) {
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
        usleep(70000);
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

char *mipo_host_mac_inspect_dialogs(const char *names_json, const char *bundles_json) {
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

char *mipo_host_mac_click_dialog(const char *names_json, const char *bundles_json, const char *button_c, const char *dialog_title_c) {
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
