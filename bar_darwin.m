//go:build darwin && cgo

#import <Cocoa/Cocoa.h>
#import <CoreGraphics/CoreGraphics.h>

static const CGFloat width = 258, compact = 34, detail = 246;
static NSPanel *bar;
static NSRect host;
static NSPoint grab;
static BOOL expanded, dragging, zh;
static CGFloat rightGap = 22, topGap = 58;
static NSArray<NSString *> *values;
static NSString *const bundle = @"com.openai.codex";

// Coordinates below are in AppKit points, including on Retina displays.
static void position(void) {
    CGFloat height = expanded ? detail : compact;
    CGFloat x = NSMaxX(host) - width - MAX(8, MIN(rightGap, host.size.width - width - 8));
    CGFloat top = NSMaxY(host) - MAX(8, MIN(topGap, host.size.height - height - 8));
    NSRect frame = NSMakeRect(round(x), round(top - height), width, height);
    if (!NSEqualRects(bar.frame, frame)) {
        [bar setFrame:frame display:YES];
        [bar.contentView setNeedsDisplay:YES];
        [bar invalidateShadow];
    }
}

static void text(NSString *s, CGFloat x, CGFloat y, CGFloat w, CGFloat size,
                 NSFontWeight weight, NSColor *ink, BOOL right) {
    NSMutableParagraphStyle *style = [[[NSMutableParagraphStyle alloc] init] autorelease];
    style.alignment = right ? NSTextAlignmentRight : NSTextAlignmentLeft;
    style.lineBreakMode = NSLineBreakByTruncatingTail;
    NSDictionary *attributes = @{NSFontAttributeName:[NSFont monospacedDigitSystemFontOfSize:size weight:weight],
                                  NSForegroundColorAttributeName:ink, NSParagraphStyleAttributeName:style};
    [s drawInRect:NSMakeRect(x, y, w, 20) withAttributes:attributes];
}

@interface SpeedView : NSView
@end
@implementation SpeedView
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)mouseDown:(NSEvent *)event {
    if (event.clickCount == 2) {rightGap = 22; topGap = 58; position(); return;}
    NSPoint m = NSEvent.mouseLocation;
    grab = NSMakePoint(m.x - NSMinX(bar.frame), NSMaxY(bar.frame) - m.y);
    dragging = YES;
}
- (void)mouseDragged:(NSEvent *)event {
    if (!dragging) return;
    NSPoint m = NSEvent.mouseLocation;
    rightGap = NSMaxX(host) - m.x + grab.x - width;
    topGap = NSMaxY(host) - m.y - grab.y;
    position();
}
- (void)mouseUp:(NSEvent *)event {dragging = NO;}
- (void)drawRect:(NSRect)dirty {
    BOOL dark = [[self.effectiveAppearance bestMatchFromAppearancesWithNames:
                  @[NSAppearanceNameAqua,NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
    NSColor *accent = dark ? [NSColor colorWithSRGBRed:.71 green:.68 blue:1 alpha:1] :
                             [NSColor colorWithSRGBRed:.32 green:.26 blue:.83 alpha:1];
    NSColor *ink = NSColor.labelColor, *muted = NSColor.secondaryLabelColor;
    NSBezierPath *outline = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds,.5,.5) xRadius:12 yRadius:12];
    [[NSColor colorWithWhite:dark?.135:.995 alpha:.98] setFill]; [outline fill];
    [NSColor.separatorColor setStroke];[outline stroke];
    for (int i=0;i<3;i++) {
        CGFloat x=11+i*5, h=6+i*4;
        NSBezierPath *tick=[NSBezierPath bezierPath];
        [tick moveToPoint:NSMakePoint(x,23)];[tick lineToPoint:NSMakePoint(x+3,23-h)];
        tick.lineWidth=3.0;[[accent colorWithAlphaComponent:.48+.25*i] setStroke];[tick stroke];
    }
    BOOL waiting = [values[1] isEqual:@"—"];
    text(values[0],32,10,waiting?120:30,11,NSFontWeightMedium,muted,NO);
    if (!waiting) {
        text(values[1],59,8,60,14,NSFontWeightSemibold,ink,YES);
        text(@"tok/s",124,10,35,11,NSFontWeightMedium,muted,NO);
    }
    [[NSColor colorWithWhite:dark?.27:.9 alpha:1] setFill];NSRectFill(NSMakeRect(162,10,1,14));
    text(zh?@"缓存":@"Cache",170,10,36,11,NSFontWeightRegular,muted,NO);
    text(values[2],201,9,46,12,NSFontWeightSemibold,accent,YES);
    if (!expanded) return;
    [[NSColor colorWithWhite:dark?.27:.9 alpha:1] setFill];NSRectFill(NSMakeRect(12,34,width-24,1));
    NSRectFill(NSMakeRect(12,138,width-24,1));
    NSArray *labels = zh?@[@"生成速度",@"整轮均速",@"首字延迟",@"本轮耗时",@"输入 Token",@"输出 Token",@"合计 Token"]:
                         @[@"Generation",@"Turn average",@"Time to first token",@"Turn duration",@"Input tokens",@"Output tokens",@"Total tokens"];
    for (int i=0;i<7;i++) {
        CGFloat y=43+i*23+(i>=4?13:0);
        text(labels[i],13,y,119,12,NSFontWeightRegular,muted,NO);
        text(values[i+5],130,y,115,12,NSFontWeightMedium,ink,YES);
    }
    text(values[3],13,219,177,11,NSFontWeightMedium,accent,NO);
    text(values[4],191,219,54,11,NSFontWeightRegular,muted,YES);
}
@end

void setupBar(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        zh = [[NSLocale.preferredLanguages firstObject] hasPrefix:@"zh"];
        values = [@[(zh?@"等待测速":@"Waiting"),@"—",@"—",@"",@"",@"—",@"—",@"—",@"—",@"0",@"0",@"0"] retain];
        bar = [[NSPanel alloc] initWithContentRect:NSMakeRect(0,0,width,compact)
            styleMask:NSWindowStyleMaskBorderless|NSWindowStyleMaskNonactivatingPanel
            backing:NSBackingStoreBuffered defer:NO];
        bar.opaque=NO; bar.backgroundColor=NSColor.clearColor; bar.hasShadow=YES;
        bar.hidesOnDeactivate=NO; bar.floatingPanel=YES; bar.level=NSFloatingWindowLevel;
        bar.collectionBehavior=NSWindowCollectionBehaviorCanJoinAllSpaces|
            NSWindowCollectionBehaviorFullScreenAuxiliary|NSWindowCollectionBehaviorIgnoresCycle;
        bar.contentView=[[[SpeedView alloc] initWithFrame:bar.contentView.bounds] autorelease];
        [bar.contentView setAccessibilityElement:YES];
        [bar.contentView setAccessibilityRole:NSAccessibilityStaticTextRole];
    }
}
int isChinese(void) { return zh; }
void showValues(char **fields, int count) {
    @autoreleasepool {
        if (count != 12) return;
        NSMutableArray *next = [NSMutableArray arrayWithCapacity:count];
        for (int i=0; i<count; i++) [next addObject:[NSString stringWithUTF8String:fields[i]]];
        [values release]; values=[next copy];
        [bar.contentView setAccessibilityLabel:[@"Codex Speedbar " stringByAppendingString:[values componentsJoinedByString:@" "]]];
        [bar.contentView setNeedsDisplay:YES];
    }
}

// Only window geometry and process identity are used. No image capture or AX.
static BOOL boundsFor(pid_t pid, NSRect *result) {
    CFArrayRef all=CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly|kCGWindowListExcludeDesktopElements,kCGNullWindowID);
    if (!all) return NO;
    BOOL found=NO;
    for (NSDictionary *w in (NSArray *)all) {
        if ([w[(id)kCGWindowOwnerPID] intValue]!=pid || [w[(id)kCGWindowLayer] intValue]!=0 ||
            [w[(id)kCGWindowAlpha] doubleValue]<=0) continue;
        CGRect r;
        if (!CGRectMakeWithDictionaryRepresentation((CFDictionaryRef)w[(id)kCGWindowBounds],&r) ||
            r.size.width<width+20 || r.size.height<detail+24) continue;
        r.origin.y=NSMaxY([[NSScreen screens] firstObject].frame)-CGRectGetMaxY(r);
        *result=r;found=YES;break;
    }
    CFRelease(all);return found;
}
int tickBar(int direct) {
    @autoreleasepool {
        NSDate *until=[NSDate dateWithTimeIntervalSinceNow:bar.visible?.08:.35];
        do {
            NSEvent *event=[NSApp nextEventMatchingMask:NSEventMaskAny untilDate:until inMode:NSDefaultRunLoopMode dequeue:YES];
            if (!event) break;
            [NSApp sendEvent:event];
        } while (until.timeIntervalSinceNow>0);
        [NSApp updateWindows];
        NSRunningApplication *app=NSWorkspace.sharedWorkspace.frontmostApplication;
        if (![app.bundleIdentifier isEqual:bundle]||!boundsFor(app.processIdentifier,&host)) {
            if (bar.visible) [bar orderOut:nil];
            dragging=expanded=NO;
            if (direct && [NSRunningApplication runningApplicationsWithBundleIdentifier:bundle].count==0) return -1;
            return 0;
        }
        if (!dragging) expanded=bar.visible&&NSPointInRect(NSEvent.mouseLocation,bar.frame);
        position(); if (!bar.visible) [bar orderFrontRegardless];
        return 1;
    }
}
// Render a fixed sample directly into a bitmap for local development tests.
void drawFixture(int chinese, int showDetails) {
    @autoreleasepool {
        zh=chinese;expanded=showDetails;host=NSMakeRect(0,0,850,600);position();
        NSView *v=bar.contentView;
        NSBitmapImageRep *rep=[v bitmapImageRepForCachingDisplayInRect:v.bounds];
        [v cacheDisplayInRect:v.bounds toBitmapImageRep:rep];
        NSData *data=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        [[NSFileHandle fileHandleWithStandardOutput] writeData:data];
    }
}
