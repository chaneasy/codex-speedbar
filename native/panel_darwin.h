// Included by bar_darwin.m. Both windows share the same AppKit event loop.
#import "panel.h"
static NSPanel *inspector;
static int panelAction, panelX, panelY;
static pid_t hostPID;
static void postPanel(int event) {
    if (event == panelOpen && inspector.visible) {
        [inspector makeKeyAndOrderFront:nil];
        return;
    }
    panelAction = event;
    wakeBar();
}
int takePanelEvent(int *x, int *y) {
    *x = panelX;
    *y = panelY;
    int event = panelAction;
    panelAction = 0;
    return event;
}
@interface RequestPanel : NSPanel
@end
@implementation RequestPanel
- (BOOL)canBecomeKeyWindow {
    return YES;
}
- (void)cancelOperation:(id)sender {
    (void)sender;
    postPanel(panelClose);
}
- (void)performClose:(id)sender {
    (void)sender;
    postPanel(panelClose);
}
- (void)close {
    [self orderOut:nil];
    postPanel(panelClose);
}
- (void)sendEvent:(NSEvent *)event {
    if (event.type == NSEventTypeKeyDown && event.keyCode == 53) {
        postPanel(panelClose);
        return;
    }
    [super sendEvent:event];
}
- (void)keyDown:(NSEvent *)event {
    switch (event.keyCode) {
    case 123:
    case 116:
        postPanel(panelPrev);
        break;
    case 124:
    case 121:
        postPanel(panelNext);
        break;
    default:
        [super keyDown:event];
        break;
    }
}
@end
@interface RequestView : NSView {
    NSData *scene;
}
- (void)setItems:(const PanelItem *)items count:(int)n;
@end
@implementation RequestView
- (BOOL)isFlipped {
    return YES;
}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {
    (void)event;
    return YES;
}
- (BOOL)acceptsFirstResponder {
    return YES;
}
- (void)dealloc {
    [scene release];
    [super dealloc];
}
- (void)setItems:(const PanelItem *)items count:(int)n {
    [scene release];
    scene = [[NSData alloc] initWithBytes:items length:sizeof(*items) * n];
    [self setNeedsDisplay:YES];
    [self.window invalidateCursorRectsForView:self];
    NSMutableArray *names = [NSMutableArray array];
    for (int i = 0; i < n; i++)
        if (items[i].kind == panelText)
            [names addObject:@(items[i].text)];
    [self setAccessibilityLabel:[names componentsJoinedByString:@", "]];
}
- (void)resetCursorRects {
    const PanelItem *items = scene.bytes;
    for (NSUInteger i = 0; i < scene.length / sizeof(*items); i++) {
        PanelItem a = items[i];
        if (a.kind == panelHot)
            [self addCursorRect:NSMakeRect(a.x, a.y, a.w, a.h) cursor:NSCursor.pointingHandCursor];
    }
}
- (void)mouseDown:(NSEvent *)event {
    (void)event;
    [self.window makeFirstResponder:self];
}
- (void)mouseUp:(NSEvent *)event {
    NSPoint p = [self convertPoint:event.locationInWindow fromView:nil];
    panelX = (int)p.x;
    panelY = (int)p.y;
    postPanel(panelClick);
}
- (void)scrollWheel:(NSEvent *)event {
    static double next;
    if (event.timestamp < next || event.momentumPhase || !event.scrollingDeltaY)
        return;
    next = event.timestamp + .20;
    postPanel(event.scrollingDeltaY < 0 ? panelNext : panelPrev);
}
- (void)viewDidChangeEffectiveAppearance {
    [super viewDidChangeEffectiveAppearance];
    [self setNeedsDisplay:YES];
}
- (void)drawRect:(NSRect)dirty {
    BOOL dark = [[self.effectiveAppearance
        bestMatchFromAppearancesWithNames:@[ NSAppearanceNameAqua, NSAppearanceNameDarkAqua ]]
        isEqual:NSAppearanceNameDarkAqua];
    NSColor *colors[] = {rgb(dark ? 0xF5F8FA : 0x161D21), rgb(dark ? 0xB5BFC7 : 0x536169),
                         rgb(dark ? 0x62E4B7 : 0x00765B), rgb(dark ? 0x2E3439 : 0xEFF2F4),
                         rgb(dark ? 0x40494F : 0xD9DFE3), rgb(dark ? 0x163F37 : 0xE2F5EE),
                         rgb(dark ? 0xFFC77C : 0x915000)};
    [rgb(dark ? 0x202427 : 0xFFFFFF) setFill];
    NSRectFill(dirty);
    const PanelItem *items = scene.bytes;
    for (NSUInteger i = 0; i < scene.length / sizeof(*items); i++) {
        PanelItem a = items[i];
        NSColor *color = colors[a.ink];
        switch (a.kind) {
        case panelText: {
            int align = a.style & 3;
            text(@(a.text), a.x, a.y, a.w, a.h,
                 a.style & 4 ? NSFontWeightSemibold : NSFontWeightRegular, color,
                 align == 2   ? NSTextAlignmentCenter
                 : align == 1 ? NSTextAlignmentRight
                              : NSTextAlignmentLeft,
                 nil);
            break;
        }
        case panelBox: {
            NSRect box = NSMakeRect(a.x, a.y, a.w, a.h);
            [color setFill];
            if (a.style)
                [[NSBezierPath bezierPathWithRoundedRect:box xRadius:a.style yRadius:a.style] fill];
            else
                NSRectFill(box);
            break;
        }
        case panelLine: {
            NSBezierPath *line = [NSBezierPath bezierPath];
            line.lineWidth = a.style;
            line.lineCapStyle = NSLineCapStyleRound;
            [line moveToPoint:NSMakePoint(a.x, a.y)];
            [line lineToPoint:NSMakePoint(a.w, a.h)];
            [color setStroke];
            [line stroke];
            break;
        }
        case panelDot:
            [color setFill];
            [[NSBezierPath bezierPathWithOvalInRect:NSMakeRect(a.x - a.w, a.y - a.w, 2 * a.w, 2 * a.w)]
                fill];
            break;
        }
    }
}
@end
static BOOL previewPanel;
void showPanel(const PanelItem *items, int n) {
    @autoreleasepool {
        if (!inspector) {
            inspector = [[RequestPanel alloc]
                initWithContentRect:NSMakeRect(0, 0, panelWidth, panelHeight)
                          styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                                    NSWindowStyleMaskNonactivatingPanel
                            backing:NSBackingStoreBuffered
                              defer:NO];
            inspector.title = @"Codex Speedbar";
            inspector.releasedWhenClosed = NO;
            inspector.hidesOnDeactivate = NO;
            inspector.level = NSNormalWindowLevel;
            inspector.collectionBehavior = NSWindowCollectionBehaviorMoveToActiveSpace |
                                           NSWindowCollectionBehaviorFullScreenAuxiliary;
            inspector.contentView = [[[RequestView alloc]
                initWithFrame:NSMakeRect(0, 0, panelWidth, panelHeight)] autorelease];
            [inspector.contentView setAccessibilityElement:YES];
            [inspector.contentView setAccessibilityRole:NSAccessibilityGroupRole];
        }
        if (!inspector.visible && !previewPanel) {
            NSRect area = bar.screen.visibleFrame;
            if (NSIsEmptyRect(area))
                area = NSScreen.mainScreen.visibleFrame;
            CGFloat scale =
                MIN(1, MIN((area.size.width - 16) / panelWidth, (area.size.height - 60) / panelHeight));
            [inspector setContentSize:NSMakeSize(panelWidth * scale, panelHeight * scale)];
            inspector.contentView.bounds = NSMakeRect(0, 0, panelWidth, panelHeight);
            [inspector
                setFrameOrigin:NSMakePoint(round(NSMidX(area) - inspector.frame.size.width / 2),
                                           round(NSMidY(area) - inspector.frame.size.height / 2))];
            [inspector makeKeyAndOrderFront:nil];
            [inspector makeFirstResponder:inspector.contentView];
        }
        [(RequestView *)inspector.contentView setItems:items count:n];
    }
}
void hidePanel(void) {
    @autoreleasepool {
        panelAction = 0;
        [inspector orderOut:nil];
        [inspector release];
        inspector = nil;
    }
}
int exportPanel(const char *bytes, int length, int json) {
    @autoreleasepool {
        NSSavePanel *save = [NSSavePanel savePanel];
        save.nameFieldStringValue = json ? @"speedbar.json" : @"speedbar.csv";
        if ([save runModal] != NSModalResponseOK)
            return 0;
        return [[NSData dataWithBytes:bytes length:length] writeToURL:save.URL
                                                              options:NSDataWritingAtomic
                                                                error:nil]
                   ? 1
                   : -1;
    }
}
void drawPanelFixture(int dark) {
    @autoreleasepool {
        inspector.appearance =
            [NSAppearance appearanceNamed:dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
        NSView *view = inspector.contentView;
        NSBitmapImageRep *rep = [view bitmapImageRepForCachingDisplayInRect:view.bounds];
        [view cacheDisplayInRect:view.bounds toBitmapImageRep:rep];
        [[NSFileHandle fileHandleWithStandardOutput]
            writeData:[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}]];
    }
}
