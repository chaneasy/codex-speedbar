// Included by bar_darwin.m. The scene is part of the meter's cached text layer.
static NSString *meterDescription;
static void invalidatePanel(void) {
    @autoreleasepool {
        [labels release]; labels = nil;
        [bar.contentView setNeedsDisplay:YES];
        [bar invalidateCursorRectsForView:bar.contentView];
        NSMutableArray *names = [NSMutableArray array];
        if (meterDescription) [names addObject:meterDescription];
        for (int i = 0; i < itemCount; i++)
            if (items[i].kind == panelText || items[i].kind == panelTooltip)
                [names addObject:@(items[i].text)];
        [bar.contentView setAccessibilityLabel:[names componentsJoinedByString:@", "]];
    }
}
static void drawPanel(BOOL dark, int top) {
    NSColor *colors[16];
    for(int i=0;i<16;i++) colors[i]=rgb(panelColor(dark,i));
    for (int i = 0; i < itemCount; i++) {
        PanelItem a = items[i];
        a.y += top;
        if (a.kind == panelLine) a.h += top;
        NSColor *color = colors[a.ink];
        switch (a.kind) {
        case panelClip:
            [NSGraphicsContext saveGraphicsState];
            NSRectClip(NSMakeRect(a.x, a.y, a.w, a.h));
            break;
        case panelUnclip:
            [NSGraphicsContext restoreGraphicsState];
            break;
        case panelText: {
            if (a.style & 8) {
                NSFont *font = [NSFont monospacedSystemFontOfSize:a.h weight:NSFontWeightRegular];
                NSAttributedString *line = [[[NSAttributedString alloc] initWithString:@(a.text)
                    attributes:@{NSFontAttributeName:font, NSForegroundColorAttributeName:color}] autorelease];
                [line drawInRect:NSMakeRect(a.x, round(a.y - line.size.height/2), a.w, ceil(line.size.height))];
                break;
            }
            int align = a.style & 3;
            text(@(a.text), a.x, a.y, a.w, a.h,
                 a.style & 4 ? NSFontWeightSemibold : NSFontWeightRegular, color,
                 align == 2   ? NSTextAlignmentCenter
                 : align == 1 ? NSTextAlignmentRight
                              : NSTextAlignmentLeft,
                 a.style & 16 ? colors[1] : nil);
            break;
        }
        case panelTooltip: {
            NSAttributedString *tip;
            NSSize size;
            for (CGFloat fontSize = a.h; ; fontSize -= .5) {
                tip = [[[NSAttributedString alloc] initWithString:@(a.text)
                    attributes:@{NSFontAttributeName:[NSFont systemFontOfSize:fontSize],
                                 NSForegroundColorAttributeName:colors[7]}] autorelease];
                size = tip.size;
                if (size.width + 2*tipPadX <= a.w || fontSize <= 9) break;
            }
            CGFloat w = ceil(size.width) + 2*tipPadX, h = ceil(size.height) + 2*tipPadY;
            CGFloat left = MAX(tipLeft, MIN(round(a.x - w/2), tipRight - w));
            NSRect box = NSMakeRect(left, a.y - tipArrow - h, w, h);
            [color setFill];
            [[NSBezierPath bezierPathWithRoundedRect:box xRadius:a.style yRadius:a.style] fill];
            NSBezierPath *pointer = [NSBezierPath bezierPath];
            [pointer moveToPoint:NSMakePoint(a.x - tipArrow, NSMaxY(box) - 1)];
            [pointer lineToPoint:NSMakePoint(a.x, a.y)];
            [pointer lineToPoint:NSMakePoint(a.x + tipArrow, NSMaxY(box) - 1)];
            [pointer closePath];
            [pointer fill];
            [tip drawInRect:NSInsetRect(box, tipPadX, tipPadY)];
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
        case panelArea: {
            CGFloat baseline = a.style + top;
            NSBezierPath *path = [NSBezierPath bezierPath];
            [path moveToPoint:NSMakePoint(a.x, a.y)];
            [path lineToPoint:NSMakePoint(a.w, a.h + top)];
            [path lineToPoint:NSMakePoint(a.w, baseline)];
            [path lineToPoint:NSMakePoint(a.x, baseline)];
            [path closePath];
            shadePath(path, color, baseline - 60, baseline);
            break;
        }
        case panelLine: {
            NSBezierPath *line = [NSBezierPath bezierPath];
            line.lineWidth = a.style == 2 ? 1.7 : a.style;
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
