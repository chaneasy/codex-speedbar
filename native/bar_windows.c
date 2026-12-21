// Win32 is responsible for window ownership, DPI and drawing only. Sampling,
// localization, motion and persistence live in the shared Rust core.
#define UNICODE
#define _UNICODE
#define WIN32_LEAN_AND_MEAN
#define _WIN32_WINNT 0x0A00
#include "bar.h"
#include "trend.h"
#include <math.h>
#include <shellscalingapi.h>
#include <string.h>
#include <wchar.h>
#include <windows.h>

#include "panel.h"
// A name can contain 128 Unicode scalars, each up to two UTF-16 units.
enum { width = 280, valueCapacity = 2 * 128 + 1 };
static int detail = compact;
static HWND bar, owner;
static HMONITOR pinned;
static RECT area, frame;
static int dpi = 96, dx, dy, up, drag, focused, zh, dark, warn, live, moved, dirty;
static BarPosition saved;
static IconStroke strokes[3];
static wchar_t values[valueCount][valueCapacity];
static HANDLE changes = INVALID_HANDLE_VALUE;
static double progress;
static ULONGLONG checkTheme;
static int px(int n) { return MulDiv(n, dpi, 96); }
static void wide(const char *src, wchar_t *dst, int capacity) {
    if (!MultiByteToWideChar(CP_UTF8, 0, src, -1, dst, capacity))
        dst[0] = 0;
}
int claimBar(void) {
    HANDLE lock = CreateMutexW(NULL, FALSE, L"Local\\CodexSpeedbarWindow_v2");
    if (!lock)
        return 0;
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        CloseHandle(lock);
        return 0;
    }
    // The named object is held until process exit.
    return 1;
}
int isChinese(void) { return zh; }
int reduceMotion(void) {
    BOOL enabled = TRUE;
    SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, &enabled, 0);
    return !enabled;
}
void wakeBar(void) {
    if (bar)
        PostMessageW(bar, WM_APP, 0, 0);
}
void watchLog(const char *path) {
    if (changes != INVALID_HANDLE_VALUE)
        FindCloseChangeNotification(changes);
    changes = INVALID_HANDLE_VALUE;
    dirty = 0;
    if (!path || !*path)
        return;
    wchar_t name[32768];
    wide(path, name, 32768);
    wchar_t *last = wcsrchr(name, L'\\');
    if (!last)
        last = wcsrchr(name, L'/');
    if (!last)
        return;
    *last = 0;
    changes = FindFirstChangeNotificationW(name, FALSE,
                                           FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE |
                                               FILE_NOTIFY_CHANGE_FILE_NAME);
}
int takeLogChange(void) {
    int result = dirty;
    dirty = 0;
    return result;
}
static BOOL CALLBACK pin(HMONITOR m, HDC dc, LPRECT r, LPARAM param) {
    (void)dc;
    (void)r;
    (void)param;
    MONITORINFOEXW info = {0};
    info.cbSize = sizeof(info);
    wchar_t name[64];
    wide(saved.display, name, 64);
    if (GetMonitorInfoW(m, (MONITORINFO *)&info) && !wcscmp(info.szDevice, name)) {
        pinned = m;
        return FALSE;
    }
    return TRUE;
}
void restorePosition(const char *display, double right, double top) {
    if (strlen(display) >= sizeof(saved.display))
        return;
    strcpy(saved.display, display);
    saved.right = right;
    saved.top = top;
    pinned = NULL;
    if (*display)
        EnumDisplayMonitors(NULL, NULL, pin, 0);
}
int takePosition(BarPosition *out) {
    if (!moved)
        return 0;
    moved = 0;
    *out = saved;
    return 1;
}
static int scale(HMONITOR m) {
    UINT x, y;
    return SUCCEEDED(GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &x, &y)) && x ? (int)x : 96;
}
static void finishDrag(void) {
    RECT r;
    if (!GetWindowRect(bar, &r) || EqualRect(&r, &frame))
        return;
    POINT mouse;
    GetCursorPos(&mouse);
    HMONITOR m = PtInRect(&r, mouse) ? MonitorFromPoint(mouse, MONITOR_DEFAULTTONEAREST)
                                     : MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST);
    MONITORINFOEXW info = {0};
    info.cbSize = sizeof(info);
    if (!GetMonitorInfoW(m, (MONITORINFO *)&info))
        return;
    if (!WideCharToMultiByte(CP_UTF8, 0, info.szDevice, -1, saved.display, sizeof(saved.display),
                             NULL, NULL))
        return;
    int y = up ? r.bottom - px(compact) : r.top;
    dpi = scale(m);
    area = info.rcWork;
    saved.right =
        max(px(6), min(area.right - r.left - px(width), area.right - area.left - px(width + 6))) *
        96. / dpi;
    saved.top = max(px(6), min(y - area.top, area.bottom - area.top - px(compact + 6))) * 96. / dpi;
    pinned = m;
    frame = r;
    moved = 1;
}
static int foreground(void) {
    HWND h = GetForegroundWindow();
    if (!h || !IsWindowEnabled(h) || IsIconic(h))
        return 0;
    if (h != owner) {
        wchar_t name[1024];
        if (GetWindow(h, GW_OWNER) || !GetClassNameW(h, name, 1024) || !wcscmp(name, L"#32770"))
            return 0;
        DWORD pid = 0, n = 1024;
        GetWindowThreadProcessId(h, &pid);
        HANDLE process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
        if (!process)
            return 0;
        BOOL found = QueryFullProcessImageNameW(process, 0, name, &n);
        CloseHandle(process);
        if (!found)
            return 0;
        const wchar_t *base = wcsrchr(name, L'\\');
        base = base ? base + 1 : name;
        if (_wcsicmp(base, L"Codex.exe") && _wcsicmp(base, L"ChatGPT.exe") &&
            _wcsicmp(base, L"ChatGPT-Desktop.exe"))
            return 0;
        if (focused)
            ShowWindow(bar, SW_HIDE);
        focused = drag = 0;
        owner = h;
    }
    HMONITOR m = pinned ? pinned : MonitorFromWindow(owner, MONITOR_DEFAULTTONEAREST);
    MONITORINFO info = {0};
    info.cbSize = sizeof(info);
    if (!GetMonitorInfoW(m, &info)) {
        pinned = NULL;
        return 0;
    }
    area = info.rcWork;
    dpi = scale(m);
    dx = pinned ? (int)round(saved.right * dpi / 96.) : px(16);
    dy = pinned ? (int)round(saved.top * dpi / 96.) : px(16);
    return area.right - area.left >= px(width + 12) && area.bottom - area.top >= px(compact + 12);
}
static int offset(int y) {
    return !up ? 0 : frame.bottom - frame.top - px(compact) - (y < compact ? 0 : px(detail));
}
static RECT iconRect(void) {
    int d = offset(0);
    return (RECT){px(12), px(15) + d, px(28), px(31) + d};
}
void setIconBars(const IconStroke *v) {
    if (!memcmp(strokes, v, sizeof(strokes))) return;
    memcpy(strokes, v, sizeof(strokes));
    RECT r = iconRect();
    InvalidateRect(bar, &r, FALSE);
}
void showValues(char **v, int n, int warning, int active, const char *description) {
    if (n != valueCount) return;
    warn = warning;
    live = active;
    for (int i = 0; i < n; i++)
        wide(v[i], values[i], valueCapacity);
    wchar_t text[4096];
    wide(description, text, 4096);
    SetWindowTextW(bar, text);
    InvalidateRect(bar, NULL, FALSE);
}
static DWORD blend(DWORD a, DWORD b, double t) {
    DWORD result = 0;
    for (int i = 0; i < 24; i += 8) {
        double x = (a >> i) & 255, y = (b >> i) & 255;
        result |= (DWORD)round(x + (y - x) * t) << i;
    }
    return result;
}
static COLORREF color(DWORD rgb) { return RGB(rgb >> 16, (rgb >> 8) & 255, rgb & 255); }
static void drawIcon(HDC dc, DWORD tint, DWORD bg) {
    RECT r = iconRect();
    int n = r.right - r.left;
    if (n < 1 || n > 128)
        return;
    static DWORD pixels[128 * 128];
    double scale = n / 16.;
    for (int y = 0; y < n; y++)
        for (int x = 0; x < n; x++) {
            double opacity = 0;
            for (int i = 0; i < 3; i++) {
                IconStroke s = strokes[i];
                if (!s.alpha)
                    continue;
                double u = (x + .5) / scale - s.x, v = 14.5 - (y + .5) / scale;
                double t = fmin(1., fmax(0., (u * s.dx + v * s.dy) / (s.dx * s.dx + s.dy * s.dy)));
                u -= t * s.dx;
                v -= t * s.dy;
                opacity =
                    fmax(opacity, fmin(1., .5 + (1.5 - sqrt(u * u + v * v)) * scale) * s.alpha * (.55 + .225 * i));
            }
            pixels[y * n + x] = blend(bg, tint, opacity);
        }
    BITMAPINFO info = {0};
    info.bmiHeader = (BITMAPINFOHEADER){.biSize = sizeof(BITMAPINFOHEADER),
                                        .biWidth = n,
                                        .biHeight = -n,
                                        .biPlanes = 1,
                                        .biBitCount = 32};
    SetDIBitsToDevice(dc, r.left, r.top, n, n, 0, 0, 0, n, pixels, &info, DIB_RGB_COLORS);
}
static DWORD background;
static DWORD reveal(DWORD ink, int y) {
    if (y < compact || progress == 1)
        return ink;
    int height = frame.bottom - frame.top;
    int dist = up ? px(y + 10) + offset(y) : height - px(y + 10);
    double fade = fmin(1., (double)(px(detail) - height) / px(26)) *
                  fmin(1., fmax(0., 1. - (double)dist / px(32)));
    return blend(ink, background, fade);
}
static void paintRect(HDC dc, RECT r, int radius, DWORD rgb) {
    HBRUSH brush = CreateSolidBrush(color(rgb));
    if (!brush)
        return;
    if (radius) {
        HRGN region =
            CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, 2 * radius, 2 * radius);
        if (region) {
            FillRgn(dc, region, brush);
            DeleteObject(region);
        }
    } else
        FillRect(dc, &r, brush);
    DeleteObject(brush);
}
static void fill(HDC dc, int x, int y, int w, int h, int radius, DWORD rgb) {
    int dy = offset(y);
    RECT r = {px(x), px(y) + dy, px(x + w), px(y + h) + dy};
    paintRect(dc, r, px(radius), reveal(rgb, y));
}
static void label(HDC dc, const wchar_t *text, int x, int y, int w, int h, DWORD rgb, HFONT font,
                  UINT align) {
    int d = offset(y);
    RECT r = {px(x), px(y) + d, px(x + w), px(y + h) + d};
    if (!*text || r.bottom <= 0 || r.top >= frame.bottom - frame.top)
        return;
    HGDIOBJ old = SelectObject(dc, font);
    SetTextColor(dc, color(reveal(rgb, y)));
    DrawTextW(dc, text, -1, &r, align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
    SelectObject(dc, old);
}
// Shade a single segment of a plot down to its baseline. Draw the vertical
// strips in the current clip, so a partially exposed panel stays clipped.
static void shadeSegment(HDC dc, POINT a, POINT b, int bottom, int height, DWORD ink) {
    if (b.x <= a.x || height <= 0) return;
    POINT area[] = {a, b, {b.x, bottom}, {a.x, bottom}};
    HRGN region = CreatePolygonRgn(area, 4, WINDING);
    if (!region) return;
    int saved = SaveDC(dc);
    if (saved) {
        ExtSelectClipRgn(dc, region, RGN_AND);
        for (int y = min(a.y, b.y); y < bottom; y++) {
            RECT scan = {a.x, y, b.x, y + 1};
            SetDCBrushColor(dc, color(blend(background, ink, .2 * (bottom - y) / height)));
            FillRect(dc, &scan, GetStockObject(DC_BRUSH));
        }
        RestoreDC(dc, saved);
    }
    DeleteObject(region);
}
#include "panel_windows.h"
static void invalidateTrend(void) {
    int d = offset(0);
    RECT r = {px(plotLeft - 7), px(7) + d, px(plotRight + 7), px(39) + d};
    InvalidateRect(bar, &r, FALSE);
}
static void drawTrend(HDC dc) {
    if (!trendCount) return;
    int d = offset(0);
    DWORD ink = panelColor(dark, trendActive ? 12 : 13);
    POINT path[trendLimit];
    int left = px(wcslen(values[1]) >= 6 ? plotLeft + 12 : plotLeft), right = px(plotRight),
        bottom = px(plotBottom) + d;
    for (int i = 0; i < trendCount; i++) {
        path[i].x = left + (int)round((right - left) * trend[i].x);
        path[i].y = px(plotTop) + d + (int)round(px(plotHeight) * trend[i].y);
    }
    int tip = path[trendCount - 1].y;
    right = path[trendCount - 1].x;
    HGDIOBJ oldPen = SelectObject(dc, GetStockObject(NULL_PEN));
    HGDIOBJ oldBrush = SelectObject(dc, GetStockObject(DC_BRUSH));
    for (int i = 1; i < trendCount; i++)
        shadeSegment(dc, path[i - 1], path[i], bottom, px(plotBottom - plotTop), ink);
    HPEN pen = CreatePen(PS_SOLID, px(2), color(ink));
    if (pen) {
        SelectObject(dc, pen);
        Polyline(dc, path, trendCount);
        SelectObject(dc, GetStockObject(NULL_PEN));
        DeleteObject(pen);
    }
    if (trendPulse > 0) {
        int r = (int)round(px(3) * (1 + trendPulse));
        SetDCBrushColor(dc, color(blend(background, ink, .3 * (1 - trendPulse))));
        Ellipse(dc, right - r, tip - r, right + r, tip + r);
    }
    SetDCBrushColor(dc, color(ink));
    int r = px(3);
    Ellipse(dc, right - r, tip - r, right + r, tip + r);
    SelectObject(dc, oldBrush);
    SelectObject(dc, oldPen);
}
static void header(HDC dc, DWORD tint, int empty) {
    DWORD ink = panelColor(dark, 0), muted = panelColor(dark, 1);
    int badge = empty ? (zh ? 62 : 86) : 30;
    fill(dc, 34, 13, badge, 20, 5, panelColor(dark, warn ? 14 : live ? 5 : 3));
    label(dc, values[0], 34, 13, badge, 20, tint, panelFont(1, 11), DT_CENTER);
    if (!empty) {
        int d = offset(0), right = wcslen(values[1]) >= 6 ? plotLeft + 12 : plotLeft;
        RECT speed = {px(70), d + px(11), px(right - 4), d + px(35)};
        HGDIOBJ old = SelectObject(dc, panelFont(1, 18));
        SetTextColor(dc, color(ink));
        drawMeasurement(dc, speed, 1, 18, values[1], L"tok/s", muted, DT_LEFT);
        SelectObject(dc, old);
    }
    if (empty && warn)
        label(dc, zh ? L"请检查本地数据" : L"Check chat data", zh ? 104 : 128, 13, zh ? 99 : 80, 20, tint,
              panelFont(0, 10), DT_LEFT);
    DWORD hit = values[2][0] == L'*' ? panelColor(dark, 6) : panelColor(dark, 8);
    label(dc, values[2], 211, 6, 55, 20, wcscmp(values[2], L"—") ? hit : muted, panelFont(1, 14), DT_RIGHT);
    label(dc, zh ? L"缓存命中" : L"Cache hit", 210, 25, 56, 14, muted, panelFont(0, 10), DT_RIGHT);
    drawTrend(dc);
    fill(dc, 13, 45, 14, 11, 4, muted);
    fill(dc, 14, 46, 12, 9, 3, background);
    for (int i = 0; i < 3; i++)
        fill(dc, 16 + i * 3, 50, 1, 1, 0, muted);
    label(dc, values[4], sessionValueX, 42, sessionWidth, sessionRowHeight,
          wcscmp(values[3], L"—") ? ink : muted, panelFont(1, 11), DT_LEFT);
    int idSize = 10;
    for (; idSize > 8; --idSize) {
        SIZE extent = {0};
        HGDIOBJ old = SelectObject(dc, panelFont(2, idSize));
        GetTextExtentPoint32W(dc, values[3], (int)wcslen(values[3]), &extent);
        SelectObject(dc, old);
        if (extent.cx <= px(sessionWidth)) break;
    }
    const wchar_t *idText =
        wcscmp(values[3], L"—") ? values[3] : (zh ? L"会话 ID 暂不可用" : L"Chat ID unavailable");
    label(dc, idText, sessionValueX, 58, sessionWidth, sessionRowHeight, muted, panelFont(2, idSize),
          DT_LEFT);
}
static void paint(HWND hwnd) {
    PAINTSTRUCT ps;
    HDC dst = BeginPaint(hwnd, &ps);
    if (!dst) return;
    DWORD bg = background = panelColor(dark, 7), rule = panelColor(dark, 4), outline = panelColor(dark, 11);
    int empty = !wcscmp(values[1], L"—");
    DWORD tint = panelColor(dark, warn ? 6 : live ? 12 : 1);
    RECT ir = iconRect(), r = ps.rcPaint;
    if (r.left >= ir.left && r.right <= ir.right && r.top >= ir.top && r.bottom <= ir.bottom) {
        drawIcon(dst, tint, bg);
        EndPaint(hwnd, &ps);
        return;
    }
    int w = px(width), h = frame.bottom - frame.top;
    HDC mem = CreateCompatibleDC(dst);
    HBITMAP bitmap = mem ? CreateCompatibleBitmap(dst, w, h) : NULL;
    HDC dc = bitmap ? mem : dst;
    HGDIOBJ prev = bitmap ? SelectObject(mem, bitmap) : NULL;
    paintRect(dc, (RECT){0, 0, w, h}, 0, outline);
    int b = px(1);
    paintRect(dc, (RECT){b, b, w - b, h - b}, px(15) - b, bg);
    drawIcon(dc, tint, bg);
    SetBkMode(dc, TRANSPARENT);
    header(dc, tint, empty);
    if (h > px(compact)) {
        if (up) paintRect(dc, (RECT){px(14), offset(0) - px(1), px(266), offset(0)}, 0, rule);
        int top = panelTop();
        if (r.bottom > top && r.top < top + px(panelHeight)) drawPanel(dc, top);
    }
    if (bitmap) {
        BitBlt(dst, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, prev);
        DeleteObject(bitmap);
    }
    if (mem)
        DeleteDC(mem);
    EndPaint(hwnd, &ps);
}
static LRESULT CALLBACK procedure(HWND hwnd, UINT msg, WPARAM w, LPARAM l) {
    switch (msg) {
    case WM_PAINT:
        paint(hwnd);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_MOUSEACTIVATE:
        return MA_NOACTIVATE;
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK: {
        int x = MulDiv(GET_X_LPARAM(l), 96, dpi);
        int y = MulDiv(GET_Y_LPARAM(l) - panelTop(), 96, dpi);
        if (msg == WM_LBUTTONDBLCLK && GET_Y_LPARAM(l) >= offset(0) &&
            GET_Y_LPARAM(l) < offset(0) + px(compact)) {
            saved = (BarPosition){0};
            pinned = NULL;
            moved = 1;
            return 0;
        }
        POINT p = {GET_X_LPARAM(l), GET_Y_LPARAM(l)};
        ClientToScreen(hwnd, &p);
        if (DragDetect(hwnd, p)) {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, MAKELPARAM(p.x, p.y));
        } else if (GetForegroundWindow() == owner) {
            panelX = x;
            panelY = y;
            postPanel(panelClick);
        }
        return 0;
    }
    case WM_MOUSEWHEEL:
        scrollPanel(-(double)GET_WHEEL_DELTA_WPARAM(w) * scrollStep / WHEEL_DELTA);
        return 0;
    case WM_SETCURSOR:
        if (LOWORD(l) == HTCLIENT) {
            POINT p;
            GetCursorPos(&p);
            ScreenToClient(hwnd, &p);
            if (panelHit(MulDiv(p.x, 96, dpi), MulDiv(p.y - panelTop(), 96, dpi))) {
                SetCursor(LoadCursorW(NULL, IDC_HAND));
                return TRUE;
            }
        }
        break;
    case WM_ENTERSIZEMOVE:
        drag = 1;
        return 0;
    case WM_EXITSIZEMOVE:
        if (drag) {
            drag = 0;
            finishDrag();
        }
        return 0;
    case WM_DISPLAYCHANGE:
        pinned = NULL;
        if (saved.display[0])
            EnumDisplayMonitors(NULL, NULL, pin, 0);
        break;
    case WM_SETTINGCHANGE:
        checkTheme = 0;
        break;
    case WM_DESTROY:
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, w, l);
}
void setupBar(void) {
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    zh = PRIMARYLANGID(GetUserDefaultUILanguage()) == LANG_CHINESE;
    WNDCLASSW cls = {0};
    cls.style = CS_DBLCLKS;
    cls.lpfnWndProc = procedure;
    cls.hInstance = GetModuleHandleW(NULL);
    cls.hCursor = LoadCursorW(NULL, IDC_ARROW);
    cls.lpszClassName = L"CodexSpeedbarOverlay";
    if (RegisterClassW(&cls))
        bar = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, cls.lpszClassName,
                              L"Codex Speedbar", WS_POPUP, 0, 0, width, compact, NULL, NULL,
                              cls.hInstance, NULL);
}
void presentBar(double fraction) {
    progress = fraction;
    detail = compact + panelHeight;
    int w = px(width), h = px(compact) + (int)round((px(detail) - px(compact)) * progress);
    int gap = px(6), height = area.bottom - area.top;
    int x = max(area.left + gap, area.right - max(gap, dx) - w);
    int top = max(gap, min(dy, height - px(compact) - gap));
    int above = top > height - px(compact) - top;
    if (above)
        top -= h - px(compact);
    int y = area.top + max(gap, min(top, height - h - gap));
    RECT next = {x, y, x + w, y + h};
    int raise = !focused || GetWindow(bar, GW_HWNDPREV) == owner;
    if (!EqualRect(&next, &frame) || raise || up != above) {
        up = above;
        frame = next;
        focused = 1;
        SetWindowPos(bar, HWND_TOP, x, y, w, h,
                     SWP_NOACTIVATE | SWP_SHOWWINDOW | (raise ? 0 : SWP_NOZORDER));
        HRGN region = CreateRoundRectRgn(0, 0, w + 1, h + 1, 2 * px(15), 2 * px(15));
        if (region && !SetWindowRgn(bar, region, TRUE))
            DeleteObject(region);
        InvalidateRect(bar, NULL, FALSE);
    }
    UpdateWindow(bar);
}
int tickBar(int direct, int moving, int pulse) {
    if (!bar)
        return -1;
    DWORD countHandles = changes == INVALID_HANDLE_VALUE ? 0 : 1;
    DWORD timeout = focused ? (moving ? 16 : pulse ? 33 : 100) : 250;
    if (MsgWaitForMultipleObjectsEx(countHandles, &changes, timeout, QS_ALLINPUT,
                                    MWMO_INPUTAVAILABLE) == WAIT_OBJECT_0 &&
        countHandles) {
        dirty = 1;
        if (!FindNextChangeNotification(changes)) {
            FindCloseChangeNotification(changes);
            changes = INVALID_HANDLE_VALUE;
        }
    }
    MSG msg;
    while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message == WM_QUIT)
            return -1;
        DispatchMessageW(&msg);
    }
    if (!foreground()) {
        panelAction = 0;
        if (focused)
            ShowWindow(bar, SW_HIDE);
        focused = drag = 0;
        return direct && !IsWindow(owner) ? -1 : 0;
    }
    if (drag)
        return 3;
    if (GetTickCount64() >= checkTheme) {
        checkTheme = GetTickCount64() + 5000;
        DWORD light = 1, n = sizeof(light);
        RegGetValueW(HKEY_CURRENT_USER,
                     L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                     L"AppsUseLightTheme", RRF_RT_REG_DWORD, NULL, &light, &n);
        if (dark != !light) {
            dark = !light;
            InvalidateRect(bar, NULL, FALSE);
        }
    }
    POINT mouse;
    GetCursorPos(&mouse);
    int hover = focused && area.bottom - area.top >= px(compact + panelMaxHeight + 12) &&
                PtInRect(&frame, mouse);
    if (hover && progress == 1.)
        hoverPanel(MulDiv(mouse.x - frame.left, 96, dpi),
                   MulDiv(mouse.y - frame.top - panelTop(), 96, dpi));
    else
        hoverPanel(-1, -1);
    return hover ? 2 : 1;
}

