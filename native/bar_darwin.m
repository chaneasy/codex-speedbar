//go:build darwin && cgo

#import <Cocoa/Cocoa.h>
#include "bar.h"
#include "trend.h"
#import <QuartzCore/QuartzCore.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ColorSync/ColorSync.h>
#include <fcntl.h>
#include <unistd.h>

enum { detailRows = 5, stripTop = 80 + detailRows * 17, sectionHeight = stripTop + 43,
       fieldsPerSection = 6 + 2 * detailRows + 3, valueCount = 5 + 2 * fieldsPerSection };
enum { width = 280, compact = 36, baseHeight = compact + 2 * sectionHeight + 30 };
static CGFloat detail = baseHeight;
static NSPanel *bar;
static CADisplayLink *displayLink API_AVAILABLE(macos(14.0));
static NSEvent *frameEvent;
enum { frameSubtype = 1 };
static NSImage *labels;
static NSRect workArea;
static CGRect hostBounds;
static NSPoint dragOrigin;
static BarPosition saved;
static BOOL positionChanged;
static BOOL hover, dragging, zh, needsOrder;
static CGFloat progress;
static CGWindowID hostID, sheetID;
static IconStroke strokes[3];
static BOOL warning;

enum { defaultGap = 16 };
static CGFloat rightGap = defaultGap, topGap = defaultGap;
static BOOL expandUp;

static NSRect iconRect(void) {
    CGFloat offset=expandUp ? bar.frame.size.height-compact : 0;
    return NSMakeRect(8,8+offset,20,20);
}
static NSArray<NSString *> *values;
static NSString *const bundle = @"com.openai.codex";

void restorePosition(const char *display, double right, double top) {
    strlcpy(saved.display, display, sizeof(saved.display));
    saved.right=right; saved.top=top;
}

int takePosition(BarPosition *result) {
    if (!positionChanged) return 0;
    positionChanged=NO;
    *result=saved;
    return 1;
}

static NSString *screenKey(NSScreen *screen) {
    CGDirectDisplayID number=[screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
    CFUUIDRef uuid=CGDisplayCreateUUIDFromDisplayID(number);
    if (!uuid) return nil;
    NSString *key=[(NSString *)CFUUIDCreateString(NULL,uuid) autorelease];
    CFRelease(uuid);
    return key;
}

// WindowServer measures down from the primary screen's top, AppKit measures up.
// A disconnected saved screen falls back to Codex without losing its position.
static void chooseScreen(void) {
    NSArray<NSScreen *> *screens=NSScreen.screens;
    NSRect host=hostBounds;
    host.origin.y=NSMaxY(screens.firstObject.frame)-NSMaxY(host);
    NSScreen *target=screens.firstObject;
    CGFloat largest=0;
    BOOL manual=NO;
    NSString *pinned=saved.display[0] ? @(saved.display) : nil;
    for (NSScreen *screen in screens) {
        if (pinned && [screenKey(screen) isEqualToString:pinned]) {
            target=screen;
            manual=YES;
            break;
        }
        NSRect overlap=NSIntersectionRect(screen.frame,host);
        CGFloat area=overlap.size.width*overlap.size.height;
        if (area>largest) { largest=area; target=screen; }
    }
    workArea=target.visibleFrame;
    rightGap=manual ? saved.right : defaultGap;
    topGap=manual ? saved.top : defaultGap;
}

static void finishDrag(NSPoint releasePoint) {
    dragging=NO;
    NSRect frame=bar.frame;
    if (NSEqualPoints(frame.origin,dragOrigin)) return;
    NSScreen *target=bar.screen;
    // Prefer the drop point at a seam, even if most of the panel is still on
    // the old screen. Ignore a pointer that has already left the panel.
    if (NSPointInRect(releasePoint,frame)) {
        for (NSScreen *screen in NSScreen.screens) {
            if (NSPointInRect(releasePoint,screen.frame)) { target=screen; break; }
        }
    }
    if (!target) return;
    NSString *key=screenKey(target);
    if (!key) return;
    NSRect area=target.visibleFrame;
    // Save the meter row, not the outer edge of the expanded details.
    CGFloat meterTop=expandUp ? NSMinY(frame)+compact : NSMaxY(frame);
    restorePosition(key.UTF8String,
        MAX(8,MIN(NSMaxX(area)-NSMaxX(frame),area.size.width-width-8)),
        MAX(8,MIN(NSMaxY(area)-meterTop,area.size.height-compact-8)));
    positionChanged=YES;
    chooseScreen();
}

// Coordinates below are in AppKit points, including on Retina displays.
static void position(void) {
    CGFloat next = baseHeight + (trendCount && workArea.size.height >= baseHeight+trendHeight+16 ? trendHeight : 0);
    if (detail != next) {
        detail = next;
        [labels release]; labels=nil;
        [bar.contentView setNeedsDisplay:YES];
    }
    CGFloat height = round(compact + progress*(detail-compact));
    CGFloat x = NSMaxX(workArea) - width - MAX(8, MIN(rightGap, workArea.size.width - width - 8));
    CGFloat inset = MAX(8, MIN(topGap, workArea.size.height - compact - 8));
    // Decide from the compact row only. The animated frame must never feed
    // back into the direction decision, even while the pointer reverses.
    BOOL up=inset > workArea.size.height-compact-inset;
    if (up!=expandUp) {
        expandUp=up;
        [labels release]; labels=nil;
        [bar.contentView setNeedsDisplay:YES];
    }
    CGFloat origin=inset-(up ? height-compact : 0);
    origin=MAX(8,MIN(origin,workArea.size.height-height-8));
    CGFloat top=NSMaxY(workArea)-origin;
    NSRect frame = NSMakeRect(round(x), round(top - height), width, height);
    if (NSEqualRects(bar.frame, frame)) return;
    BOOL resize = !NSEqualSizes(bar.frame.size,frame.size);
    [bar setFrame:frame display:NO];
    if (resize) {
        [bar.contentView setNeedsDisplay:YES];
        [bar invalidateShadow];
    }
}

static NSColor *rgb(unsigned hex) {
    return [NSColor colorWithSRGBRed:(hex>>16)/255.0 green:((hex>>8)&255)/255.0 blue:(hex&255)/255.0 alpha:1];
}

// Center the typographic line in each slot. Keep the suffix on the same baseline.
static void text(NSString *s, CGFloat x, CGFloat center, CGFloat w, CGFloat size,
                 NSFontWeight weight, NSColor *color, NSTextAlignment align, NSColor *unitColor) {
    if (!s.length) return;
    NSRange space = unitColor ? [s rangeOfString:@" "] : NSMakeRange(NSNotFound,0);
    NSMutableAttributedString *line = [[[NSMutableAttributedString alloc] initWithString:s] autorelease];
    do {
        NSFont *font = [NSFont monospacedDigitSystemFontOfSize:size weight:weight];
        [line setAttributes:@{NSFontAttributeName:font,NSForegroundColorAttributeName:color} range:NSMakeRange(0,s.length)];
        if (space.location!=NSNotFound) {
            [line setAttributes:@{NSFontAttributeName:[NSFont systemFontOfSize:12], NSForegroundColorAttributeName:unitColor}
                          range:NSMakeRange(space.location,s.length-space.location)];
        }
        if (line.size.width<=w || size<=9) break;
        size-=.5;
    } while (YES);
    NSSize extent=line.size;
    if (align==NSTextAlignmentRight) x+=MAX(0,w-extent.width);
    if (align==NSTextAlignmentCenter) x+=MAX(0,(w-extent.width)/2);
    [line drawInRect:NSMakeRect(x,round(center-extent.height/2),MIN(w,ceil(extent.width)+1),ceil(extent.height))];
}

static NSRect trendRect(void) {
    CGFloat y=expandUp ? bar.frame.size.height-compact-trendHeight : compact;
    return NSMakeRect(10,y,260,trendHeight);
}
static void invalidateTrend(void) {
    if (bar.frame.size.height>compact) [bar.contentView setNeedsDisplayInRect:trendRect()];
}
static void drawTrend(BOOL dark) {
    if (!trendCount || detail==baseHeight) return;
    CGFloat y=trendRect().origin.y;
    NSColor *muted=rgb(dark?0xB5BFC7:0x536169);
    NSColor *ink=trendActive?rgb(dark?0x62E4B7:0x00765B):muted;
    NSString *title=zh?@"速度趋势 · 24 秒":@"Speed trend · 24s";
    NSString *range=[NSString stringWithFormat:@"%@%.1f–%.1f tok/s",trendEstimated?@"≈":@"",trendLow,trendHigh];
    text(title,14,y+15,108,11,NSFontWeightMedium,muted,NSTextAlignmentLeft,nil);
    text(range,122,y+15,144,11,NSFontWeightRegular,muted,NSTextAlignmentRight,nil);
    CGFloat left=16, right=264, bottom=y+58;
    [rgb(dark?0x40494F:0xD9DFE3) setFill];
    NSRectFill(NSMakeRect(left,bottom,right-left,1));
    NSBezierPath *path=[NSBezierPath bezierPath];
    CGFloat lastY=0;
    for (int i=0;i<trendCount;i++) {
        CGFloat x=left+(right-left)*trend[i].x;
        lastY=y+28+trend[i].y*26;
        if (!i) [path moveToPoint:NSMakePoint(x,lastY)];
        else [path lineToPoint:NSMakePoint(x,lastY)];
    }
    [path lineToPoint:NSMakePoint(right,lastY)];
    path.lineWidth=1.75;
    path.lineJoinStyle=NSLineJoinStyleRound;
    path.lineCapStyle=NSLineCapStyleRound;
    [ink setStroke]; [path stroke];
    CGFloat firstX=left+(right-left)*trend[0].x;
    [path lineToPoint:NSMakePoint(right,bottom)];
    [path lineToPoint:NSMakePoint(firstX,bottom)];
    [path closePath];
    [[ink colorWithAlphaComponent:.10] setFill]; [path fill];
    if (trendPulse>0) {
        CGFloat r=3+3*trendPulse;
        [[ink colorWithAlphaComponent:.3*(1-trendPulse)] setFill];
        [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(right-r,lastY-r,2*r,2*r)] fill];
    }
    [ink setFill];
    [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(right-2.5,lastY-2.5,5,5)] fill];
}

static void drawLabels(NSArray<NSString *> *v, BOOL zh, BOOL dark, BOOL warn, BOOL expanded, BOOL up) {
    NSColor *ink=rgb(dark?0xF5F8FA:0x161D21), *muted=rgb(dark?0xB5BFC7:0x536169);
    NSColor *rule=rgb(dark?0x40494F:0xD9DFE3), *strip=rgb(dark?0x2E3439:0xEFF2F4);
    NSColor *accent=rgb(dark?0x62E4B7:0x00765B);
    const NSFontWeight normal=NSFontWeightRegular, medium=NSFontWeightMedium, bold=NSFontWeightSemibold;
    const NSTextAlignment left=NSTextAlignmentLeft, right=NSTextAlignmentRight, center=NSTextAlignmentCenter;
    CGFloat header=up ? detail-compact : 0;
    CGFloat centerY=header+18;
    BOOL waiting = [v[1] isEqual:@"—"];
    text(v[0],32,centerY,waiting?123:32,11,medium,waiting?muted:ink,left,nil);
    if (!waiting) {
        text(v[1],64,centerY,54,v[1].length>=6?13:15,bold,ink,right,nil);
        text(@"tok/s",122,centerY,33,11,normal,muted,left,nil);
    }
    [rule setFill]; NSRectFill(NSMakeRect(155,header+11,1,14));
    text(zh?@"缓存命中":@"Cache hit",156,centerY,60,11,medium,ink,center,nil);
    text(v[2],216,centerY,54,13,bold,[v[2] isEqual:@"—"]?muted:accent,right,nil);
    if (!expanded) return;
    CGFloat first=up ? 0 : compact+detail-baseHeight;
    [rule setFill]; NSRectFill(NSMakeRect(10,up ? header-1 : compact,260,1));
    NSArray *tokens = zh ? @[@"输入 Token", @"输出 Token", @"合计 Token"] :
                            @[@"Input tokens", @"Output tokens", @"Total tokens"];
    for (int group=0; group<2; group++) {
        CGFloat y=first+group*sectionHeight;
        int base=5+group*fieldsPerSection;
        [rule setFill]; if (group) NSRectFill(NSMakeRect(10,y,260,1));
        NSRectFill(NSMakeRect(140,y+29,1,42));
        text(v[base],14,y+15,95,13,bold,ink,left,nil);
        text(v[base+1],109,y+15,157,11,normal,muted,right,nil);
        for (int col=0; col<2; col++) {
            CGFloat x=col?153:14;
            text(v[base+2+col*2],x,y+37,113,11,normal,muted,left,nil);
            text(v[base+3+col*2],x,y+58,113,21,bold,ink,left,muted);
        }
        for (int row=0; row<detailRows; row++) {
            CGFloat mid=y+82.5+row*17;
            text(v[base+6+row*2],14,mid,158,11.5,normal,muted,left,nil);
            text(v[base+7+row*2],172,mid,94,12,medium,ink,right,nil);
        }
        [strip setFill];
        [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(10,y+stripTop,260,36) xRadius:7 yRadius:7] fill];
        for (int col=0; col<3; col++) {
            CGFloat x=10+round(260*col/3.0), end=10+round(260*(col+1)/3.0);
            if (col) { [rule setFill]; NSRectFill(NSMakeRect(x,y+stripTop+4,1,28)); }
            text(tokens[col],x+2,y+stripTop+10,end-x-4,10,normal,muted,center,nil);
            text(v[base+fieldsPerSection-3+col],x+2,y+stripTop+25,end-x-4,13,bold,ink,center,nil);
        }
    }
    CGFloat footer=first+2*sectionHeight;
    [rule setFill]; NSRectFill(NSMakeRect(10,footer,260,1));
    text(v[3],14,footer+15,190,11,normal,warn?rgb(dark?0xFFC77C:0x915000):muted,left,nil);
    text(v[4],206,footer+15,60,11,normal,muted,right,nil);
}

#import "panel_darwin.h"

@interface SpeedView : NSView {
    NSEvent *press;
    NSPoint pressPoint;
}
@end
@implementation SpeedView
- (void)updateTrackingAreas {
    [super updateTrackingAreas];
    for (NSTrackingArea *area in self.trackingAreas) {
        if (area.owner == self) [self removeTrackingArea:area];
    }
    [self addTrackingArea:[[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited|NSTrackingActiveAlways|NSTrackingInVisibleRect
        owner:self userInfo:nil] autorelease]];
}
- (void)mouseEntered:(NSEvent *)event { (void)event; wakeBar(); }
- (void)mouseExited:(NSEvent *)event { (void)event; wakeBar(); }
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    [labels release]; labels=nil;
    [self setNeedsDisplay:YES];
}
- (void)nextFrame:(CADisplayLink *)sender API_AVAILABLE(macos(14.0)) {
    // Wake nextEventMatchingMask without polling or queuing a second timer.
    [NSApp postEvent:frameEvent atStart:NO];
}
- (BOOL)isFlipped { return YES; }
- (BOOL)acceptsFirstMouse:(NSEvent *)event { return YES; }
- (void)openDetails { if (bar.visible) postPanel(panelOpen); }
- (void)mouseDown:(NSEvent *)event {
    [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(openDetails) object:nil];
    [press release];press=nil;
    if (event.clickCount==2) {
        dragging=NO;saved=(BarPosition){0};positionChanged=YES;
        chooseScreen();position();return;
    }
    press=[event retain];
    pressPoint=NSEvent.mouseLocation;
}
- (void)mouseUp:(NSEvent *)event {
    (void)event;
    if (!press) return;
    [press release];press=nil;
    [self performSelector:@selector(openDetails) withObject:nil afterDelay:NSEvent.doubleClickInterval];
}
- (void)mouseDragged:(NSEvent *)event {
    if (!press) return;
    (void)event;
    NSPoint p=pressPoint,q=NSEvent.mouseLocation;
    if (hypot(p.x-q.x,p.y-q.y)<3) return;
    NSEvent *down=[press autorelease];press=nil;
    dragOrigin=bar.frame.origin;dragging=YES;
    [bar performWindowDragWithEvent:down];
}
- (void)drawRect:(NSRect)dirty {
    BOOL dark = [[self.effectiveAppearance bestMatchFromAppearancesWithNames:
                  @[NSAppearanceNameAqua,NSAppearanceNameDarkAqua]] isEqual:NSAppearanceNameDarkAqua];
    NSColor *surface = rgb(dark?0x202427:0xFFFFFF);
    NSColor *tint = warning ? rgb(dark?0xFFC77C:0x915000) :
        [values[1] isEqual:@"—"] ? rgb(dark?0xB5BFC7:0x536169) : rgb(dark?0x62E4B7:0x00765B);
    NSBezierPath *outline = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds,.5,.5) xRadius:11.5 yRadius:11.5];
    [surface setFill]; [outline fill];
    [rgb(dark?0x50595F:0xCDD5DA) setStroke]; [outline stroke];
    CGFloat header=expandUp ? self.bounds.size.height-compact : 0;
    for (int i=0;i<3;i++) {
        IconStroke s=strokes[i];
        NSBezierPath *tick=[NSBezierPath bezierPath];
        [tick moveToPoint:NSMakePoint(10+s.x,header+24.5)];
        [tick lineToPoint:NSMakePoint(10+s.x+s.dx,header+24.5-s.dy)];
        tick.lineCapStyle=NSLineCapStyleRound;
        tick.lineWidth=3;
        [[tint colorWithAlphaComponent:s.alpha] setStroke]; [tick stroke];
    }
    if (NSContainsRect(iconRect(),dirty)) return;
    if (self.bounds.size.height<=compact) {
        drawLabels(values,zh,dark,warning,NO,NO);
        return;
    }
    [NSGraphicsContext saveGraphicsState];
    [outline addClip];
    // Cache a full-size text layer. Only the clip and fade move during a reveal.
    NSRect full = NSMakeRect(0,expandUp ? self.bounds.size.height-detail : 0,width,detail);
    if (!labels) {
        NSArray *fields = values;
        BOOL chinese = zh, warn = warning, up = expandUp;
        labels = [[NSImage imageWithSize:full.size flipped:YES drawingHandler:^BOOL(NSRect rect) {
            (void)rect;
            drawLabels(fields,chinese,dark,warn,YES,up);
            return YES;
        }] retain];
    }
    [labels drawInRect:full fromRect:NSZeroRect operation:NSCompositingOperationSourceOver
              fraction:1 respectFlipped:YES hints:nil];
    drawTrend(dark);
    // Fade only the moving reveal edge, leaving the header and digits crisp.
    CGFloat bottom = self.bounds.size.height;
    if (bottom < detail) {
        CGFloat start = expandUp ? MIN(header,38) : MAX(compact,bottom-38);
        CGFloat end = expandUp ? 1 : bottom-1;
        CGFloat opacity = MIN(1,(detail-bottom)/26);
        NSColor *paper=[surface colorWithAlphaComponent:opacity];
        NSGradient *fade=[[NSGradient alloc] initWithStartingColor:[paper colorWithAlphaComponent:0] endingColor:paper];
        [fade drawFromPoint:NSMakePoint(0,start) toPoint:NSMakePoint(0,end) options:0];
        [fade release];
    }
    [NSGraphicsContext restoreGraphicsState];
}
@end

void setupBar(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        previewPanel=[NSProcessInfo.processInfo.arguments containsObject:@"--self-test"];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        [NSApp finishLaunching];
        zh = [[NSLocale.preferredLanguages firstObject] hasPrefix:@"zh"];
        NSMutableArray *initial=[NSMutableArray arrayWithObject:(zh?@"等待测速":@"Waiting")];
        while (initial.count<valueCount) [initial addObject:@"—"];
        values=[initial copy];
        bar = [[NSPanel alloc] initWithContentRect:NSMakeRect(0,0,width,compact)
            styleMask:NSWindowStyleMaskBorderless|NSWindowStyleMaskNonactivatingPanel
            backing:NSBackingStoreBuffered defer:NO];
        bar.opaque=NO; bar.backgroundColor=NSColor.clearColor; bar.hasShadow=YES;
        bar.hidesOnDeactivate=NO; bar.floatingPanel=NO; bar.level=NSNormalWindowLevel;
        bar.animationBehavior=NSWindowAnimationBehaviorNone;
        bar.collectionBehavior=NSWindowCollectionBehaviorCanJoinAllSpaces|
            NSWindowCollectionBehaviorFullScreenAuxiliary|NSWindowCollectionBehaviorIgnoresCycle;
        bar.contentView=[[[SpeedView alloc] initWithFrame:bar.contentView.bounds] autorelease];
        frameEvent = [[NSEvent otherEventWithType:NSEventTypeApplicationDefined location:NSZeroPoint
            modifierFlags:0 timestamp:0 windowNumber:0 context:nil subtype:frameSubtype data1:0 data2:0] retain];
        [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceDidActivateApplicationNotification
            object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
                (void)note; wakeBar();
            }];
        if (@available(macOS 14.0, *)) {
            displayLink = [bar.contentView displayLinkWithTarget:bar.contentView selector:@selector(nextFrame:)];
            displayLink.paused = YES;
            [displayLink addToRunLoop:NSRunLoop.mainRunLoop forMode:NSDefaultRunLoopMode];
        }
        [bar.contentView setAccessibilityElement:YES];
        [bar.contentView setAccessibilityRole:NSAccessibilityStaticTextRole];
    }
}
int isChinese(void) { return zh; }
void wakeBar(void) {
    dispatch_async(dispatch_get_main_queue(), ^{ if (frameEvent) [NSApp postEvent:frameEvent atStart:NO]; });
}

// Vnode notifications carry no log contents. A slow polling fallback also
// covers atomic replacement, child logs and databases in WAL mode.
static dispatch_source_t watcher;
static int changed;
void watchLog(const char *path) {
    if (watcher) { dispatch_source_cancel(watcher); dispatch_release(watcher); watcher=NULL; }
    changed=0;
    if (!path || !*path) return;
    int fd=open(path, O_EVTONLY|O_CLOEXEC|O_NOFOLLOW);
    if (fd<0) return;
    watcher=dispatch_source_create(DISPATCH_SOURCE_TYPE_VNODE,fd,
        DISPATCH_VNODE_WRITE|DISPATCH_VNODE_RENAME|DISPATCH_VNODE_DELETE,dispatch_get_main_queue());
    if (!watcher) { close(fd); return; }
    dispatch_source_set_event_handler(watcher, ^{ if (!changed) { changed=1; wakeBar(); } });
    dispatch_source_set_cancel_handler(watcher, ^{ close(fd); });
    dispatch_resume(watcher);
}
int takeLogChange(void) { int result=changed; changed=0; return result; }
int reduceMotion(void) { return NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion; }
void setIconBars(const IconStroke *frame) {
    if (!memcmp(strokes,frame,sizeof strokes)) return;
    memcpy(strokes,frame,sizeof strokes);
    [bar.contentView setNeedsDisplayInRect:iconRect()];
}
void showValues(char **fields, int count, int warn, const char *description) {
    @autoreleasepool {
        if (count != valueCount) return;
        warning=warn;
        NSMutableArray *next = [NSMutableArray arrayWithCapacity:count];
        for (int i=0; i<count; i++) [next addObject:[NSString stringWithUTF8String:fields[i]]];
        [values release]; values=[next copy];
        [labels release]; labels=nil;
        [bar.contentView setAccessibilityLabel:[NSString stringWithUTF8String:description]];
        [bar.contentView setNeedsDisplay:YES];
    }
}

// Open/Save sheets can appear as normal layer-zero windows owned by the
// host itself. Check the front window before applying main-window size limits.
static BOOL looksLikeSheet(CGRect front, CGRect parent) {
    CGFloat dx=fabs(CGRectGetMidX(front)-CGRectGetMidX(parent));
    CGFloat dy=fabs(CGRectGetMidY(front)-CGRectGetMidY(parent));
    BOOL distinct=fabs(front.size.width-parent.size.width)>20 || fabs(front.size.height-parent.size.height)>20;
    BOOL attached=CGRectGetMinY(front)>=CGRectGetMinY(parent)-2 &&
                  CGRectGetMinY(front)<=CGRectGetMinY(parent)+100;
    // AppKit slides a centered sheet vertically during presentation/dismissal.
    return distinct && dx<=4 && (dy<=48 || attached);
}

// Use the host rectangle only to select a display, never as a drag boundary.
static BOOL selectHost(NSArray *windows, pid_t pid) {
    CGRect front=CGRectZero;
    CGWindowID candidate=0;
    BOOL sawBar=NO, barAbove=NO;
    for (NSDictionary *w in windows) {
        if ([w[(id)kCGWindowLayer] intValue]!=0 || [w[(id)kCGWindowAlpha] doubleValue]<=0) continue;
        CGWindowID number=[w[(id)kCGWindowNumber] unsignedIntValue];
        if (number==bar.windowNumber) { sawBar=YES; continue; }
        pid_t owner=[w[(id)kCGWindowOwnerPID] intValue];
        CGRect r;
        if (!CGRectMakeWithDictionaryRepresentation((CFDictionaryRef)w[(id)kCGWindowBounds],&r) ||
            r.size.width<120 || r.size.height<70) continue;
        if (owner!=pid) {
            if (!candidate) {
                NSString *identifier=[NSRunningApplication runningApplicationWithProcessIdentifier:owner].bundleIdentifier;
                if ([identifier.lowercaseString isEqual:@"com.apple.appkit.xpc.openandsavepanelservice"]) return NO;
            }
            continue;
        }
        if (!candidate) {
            if (number==sheetID) return NO;
            if (r.size.width<width+20 || r.size.height<270) return NO;
            candidate=number; front=r; barAbove=sawBar;
        } else if (looksLikeSheet(front,r)) {
            sheetID=candidate;
            return NO;
        }
    }
    if (!candidate) return NO;
    sheetID=0;
    needsOrder=!barAbove || hostID!=candidate;
    hostID=candidate;
    hostBounds=front;
    if (!dragging) chooseScreen();
    return YES;
}

static CFArrayRef copyWindows(void) {
    return CGWindowListCopyWindowInfo(kCGWindowListOptionOnScreenOnly|kCGWindowListExcludeDesktopElements,kCGNullWindowID);
}

// Only the WindowServer query runs in the background. Consume results on the
// main thread, and ignore scans that predate a focus change or a fresh lookup.
static BOOL hostVisible(pid_t pid, BOOL animating, double now) {
    static pid_t owner;
    static double nextScan;
    static unsigned generation;
    static BOOL busy, found;
    if (!found || pid!=owner || (!animating && now>=nextScan)) {
        generation++;
        owner=pid;
        CFArrayRef all=copyWindows();
        found=all && selectHost((NSArray *)all,pid);
        if (all) CFRelease(all);
        nextScan=now+.12;
    } else if (animating && found && !busy && now>=nextScan) {
        busy=YES;
        nextScan=now+.12;
        unsigned request=generation;
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED,0), ^{
            CFArrayRef all=copyWindows();
            dispatch_async(dispatch_get_main_queue(), ^{
                if (request==generation && bar.visible) {
                    found=all && selectHost((NSArray *)all,pid);
                }
                if (all) CFRelease(all);
                busy=NO;
            });
        });
    }
    return found;
}

void presentBar(double fraction) {
    @autoreleasepool {
        progress=fraction;
        position();
        // Stay immediately above this window, underneath its other panels.
        if (needsOrder || !bar.visible) {
            [bar orderWindow:NSWindowAbove relativeTo:hostID];
            needsOrder=NO;
        }
        [bar displayIfNeeded];
    }
}

int tickBar(int direct, int moving, int pulse) {
    @autoreleasepool {
        static double lastTick;
        BOOL animating = bar.visible && (moving || dragging || pulse);
        BOOL iconOnly = animating && !moving && !dragging;
        NSTimeInterval interval = bar.visible ? .12 : 2.;
        if (@available(macOS 14.0, *)) {
            // The tiny icon doesn't need full display refresh while the panel rests.
            static BOOL capped;
            if (capped!=iconOnly) {
                displayLink.preferredFrameRateRange = iconOnly ? CAFrameRateRangeMake(30,30,30) : CAFrameRateRangeDefault;
                capped=iconOnly;
            }
            // Keep the timeout as a fallback when the view is occluded.
            displayLink.paused = !animating;
        } else if (animating) {
            interval = MAX(0, lastTick + 1.0/(iconOnly ? 30 : 60) - CACurrentMediaTime());
        }
        NSDate *until=[NSDate dateWithTimeIntervalSinceNow:interval];
        do {
            NSEvent *event=[NSApp nextEventMatchingMask:NSEventMaskAny untilDate:until inMode:NSDefaultRunLoopMode dequeue:YES];
            if (!event || (event.type==NSEventTypeApplicationDefined && event.subtype==frameSubtype)) break;
            [NSApp sendEvent:event];
        } while (until.timeIntervalSinceNow>0);
        [NSApp updateWindows];
        lastTick = CACurrentMediaTime();
        NSRunningApplication *app=NSWorkspace.sharedWorkspace.frontmostApplication;
        // A native window drag can consume mouseUp. Wait for release before
        // applying any layout or allowing an in-flight scan to reposition it.
        if (dragging && !(NSEvent.pressedMouseButtons & 1)) finishDrag(NSEvent.mouseLocation);
        if (dragging && [app.bundleIdentifier isEqual:bundle]) return 3;
        BOOL host=[app.bundleIdentifier isEqual:bundle];
        if (host) hostPID=app.processIdentifier;
        BOOL own=inspector.visible && app.processIdentifier==NSProcessInfo.processInfo.processIdentifier;
        if ((!host && !own)||!hostVisible(hostPID,animating,lastTick)) {
            [NSObject cancelPreviousPerformRequestsWithTarget:bar.contentView selector:@selector(openDetails) object:nil];
            panelAction=0;
            if (bar.visible) [bar orderOut:nil];
            dragging=hover=NO; progress=0; hostID=0;
            if (direct && [NSRunningApplication runningApplicationsWithBundleIdentifier:bundle].count==0) return -1;
            return 0;
        }
        hover=!inspector.visible&&workArea.size.height>=baseHeight+16&&bar.visible&&NSPointInRect(NSEvent.mouseLocation,bar.frame);
        return hover?2:1;
    }
}
// Render a fixed sample directly into a bitmap for local development tests.
void drawFixture(int chinese, double fraction, int dark, int up) {
    @autoreleasepool {
        bar.appearance=[NSAppearance appearanceNamed:dark?NSAppearanceNameDarkAqua:NSAppearanceNameAqua];
        zh=chinese;progress=fraction;workArea=NSMakeRect(0,0,850,600);
        topGap=up ? workArea.size.height-compact-defaultGap : defaultGap;
        position();
        NSView *v=bar.contentView;
        NSBitmapImageRep *rep=[v bitmapImageRepForCachingDisplayInRect:v.bounds];
        [v cacheDisplayInRect:v.bounds toBitmapImageRep:rep];
        NSData *data=[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}];
        [[NSFileHandle fileHandleWithStandardOutput] writeData:data];
    }
}
