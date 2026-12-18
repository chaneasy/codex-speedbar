// Included by bar_windows.c. Only the inspector allocates a drawing buffer.
#include "panel.h"
#include <commdlg.h>
#include <windowsx.h>
static int panelAction, panelX, panelY, itemCount, wheelDelta;
static PanelItem *items;
static void postPanel(int event) {
    if (event == panelOpen && inspector) {
        SetForegroundWindow(inspector);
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
static int ux(int x, RECT r) { return MulDiv(x, r.right, panelWidth); }
static int uy(int y, RECT r) { return MulDiv(y, r.bottom, panelHeight); }
static void panelPoint(HWND hwnd, int x, int y) {
    RECT r;
    GetClientRect(hwnd, &r);
    panelX = MulDiv(x, panelWidth, max(1, r.right));
    panelY = MulDiv(y, panelHeight, max(1, r.bottom));
}
static void drawInspector(HWND hwnd) {
    PAINTSTRUCT ps;
    HDC dst = BeginPaint(hwnd, &ps);
    RECT r;
    GetClientRect(hwnd, &r);
    HDC mem = CreateCompatibleDC(dst);
    HBITMAP bitmap = mem ? CreateCompatibleBitmap(dst, r.right, r.bottom) : NULL;
    HGDIOBJ prev = bitmap ? SelectObject(mem, bitmap) : NULL;
    HDC dc = bitmap ? mem : dst;
    DWORD palette[] = {dark ? 0xf5f8fa : 0x161d21, dark ? 0xb5bfc7 : 0x536169,
                       dark ? 0x62e4b7 : 0x00765b, dark ? 0x2e3439 : 0xeff2f4,
                       dark ? 0x40494f : 0xd9dfe3, dark ? 0x163f37 : 0xe2f5ee,
                       dark ? 0xffc77c : 0x915000};
    paintRect(dc, r, 0, dark ? 0x202427 : 0xffffff);
    SetBkMode(dc, TRANSPARENT);
    HFONT fonts[2][24] = {{0}};
    for (int i = 0; i < itemCount; i++) {
        const PanelItem *a = items + i;
        int x = ux(a->x, r), y = uy(a->y, r), w = ux(a->w, r), h = uy(a->h, r);
        DWORD ink = palette[a->ink];
        switch (a->kind) {
        case panelText: {
            int bold = !!(a->style & 4), size = min(23, a->h);
            HFONT *f = &fonts[bold][size];
            if (!*f)
                *f = CreateFontW(-h, 0, 0, 0, bold ? 600 : 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0,
                                 CLEARTYPE_QUALITY, 0, L"Segoe UI");
            HGDIOBJ old = SelectObject(dc, *f);
            RECT box = {x, y - h, x + w, y + h};
            wchar_t str[128];
            wide(a->text, str, 128);
            SetTextColor(dc, color(ink));
            DrawTextW(dc, str, -1, &box,
                      DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX |
                          ((a->style & 2)   ? DT_CENTER
                           : (a->style & 1) ? DT_RIGHT
                                            : DT_LEFT));
            SelectObject(dc, old);
            break;
        }
        case panelBox:
            paintRect(dc, (RECT){x, y, x + w, y + h}, ux(a->style, r), ink);
            break;
        case panelDot:
            paintRect(dc, (RECT){x - w, y - w, x + w, y + w}, w, ink);
            break;
        case panelLine: {
            HPEN pen = CreatePen(PS_SOLID, max(1, ux(a->style, r)), color(ink));
            if (pen) {
                HGDIOBJ old = SelectObject(dc, pen);
                MoveToEx(dc, x, y, NULL);
                LineTo(dc, w, h);
                SelectObject(dc, old);
                DeleteObject(pen);
            }
            break;
        }
        }
    }
    for (int i = 0; i < 2; i++)
        for (int j = 0; j < 24; j++)
            if (fonts[i][j])
                DeleteObject(fonts[i][j]);
    if (bitmap) {
        BitBlt(dst, 0, 0, r.right, r.bottom, mem, 0, 0, SRCCOPY);
        SelectObject(mem, prev);
        DeleteObject(bitmap);
    }
    if (mem)
        DeleteDC(mem);
    EndPaint(hwnd, &ps);
}
static LRESULT CALLBACK panelProc(HWND h, UINT msg, WPARAM w, LPARAM l) {
    switch (msg) {
    case WM_PAINT:
        drawInspector(h);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_CLOSE:
        postPanel(panelClose);
        return 0;
    case WM_KEYDOWN:
        if (w == VK_ESCAPE)
            postPanel(panelClose);
        if (w == VK_PRIOR || w == VK_LEFT)
            postPanel(panelPrev);
        if (w == VK_NEXT || w == VK_RIGHT)
            postPanel(panelNext);
        return 0;
    case WM_LBUTTONUP:
        panelPoint(h, GET_X_LPARAM(l), GET_Y_LPARAM(l));
        postPanel(panelClick);
        return 0;
    case WM_MOUSEWHEEL:
        wheelDelta += GET_WHEEL_DELTA_WPARAM(w);
        if (abs(wheelDelta) >= WHEEL_DELTA) {
            postPanel(wheelDelta > 0 ? panelPrev : panelNext);
            wheelDelta = 0;
        }
        return 0;
    case WM_SETCURSOR:
        if (LOWORD(l) == HTCLIENT) {
            POINT p;
            GetCursorPos(&p);
            ScreenToClient(h, &p);
            RECT r;
            GetClientRect(h, &r);
            for (int i = 0; i < itemCount; i++)
                if (items[i].kind == panelHot) {
                    const PanelItem *a = items + i;
                    RECT b = {ux(a->x, r), uy(a->y, r), ux(a->x + a->w, r), uy(a->y + a->h, r)};
                    if (PtInRect(&b, p)) {
                        SetCursor(LoadCursorW(NULL, IDC_HAND));
                        return TRUE;
                    }
                }
        }
        break;
    case WM_DPICHANGED: {
        RECT *to = (RECT *)l;
        SetWindowPos(h, NULL, to->left, to->top, to->right - to->left, to->bottom - to->top,
                     SWP_NOZORDER | SWP_NOACTIVATE);
        InvalidateRect(h, NULL, FALSE);
        return 0;
    }
    }
    return DefWindowProcW(h, msg, w, l);
}
void showPanel(const PanelItem *frameItems, int n) {
    if (!inspector) {
        WNDCLASSW cls = {0};
        cls.lpfnWndProc = panelProc;
        cls.hInstance = GetModuleHandleW(NULL);
        cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
        cls.lpszClassName = L"CodexSpeedbarInspector";
        if (!RegisterClassW(&cls) && GetLastError() != ERROR_CLASS_ALREADY_EXISTS)
            return;
        DWORD style = WS_CAPTION | WS_SYSMENU;
        RECT r = {0};
        AdjustWindowRectExForDpi(&r, style, FALSE, WS_EX_TOOLWINDOW, dpi);
        int dx = r.right - r.left, dy = r.bottom - r.top;
        double scale = fmin(dpi / 96., fmin((area.right - area.left - dx - 12) / (double)panelWidth,
                                            (area.bottom - area.top - dy - 12) / (double)panelHeight));
        int w = (int)(panelWidth * scale) + dx, h = (int)(panelHeight * scale) + dy;
        inspector = CreateWindowExW(WS_EX_TOOLWINDOW, cls.lpszClassName, L"Codex Speedbar", style,
                                    (area.right + area.left - w) / 2, (area.top + area.bottom - h) / 2,
                                    w, h, NULL, NULL, cls.hInstance, NULL);
        if (!inspector)
            return;
    }
    PanelItem *next = realloc(items, sizeof(*items) * n);
    if (!next)
        return;
    items = next;
    itemCount = n;
    memcpy(items, frameItems, sizeof(*items) * n);
    if (!IsWindowVisible(inspector)) {
        ShowWindow(inspector, SW_SHOWNORMAL);
        SetForegroundWindow(inspector);
    }
    InvalidateRect(inspector, NULL, FALSE);
}
void hidePanel(void) {
    int focusedHere = inspector && GetForegroundWindow() == inspector;
    if (inspector)
        DestroyWindow(inspector);
    inspector = NULL;
    free(items);
    items = NULL;
    itemCount = 0;
    panelAction = wheelDelta = 0;
    if (focusedHere && IsWindow(owner))
        SetForegroundWindow(owner);
}
int exportPanel(const char *bytes, int length, int json) {
    wchar_t name[32768];
    wcscpy(name, json ? L"speedbar.json" : L"speedbar.csv");
    OPENFILENAMEW save = {0};
    save.lStructSize = sizeof(save);
    save.hwndOwner = inspector;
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
