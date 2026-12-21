// Included by bar_windows.c. The meter and the inline scene share a paint buffer.
#include <commdlg.h>
#include <windowsx.h>
static void invalidatePanel(void) {
    InvalidateRect(bar, NULL, FALSE);
}
static int panelTop(void) {
    return up ? frame.bottom - frame.top - px(detail) : px(detail - panelHeight);
}
static HFONT panelFont(int face, int size) {
    static HFONT fonts[3][24];
    static int lastDpi;
    if (lastDpi != dpi) {
        for (int i = 0; i < 3; i++)
            for (int j = 0; j < 24; j++)
                if (fonts[i][j]) DeleteObject(fonts[i][j]);
        memset(fonts, 0, sizeof(fonts));
        lastDpi = dpi;
    }
    HFONT *f = &fonts[face][size];
    if (!*f)
        *f = CreateFontW(-px(size), 0, 0, 0, face == 1 ? 600 : 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                         CLEARTYPE_QUALITY, 0, face == 2 ? L"Consolas" : L"Segoe UI");
    return *f;
}
static void drawMeasurement(HDC dc, RECT box, int face, int size, const wchar_t *value, const wchar_t *unit,
                            DWORD muted, UINT align) {
    SIZE number = {0}, suffix = {0};
    int gap = px(3), width = box.right - box.left;
    for (;; size--) {
        SelectObject(dc, panelFont(0, min(10, size)));
        GetTextExtentPoint32W(dc, unit, (int)wcslen(unit), &suffix);
        SelectObject(dc, panelFont(face, size));
        GetTextExtentPoint32W(dc, value, (int)wcslen(value), &number);
        if (number.cx + gap + suffix.cx <= width || size <= 9) break;
    }
    if (align == DT_RIGHT) box.left += max(0, width - number.cx - gap - suffix.cx);
    if (align == DT_CENTER) box.left += max(0, (width - number.cx - gap - suffix.cx) / 2);
    DrawTextW(dc, value, -1, &box, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
    box.left += number.cx + gap;
    box.top += number.cy - suffix.cy;
    SelectObject(dc, panelFont(0, min(10, size)));
    SetTextColor(dc, color(muted));
    DrawTextW(dc, unit, -1, &box, DT_SINGLELINE | DT_VCENTER | DT_LEFT);
}
static void drawPanel(HDC dc, int top) {
    int savedClip = 0;
    for (int i = 0; i < itemCount; i++) {
        const PanelItem *a = items + i;
        int x = px(a->x), y = top + px(a->y), w = px(a->w), h = px(a->h);
        DWORD ink = reveal(panelColor(dark, a->ink), (up ? compact : detail - panelHeight) + a->y);
        switch (a->kind) {
        case panelClip:
            savedClip = SaveDC(dc);
            if (savedClip) IntersectClipRect(dc, x, y, px(a->x + a->w), top + px(a->y + a->h));
            break;
        case panelUnclip:
            if (savedClip) RestoreDC(dc, savedClip);
            savedClip = 0;
            break;
        case panelText: {
            int face = (a->style & 8) ? 2 : !!(a->style & 4), size = min(23, a->h);
            HGDIOBJ old = SelectObject(dc, panelFont(face, size));
            RECT box = {x, y - h, x + w, y + h};
            wchar_t str[128];
            wide(a->text, str, 128);
            SetTextColor(dc, color(ink));
            wchar_t *unit = (a->style & 16) ? wcschr(str, L' ') : NULL;
            if (unit) {
                *unit++ = 0;
                int row = (up ? compact : detail - panelHeight) + a->y;
                drawMeasurement(dc, box, face, size, str, unit, reveal(panelColor(dark, 1), row),
                                (a->style & 1) ? DT_RIGHT : DT_LEFT);
            } else {
                SIZE extent = {0};
                while (size > 9 && GetTextExtentPoint32W(dc, str, (int)wcslen(str), &extent) && extent.cx > w)
                    SelectObject(dc, panelFont(face, --size));
                DrawTextW(dc, str, -1, &box,
                          DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX |
                              ((a->style & 2)   ? DT_CENTER
                               : (a->style & 1) ? DT_RIGHT
                                                : DT_LEFT));
            }
            SelectObject(dc, old);
            break;
        }
        case panelTooltip: {
            wchar_t str[128];
            wide(a->text, str, 128);
            HGDIOBJ old = SelectObject(dc, panelFont(0, a->h));
            int dx = px(tipPadX), dy = px(tipPadY);
            UINT flags = DT_LEFT | DT_NOPREFIX;
            RECT text = {0};
            DrawTextW(dc, str, -1, &text, flags | DT_CALCRECT);
            if (text.right + 2 * dx > w) {
                SelectObject(dc, panelFont(0, a->h - 1));
                DrawTextW(dc, str, -1, &text, flags | DT_CALCRECT);
            }
            int arrow = px(tipArrow);
            text.left = max(px(tipLeft) + dx, min(x - text.right / 2, px(tipRight) - dx - text.right));
            text.top = y - arrow - dy - text.bottom;
            text.right += text.left;
            text.bottom += text.top;
            RECT bubble = {text.left - dx, text.top - dy, text.right + dx, text.bottom + dy};
            paintRect(dc, bubble, px(a->style), ink);
            POINT pointer[] = {{x - arrow, bubble.bottom - 1}, {x, y}, {x + arrow, bubble.bottom - 1}};
            HGDIOBJ oldPen = SelectObject(dc, GetStockObject(NULL_PEN));
            HGDIOBJ oldBrush = SelectObject(dc, GetStockObject(DC_BRUSH));
            SetDCBrushColor(dc, color(ink));
            Polygon(dc, pointer, 3);
            SelectObject(dc, oldBrush);
            SelectObject(dc, oldPen);
            SetTextColor(dc, color(background));
            DrawTextW(dc, str, -1, &text, flags);
            SelectObject(dc, old);
            break;
        }
        case panelBox:
            paintRect(dc, (RECT){x, y, x + w, y + h}, px(a->style), ink);
            break;
        case panelDot:
            paintRect(dc, (RECT){x - w, y - w, x + w, y + w}, w, ink);
            break;
        case panelArea:
            shadeSegment(dc,(POINT){x,y},(POINT){w,top+h},top+px(a->style),px(60),ink);
            break;
        case panelLine: {
            HPEN pen = CreatePen(PS_SOLID, max(1, px(a->style)), color(ink));
            if (pen) {
                HGDIOBJ old = SelectObject(dc, pen);
                MoveToEx(dc, x, y, NULL);
                LineTo(dc, w, top + h);
                SelectObject(dc, old);
                DeleteObject(pen);
            }
            break;
        }
        }
    }
}
int exportPanel(const char *bytes, int length, int json) {
    wchar_t name[32768];
    wcscpy(name, json ? L"speedbar.json" : L"speedbar.csv");
    OPENFILENAMEW save = {0};
    save.lStructSize = sizeof(save);
    save.hwndOwner = bar;
    save.lpstrFilter = json ? L"JSON\0*.json\0" : L"CSV\0*.csv\0";
    save.lpstrDefExt = json ? L"json" : L"csv";
    save.lpstrFile = name;
    save.nMaxFile = 32768;
    save.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    if (!GetSaveFileNameW(&save))
        return CommDlgExtendedError() ? -1 : 0;
    HANDLE f = CreateFileW(name, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, NULL);
    if (f == INVALID_HANDLE_VALUE)
        return -1;
    DWORD written = 0;
    BOOL ok = WriteFile(f, bytes, length, &written, NULL);
    CloseHandle(f);
    return ok && written == (DWORD)length ? 1 : -1;
}
