#pragma once
#include <stdlib.h>
// Drawing and hit coordinates are relative to the inline content, in points/DIPs.
enum { panelMaxHeight = 266 };
enum { panelHover = 1, panelClick, panelPrev, panelNext };
enum { panelText, panelBox, panelLine, panelDot, panelHot, panelTooltip };
typedef struct {
    int kind, x, y, w, h, style, ink;
    char text[128];
} PanelItem;
// panelText: (x, centerY, width, fontSize); style uses bits 0/1 for right/center, 2 for semibold,
// 3 for fixed pitch, 4 for a centered value with an optional space-separated unit.
// panelTooltip: (tipX, tipY, maxWidth, fontSize), style is corner radius.
enum { tipPadX = 5, tipPadY = 3, tipArrow = 4, tipLeft = 11, tipRight = 104 };
// panelLine: (x1,y1,x2,y2); panelDot: (centerX,centerY,radius,0); panelHot: hit area.
// Measure an overview label with the same font used by the renderer.
int metricLabelWidth(const PanelItem *label);
static int panelAction, panelX, panelY, itemCount, panelHeight;
static PanelItem *items;
static void invalidatePanel(void);
static void postPanel(int event) {
    panelAction = event;
    wakeBar();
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
int takePanelEvent(int *x, int *y) {
    *x = panelX;
    *y = panelY;
    int event = panelAction;
    panelAction = 0;
    return event;
}
void showPanel(const PanelItem *frameItems, int n, int height) {
    PanelItem *next = realloc(items, sizeof(*items) * n);
    if (!next) return;
    items = next;
    itemCount = n;
    panelHeight = height;
    memcpy(items, frameItems, sizeof(*items) * n);
    invalidatePanel();
}
void hidePanel(void) {
    free(items);
    items = NULL;
    panelAction = itemCount = panelHeight = 0;
    invalidatePanel();
}
int exportPanel(const char *bytes, int length, int json);
