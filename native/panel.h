#pragma once
// Commands use logical coordinates. Renderers copy the frame before returning.
enum { panelWidth = 760, panelHeight = 560 };
enum { panelOpen = 1, panelClick, panelPrev, panelNext, panelClose };
enum { panelText, panelBox, panelLine, panelDot, panelHot };
typedef struct {
    int kind, x, y, w, h, style, ink;
    char text[128];
} PanelItem;
// panelText: (x, centerY, width, fontSize); style uses bits 0/1 for right/center and 2 for semibold.
// panelLine: (x1,y1,x2,y2); panelDot: (centerX,centerY,radius,0); panelHot: hit area.
int takePanelEvent(int *x, int *y);
void showPanel(const PanelItem *items, int count);
void hidePanel(void);
int exportPanel(const char *bytes, int length, int json);
#ifdef __APPLE__
void drawPanelFixture(int dark);
#endif
