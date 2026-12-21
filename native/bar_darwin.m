//go:build darwin && cgo

#import <Cocoa/Cocoa.h>
#include "bar.h"
#include "trend.h"
#import <QuartzCore/QuartzCore.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ColorSync/ColorSync.h>
#include <fcntl.h>
#include <unistd.h>

#import "panel.h"
enum { width = 280 };
static CGFloat detail = compact;
static NSPanel *bar;
static CADisplayLink *displayLink API_AVAILABLE(macos(14.0));
static NSEvent *frameEvent;
enum { frameSubtype = 1 };
static NSImage *labels;
static BOOL live;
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
    return NSMakeRect(10,12+offset,20,21);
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
    if (detail != compact + panelHeight) {
        detail = compact + panelHeight;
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

static NSAttributedString *fittedText(NSString *s, CGFloat w, CGFloat size, NSFontWeight weight,
                                      NSColor *color, NSColor *unitColor) {
    NSRange space = unitColor ? [s rangeOfString:@" "] : NSMakeRange(NSNotFound,0);
    NSMutableAttributedString *line = [[[NSMutableAttributedString alloc] initWithString:s] autorelease];
    do {
        NSFont *font = [NSFont monospacedDigitSystemFontOfSize:size weight:weight];
        [line setAttributes:@{NSFontAttributeName:font,NSForegroundColorAttributeName:color} range:NSMakeRange(0,s.length)];
        if (space.location != NSNotFound) {
            NSFont *unit = [NSFont systemFontOfSize:MIN(10,size)];
            [line setAttributes:@{NSFontAttributeName:unit,NSForegroundColorAttributeName:unitColor}
                          range:NSMakeRange(space.location,s.length-space.location)];
        }
        if (line.size.width<=w || size<=9) break;
        size-=.5;
    } while (YES);
    if (line.size.width > w) {
        NSMutableParagraphStyle *truncation = [[[NSMutableParagraphStyle alloc] init] autorelease];
        truncation.lineBreakMode = NSLineBreakByTruncatingTail;
        [line addAttribute:NSParagraphStyleAttributeName value:truncation range:NSMakeRange(0,s.length)];
    }
    return line;
}

// Center the typographic line in each slot.
static void text(NSString *s, CGFloat x, CGFloat center, CGFloat w, CGFloat size,
                 NSFontWeight weight, NSColor *color, NSTextAlignment align, NSColor *unitColor) {
    if (!s.length) return;
    NSAttributedString *line = fittedText(s, w, size, weight, color, unitColor);
    NSSize extent=line.size;
    if (align==NSTextAlignmentRight) x+=MAX(0,w-extent.width);
    if (align==NSTextAlignmentCenter) x+=MAX(0,(w-extent.width)/2);
    [line drawInRect:NSMakeRect(x,round(center-extent.height/2),MIN(w,ceil(extent.width)+1),ceil(extent.height))];
}

static void invalidateTrend(void) {
    CGFloat header = expandUp ? bar.frame.size.height - compact : 0;
    [bar.contentView
        setNeedsDisplayInRect:NSMakeRect(plotLeft - 7, header + 7, plotRight - plotLeft + 14, 32)];
}
static void shadePath(NSBezierPath *area, NSColor *ink, CGFloat top, CGFloat bottom) {
    [NSGraphicsContext saveGraphicsState];
    [area addClip];
    NSGradient *fade = [[NSGradient alloc] initWithStartingColor:[ink colorWithAlphaComponent:.21]
                                                     endingColor:[ink colorWithAlphaComponent:0]];
    [fade drawFromPoint:NSMakePoint(0, top) toPoint:NSMakePoint(0, bottom) options:0];
    [fade release];
    [NSGraphicsContext restoreGraphicsState];
}
static void drawTrend(BOOL dark) {
    if (!trendCount) return;
    CGFloat y = expandUp ? bar.frame.size.height - compact : 0;
    NSColor *ink = rgb(panelColor(dark, trendActive ? 12 : 13));
    CGFloat left = values[1].length >= 6 ? plotLeft + 12 : plotLeft;
    NSBezierPath *path = [NSBezierPath bezierPath];
    NSPoint tip = NSZeroPoint;
    for (int i = 0; i < trendCount; i++) {
        tip = NSMakePoint(left + (plotRight - left) * trend[i].x, y + plotTop + trend[i].y * plotHeight);
        if (i)
            [path lineToPoint:tip];
        else
            [path moveToPoint:tip];
    }
    path.lineWidth = 1.6;
    path.lineJoinStyle = NSLineJoinStyleRound;
    path.lineCapStyle = NSLineCapStyleRound;
    [ink setStroke];
    [path stroke];
    if (trendCount > 1) {
        [path lineToPoint:NSMakePoint(tip.x, y + plotBottom)];
        [path lineToPoint:NSMakePoint(left + (plotRight - left) * trend[0].x, y + plotBottom)];
        [path closePath];
        shadePath(path, ink, y + plotTop, y + plotBottom);
    }
    if (trendPulse > 0) {
        CGFloat r = 3 + 2 * trendPulse;
        [[ink colorWithAlphaComponent:.3 * (1 - trendPulse)] setFill];
        [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(tip.x - r, tip.y - r, 2 * r, 2 * r)] fill];
    }
    [ink setFill];
    [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(tip.x - 2.7, tip.y - 2.7, 5.4, 5.4)] fill];
}

#import "panel_darwin.h"

static void drawLabels(NSArray<NSString *> *v, BOOL zh, BOOL dark, BOOL expanded, BOOL up) {
    NSColor *ink = rgb(panelColor(dark, 0)), *muted = rgb(panelColor(dark, 1));
    NSColor *mode = rgb(panelColor(dark, warning ? 6 : live ? 2 : 1));
    CGFloat header = up ? detail - compact : 0;
    BOOL waiting = [v[1] isEqual:@"—"];
    CGFloat modeWidth = waiting ? (zh ? 62 : 86) : 30;
    [rgb(panelColor(dark, warning ? 14 : live ? 5 : 3)) setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSMakeRect(34, header + 13, modeWidth, 20) xRadius:5
                                     yRadius:5] fill];
    text(v[0], 34, header + 23, modeWidth, 11, NSFontWeightMedium, mode, NSTextAlignmentCenter, nil);
    if (!waiting) {
        NSAttributedString *rate =
            fittedText(v[1], v[1].length >= 6 ? 61 : 51, 18, NSFontWeightBold, ink, nil);
        [rate drawAtPoint:NSMakePoint(70, round(header + 22.5 - rate.size.height / 2))];
        text(@"tok/s", 73 + ceil(rate.size.width), header + 24, 27, 10, NSFontWeightMedium, muted,
             NSTextAlignmentLeft, nil);
    }
    if (waiting && warning)
        text(zh ? @"请检查本地数据" : @"Check chat data", zh ? 104 : 128, header + 23, zh ? 99 : 80, 10,
             NSFontWeightRegular, mode, NSTextAlignmentLeft, nil);
    NSColor *hit = [v[2] isEqual:@"—"] ? muted : rgb(panelColor(dark, [v[2] hasPrefix:@"*"] ? 6 : 8));
    text(v[2], 211, header + 16, 55, 14.5, NSFontWeightSemibold, hit, NSTextAlignmentRight, nil);
    text(zh ? @"缓存命中" : @"Cache hit", 210, header + 32, 56, 10, NSFontWeightMedium, muted,
         NSTextAlignmentRight, nil);
    NSBezierPath *chat = [NSBezierPath bezierPathWithRoundedRect:NSMakeRect(13, header + 45, 13, 10)
                                                         xRadius:4
                                                         yRadius:4];
    [muted setStroke];
    [chat stroke];
    [muted setFill];
    for (int i = 0; i < 3; i++)
        [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(15.8 + 3 * i, header + 49.3, 1.4, 1.4)] fill];
    NSMutableParagraphStyle *style = [[[NSMutableParagraphStyle alloc] init] autorelease];
    style.lineBreakMode = NSLineBreakByTruncatingTail;
    NSAttributedString *name = [[[NSAttributedString alloc]
        initWithString:v[4]
            attributes:@{
                NSFontAttributeName : [NSFont systemFontOfSize:11.5 weight:NSFontWeightMedium],
                NSForegroundColorAttributeName : [v[3] isEqual:@"—"] ? muted : ink,
                NSParagraphStyleAttributeName : style
            }] autorelease];
    [name drawInRect:NSMakeRect(sessionValueX, round(header + 50 - name.size.height / 2), sessionWidth,
                                ceil(name.size.height))];
    NSString *idText = [v[3] isEqual:@"—"] ? (zh ? @"会话 ID 暂不可用" : @"Chat ID unavailable") : v[3];
    NSAttributedString *identifier;
    for (CGFloat size = 10.5;; size -= .5) {
        NSFont *mono = [NSFont monospacedSystemFontOfSize:size weight:NSFontWeightRegular];
        identifier = [[[NSAttributedString alloc]
            initWithString:idText
                attributes:@{NSFontAttributeName : mono, NSForegroundColorAttributeName : muted}]
            autorelease];
        if (identifier.size.width <= sessionWidth || size <= 8) break;
    }
    [identifier drawInRect:NSMakeRect(sessionValueX, round(header + 66.5 - identifier.size.height / 2),
                                      sessionWidth, ceil(identifier.size.height))];
    if (!expanded) return;
    if (up) {
        [rgb(panelColor(dark, 4)) setFill];
        NSRectFill(NSMakeRect(14, header - 1, 252, 1));
    }
    drawPanel(dark, up ? 0 : compact);
}

static CGFloat panelTop(void) {
    return expandUp ? bar.frame.size.height-detail : detail-panelHeight;
}
static void updatePanelHover(NSPoint mouse) {
    if (hover && progress == 1.) {
        NSRect frame = bar.frame;
        hoverPanel(floor(mouse.x - NSMinX(frame)), floor(NSMaxY(frame) - mouse.y - panelTop()));
    } else {
        hoverPanel(-1, -1);
    }
}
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
- (void)resetCursorRects {
    for (int i=0;i<itemCount;i++) {
        PanelItem a=items[i];
        if (a.kind==panelHot)
            [self addCursorRect:NSMakeRect(a.x,a.y+panelTop(),a.w,a.h) cursor:NSCursor.pointingHandCursor];
    }
}
- (void)scrollWheel:(NSEvent *)event {
    scrollPanel(-event.scrollingDeltaY * (event.hasPreciseScrollingDeltas ? 1 : scrollStep));
}
- (void)mouseDown:(NSEvent *)event {
    [press release];press=nil;
    NSPoint p=[self convertPoint:event.locationInWindow fromView:nil];
    if (event.clickCount==2 && NSPointInRect(p,NSMakeRect(0,expandUp ? self.bounds.size.height-compact : 0,width,compact))) {
        dragging=NO;saved=(BarPosition){0};positionChanged=YES;
        chooseScreen();position();return;
    }
    press=[event retain];
    pressPoint=NSEvent.mouseLocation;
}
- (void)mouseUp:(NSEvent *)event {
    if (!press) return;
    [press release];press=nil;
    NSPoint p=[self convertPoint:event.locationInWindow fromView:nil];
    panelX=floor(p.x); panelY=floor(p.y-panelTop());
    postPanel(panelClick);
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
    BOOL dark = [[self.effectiveAppearance
        bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]]
        isEqual:NSAppearanceNameDarkAqua];
    NSColor *surface = rgb(panelColor(dark, 7));
    NSColor *tint = rgb(panelColor(dark, warning ? 6 : live ? 12 : 1));
    NSBezierPath *outline = [NSBezierPath bezierPathWithRoundedRect:NSInsetRect(self.bounds, .5, .5)
                                                            xRadius:14.5
                                                            yRadius:14.5];
    [surface setFill];
    [outline fill];
    [rgb(panelColor(dark, 11)) setStroke];
    [outline stroke];
    CGFloat header = expandUp ? self.bounds.size.height - compact : 0;
    for (int i = 0; i < 3; i++) {
        IconStroke s = strokes[i];
        NSBezierPath *tick = [NSBezierPath bezierPath];
        [tick moveToPoint:NSMakePoint(12 + s.x, header + 29.5)];
        [tick lineToPoint:NSMakePoint(12 + s.x + s.dx, header + 29.5 - s.dy)];
        tick.lineCapStyle = NSLineCapStyleRound;
        tick.lineWidth = 3;
        [[tint colorWithAlphaComponent:s.alpha * (.55 + .225 * i)] setStroke];
        [tick stroke];
    }
    if (NSContainsRect(iconRect(), dirty)) return;
    [NSGraphicsContext saveGraphicsState];
    [outline addClip];
    // Cache a full-size text layer. Only the clip and fade move during a reveal.
    NSRect full = NSMakeRect(0,expandUp ? self.bounds.size.height-detail : 0,width,detail);
    if (!labels) {
        NSArray *fields = values;
        BOOL chinese = zh, up = expandUp, expanded = panelHeight > 0;
        labels = [[NSImage imageWithSize:full.size flipped:YES drawingHandler:^BOOL(NSRect rect) {
            (void)rect;
            drawLabels(fields,chinese,dark,expanded,up);
            return YES;
        }] retain];
    }
    [labels drawInRect:full fromRect:NSZeroRect operation:NSCompositingOperationSourceOver
              fraction:1 respectFlipped:YES hints:nil];
    drawTrend(dark);
    // Fade only the moving reveal edge, leaving the header and digits crisp.
    CGFloat bottom = self.bounds.size.height;
    if (bottom > compact && bottom < detail) {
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
void showValues(char **fields, int count, int warn, int active, const char *description) {
    @autoreleasepool {
        if (count != valueCount) return;
        warning = warn;
        live = active;
        NSMutableArray *next = [NSMutableArray arrayWithCapacity:count];
        for (int i = 0; i < count; i++)
            [next addObject:[NSString stringWithUTF8String:fields[i]]];
        [values release];
        values = [next copy];
        [labels release];
        labels = nil;

        [meterDescription release];
        meterDescription = [[NSString alloc] initWithUTF8String:description];
        [bar.contentView setAccessibilityLabel:meterDescription];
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
        if (!host || !hostVisible(app.processIdentifier,animating,lastTick)) {
            panelAction=0;
            if (bar.visible) [bar orderOut:nil];
            dragging=hover=NO; progress=0; hostID=0;
            if (direct && [NSRunningApplication runningApplicationsWithBundleIdentifier:bundle].count==0) return -1;
            return 0;
        }
        NSPoint mouse = NSEvent.mouseLocation;
        hover=workArea.size.height>=compact+panelMaxHeight+16 && bar.visible && NSPointInRect(mouse,bar.frame);
        updatePanelHover(mouse);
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

