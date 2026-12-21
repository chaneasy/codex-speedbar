#pragma once
#include <stdlib.h>
// Drawing and hit coordinates are relative to the inline content, in points/DIPs.
enum { panelMaxHeight = 318 };
enum { panelHover = 1, panelClick, panelScroll };
enum { panelText, panelBox, panelLine, panelDot, panelHot, panelTooltip, panelClip, panelUnclip, panelArea };
// Keep in sync with the semantic color indices in src/panel/layout.rs.
static unsigned panelColor(int night, int index) {
    static const unsigned palette[][2] = {
        {0x192633, 0xF1F5FA}, {0x536477, 0xB0BED0}, // ink, muted
        {0x0665C8, 0x80BCFF}, {0xF4F7FA, 0x202E41}, // action, alternate row
        {0xDFE5EA, 0x354459}, {0xE5F2FF, 0x1D4167}, // rule, selection
        {0xA54C06, 0xFFBD73}, {0xFFFFFF, 0x14243A}, // warning, surface
        {0x007966, 0x5ED4BA}, {0xEAF0F5, 0x253448}, // cache, control
        {0xFFFFFF, 0x405069}, {0xD5DEE7, 0x41526A}, // active segment, outline
        {0x1473DF, 0x6FB5FF}, {0x637488, 0x96A8BF}, // chart, secondary
        {0xFFF3DF, 0x483425}, {0x438EE3, 0x80B8F2}, // notice, secondary task
    };
    return palette[index][!!night];
}
typedef struct {
    int kind, x, y, w, h, style, ink;
    char text[128];
} PanelItem;
// panelText: (x, centerY, width, fontSize); style uses bits 0/1 for right/center, 2 for semibold,
// 3 for fixed pitch, 4 for a value with an optional space-separated unit.
// panelTooltip: (tipX, tipY, maxWidth, fontSize), style is corner radius.
enum { tipPadX = 5, tipPadY = 3, tipArrow = 4, tipLeft = 10, tipRight = 109 };
// panelArea: area below a line segment, style is its baseline.
// panelLine: (x1,y1,x2,y2); panelDot: (centerX,centerY,radius,0); panelHot: hit area.
static int panelAction, panelX, panelY, itemCount, panelHeight;
static int scrollStep;
static double scrollDelta;
static PanelItem *items;
static void invalidatePanel(void);
static void postPanel(int event) {
    panelAction = event;
    wakeBar();
}
// Combine wheel events delivered in the same frame without losing trackpad motion.
static void scrollPanel(double delta) {
    if (!scrollStep || !delta || panelAction == panelClick) return;
    if (panelAction == panelScroll) {
        scrollDelta += delta;
    } else {
        scrollDelta = delta;
        postPanel(panelScroll);
    }
}
// Sample the pointer on the existing UI tick. Never replace a queued click or wheel event.
static void hoverPanel(int x, int y) {
    if (panelAction || !items) return;
    panelX = x;
    panelY = y;
    panelAction = panelHover;
}
static inline int panelHit(int x, int y) {
    for (int i = 0; i < itemCount; i++) {
        const PanelItem *a = items + i;
        if (a->kind == panelHot && x >= a->x && x < a->x + a->w && y >= a->y && y < a->y + a->h)
            return 1;
    }
    return 0;
}
int takePanelEvent(int *x, int *y, double *delta) {
    *x = panelX;
    *y = panelY;
    *delta = scrollDelta;
    int event = panelAction;
    panelAction = 0;
    return event;
}
void showPanel(const PanelItem *frameItems, int n, int height, int step) {
    PanelItem *next = realloc(items, sizeof(*items) * n);
    if (!next) return;
    items = next;
    itemCount = n;
    panelHeight = height;
    scrollStep = step;
    memcpy(items, frameItems, sizeof(*items) * n);
    invalidatePanel();
}
void hidePanel(void) {
    free(items);
    items = NULL;
    panelAction = itemCount = panelHeight = scrollStep = 0;
    invalidatePanel();
}
int exportPanel(const char *bytes, int length, int json);
