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

enum { width = 280, compact = 36, stripY = 165, section = 208,
       baseHeight = compact + 2 * section + 30, count = 43 };
static int detail = baseHeight;
static HWND bar, owner;
static HMONITOR pinned;
static RECT area, frame;
static int dpi = 96, dx, dy, up, drag, focused, zh, dark, warn, moved, dirty;
static BarPosition saved;
static IconStroke strokes[3];
static wchar_t values[count][128];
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
static HWND inspector;
static int foreground(void) {
    HWND h = GetForegroundWindow();
    if (inspector && h == inspector)
        h = owner;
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
    return (RECT){px(10), px(10) + d, px(26), px(26) + d};
}
void setIconBars(const IconStroke *v) {
    if (!memcmp(strokes, v, sizeof(strokes)))
        return;
    memcpy(strokes, v, sizeof(strokes));
    RECT r = iconRect();
    InvalidateRect(bar, &r, FALSE);
}
void showValues(char **v, int n, int warning, const char *description) {
    if (n != count)
        return;
    warn = warning;
    for (int i = 0; i < n; i++)
        wide(v[i], values[i], 128);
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
                    fmax(opacity, fmin(1., .5 + (1.5 - sqrt(u * u + v * v)) * scale) * s.alpha);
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
static int measure(HDC dc, const wchar_t *text, HFONT font) {
    SIZE sz = {0};
    HGDIOBJ old = SelectObject(dc, font);
    GetTextExtentPoint32W(dc, text, (int)wcslen(text), &sz);
    SelectObject(dc, old);
    return (sz.cx * 96 + dpi - 1) / dpi;
}
// Reuse fonts across animation frames, recreating only after a DPI change.
static HFONT font(int id) {
    static int last;
    static HFONT fonts[9];
    static const int sizes[] = {11, 11, 13, 15, 21, 12, 12, 10, 16},
                     weights[] = {450, 550, 650, 680, 665, 555, 450, 450, 650};
    if (last != dpi) {
        for (int i = 0; i < 9; i++)
            if (fonts[i])
                DeleteObject(fonts[i]);
        memset(fonts, 0, sizeof(fonts));
        last = dpi;
    }
    if (!fonts[id])
        fonts[id] = CreateFontW(-px(sizes[id]), 0, 0, 0, weights[id], 0, 0, 0, DEFAULT_CHARSET, 0,
                                0, CLEARTYPE_QUALITY, 0, L"Segoe UI");
    return fonts[id];
}
// Detail coordinates start at compact even when offset() moves them above the meter.
static int trendTop(void) { return up ? detail - trendHeight : compact; }
static void invalidateTrend(void) {
    if (frame.bottom - frame.top <= px(compact)) return;
    int y = trendTop(), d = offset(y);
    RECT r = {px(10), px(y + 2) + d, px(270), px(y + trendHeight - 2) + d};
    InvalidateRect(bar, &r, FALSE);
}
static void drawTrend(HDC dc, DWORD rule, DWORD muted, DWORD accent) {
    if (!trendCount || detail == baseHeight) return;
    int y = trendTop(), d = offset(y);
    DWORD ink = reveal(trendActive ? accent : muted, y + 30);
    wchar_t range[96];
    swprintf(range, 96, L"%ls%.1f–%.1f tok/s", trendEstimated ? L"≈" : L"", trendLow, trendHigh);
    label(dc, zh ? L"速度趋势 · 24 秒" : L"Speed trend · 24s", 14, y + 6, 108, 18, muted, font(1), DT_LEFT);
    label(dc, range, 122, y + 6, 144, 18, muted, font(0), DT_RIGHT);
    fill(dc, 16, y + 58, 248, 1, 0, rule);
    POINT path[trendLimit + 3];
    int left = px(16), right = px(264), bottom = px(y + 58) + d;
    for (int i = 0; i < trendCount; i++) {
        path[i].x = left + (int)round((right - left) * trend[i].x);
        path[i].y = px(y + 28) + d + (int)round(px(26) * trend[i].y);
    }
    int tip = path[trendCount - 1].y;
    path[trendCount] = (POINT){right, tip};
    path[trendCount + 1] = (POINT){right, bottom};
    path[trendCount + 2] = (POINT){path[0].x, bottom};
    HGDIOBJ oldPen = SelectObject(dc, GetStockObject(NULL_PEN));
    HGDIOBJ oldBrush = SelectObject(dc, GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, color(blend(background, ink, .10)));
    Polygon(dc, path, trendCount + 3);
    HPEN pen = CreatePen(PS_SOLID, px(2), color(ink));
    if (pen) {
        SelectObject(dc, pen);
        Polyline(dc, path, trendCount + 1);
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
static void paint(HWND hwnd) {
    PAINTSTRUCT ps;
    HDC dst = BeginPaint(hwnd, &ps);
    if (!dst)
        return;
    DWORD bg = background = dark ? 0x202427 : 0xffffff, ink = dark ? 0xf5f8fa : 0x161d21,
          muted = dark ? 0xb5bfc7 : 0x536169, accent = dark ? 0x62e4b7 : 0x00765b;
    DWORD strip = dark ? 0x2e3439 : 0xeff2f4, rule = dark ? 0x40494f : 0xd9dfe3,
          outline = dark ? 0x50595f : 0xcdd5da, warning = dark ? 0xffc77c : 0x915000;
    int empty = !wcscmp(values[1], L"—");
    DWORD tint = warn ? warning : empty ? muted : accent;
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
    paintRect(dc, (RECT){b, b, w - b, h - b}, px(12) - b, bg);
    drawIcon(dc, tint, bg);
    SetBkMode(dc, TRANSPARENT);
    if (empty)
        label(dc, values[0], 32, 0, 123, 36, muted, font(1), DT_LEFT);
    else {
        label(dc, values[0], 32, 0, 32, 36, ink, font(1), DT_LEFT);
        label(dc, values[1], 64, 0, 54, 36, ink, font(wcslen(values[1]) < 6 ? 3 : 2), DT_RIGHT);
        label(dc, L"tok/s", 122, 0, 33, 36, muted, font(0), DT_LEFT);
    }
    fill(dc, 155, 11, 1, 14, 0, rule);
    label(dc, zh ? L"缓存命中" : L"Cache hit", 156, 0, 60, 36, ink, font(1), DT_CENTER);
    label(dc, values[2], 216, 0, 54, 36, wcscmp(values[2], L"—") ? accent : muted, font(2),
          DT_RIGHT);
    const wchar_t *tokens[] = {zh ? L"输入 Token" : L"Input tokens",
                               zh ? L"输出 Token" : L"Output tokens",
                               zh ? L"合计 Token" : L"Total tokens"};
    if (h > px(compact)) {
        if (up)
            paintRect(dc, (RECT){px(10), offset(0) - px(1), px(270), offset(0)}, 0, rule);
        else if (detail > baseHeight)
            fill(dc, 10, compact, 260, 1, 0, rule);
        // Icon and plot updates share one paint event. Skip the statistics below them.
        drawTrend(dc, rule, muted, accent);
        if (h == px(detail) && detail > baseHeight &&
            (up ? r.top >= h - px(compact + trendHeight) : r.bottom <= px(compact + trendHeight)))
            goto finish;
        int first = compact + (up ? 0 : detail - baseHeight);
        for (int g = 0; g < 2; g++) {
            int y = first + g * section;
            wchar_t(*v)[128] = values + 5 + 19 * g;
            if (offset(y) + px(y) >= h)
                break;
            if (g || !up)
                fill(dc, 10, y, 260, 1, 0, rule);
            label(dc, v[0], 14, y + 1, 95, 28, ink, font(2), DT_LEFT);
            label(dc, v[1], 109, y + 1, 157, 28, muted, font(0), DT_RIGHT);
            fill(dc, 140, y + 29, 1, 42, 0, rule);
            for (int i = 0; i < 2; i++) {
                int x = i ? 153 : 14;
                label(dc, v[2 + 2 * i], x, y + 29, 113, 16, muted, font(0), DT_LEFT);
                wchar_t value[128];
                wcscpy(value, v[3 + 2 * i]);
                wchar_t *suffix = wcschr(value, L' ');
                int widthLeft = 113;
                if (suffix) {
                    *suffix++ = 0;
                    widthLeft -= measure(dc, suffix, font(6)) + 4;
                }
                HFONT f = font(measure(dc, value, font(4)) > widthLeft ? 8 : 4);
                label(dc, value, x, y + 45, widthLeft, 26, ink, f, DT_LEFT);
                if (suffix) {
                    int size = measure(dc, value, f);
                    int pos = min(size, widthLeft) + 4;
                    label(dc, suffix, x + pos, y + 52, 113 - pos, 18, muted, font(6), DT_LEFT);
                }
            }
            for (int i = 0; i < 5; i++) {
                int row = y + 74 + 17 * i;
                label(dc, v[6 + 2 * i], 14, row, 158, 17, muted, font(6), DT_LEFT);
                label(dc, v[7 + 2 * i], 172, row, 94, 17, ink, font(5), DT_RIGHT);
            }
            fill(dc, 10, y + stripY, 260, 36, 7, strip);
            for (int i = 0; i < 3; i++) {
                int x = 10 + (260 * i + 1) / 3, end = 10 + (260 * (i + 1) + 1) / 3;
                if (i)
                    fill(dc, x, y + stripY + 4, 1, 28, 0, rule);
                label(dc, tokens[i], x + 2, y + stripY + 3, end - x - 4, 14, muted, font(7),
                      DT_CENTER);
                label(dc, v[16 + i], x + 2, y + stripY + 17, end - x - 4, 16, ink, font(2),
                      DT_CENTER);
            }
        }
        int footer = first + 2 * section;
        fill(dc, 10, footer, 260, 1, 0, rule);
        label(dc, values[3], 14, footer, 190, 30, warn ? warning : muted, font(0), DT_LEFT);
        label(dc, values[4], 206, footer, 60, 30, muted, font(0), DT_RIGHT);
    }
finish:
    if (bitmap) {
        BitBlt(dst, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, prev);
        DeleteObject(bitmap);
    }
    if (mem)
        DeleteDC(mem);
    EndPaint(hwnd, &ps);
}
#include "panel_windows.h"
static LRESULT CALLBACK procedure(HWND hwnd, UINT msg, WPARAM w, LPARAM l) {
    switch (msg) {
    case WM_PAINT:
        paint(hwnd);
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_MOUSEACTIVATE:
        return MA_NOACTIVATE;
    case WM_LBUTTONDOWN: {
        KillTimer(hwnd, 1);
        POINT p = {GET_X_LPARAM(l), GET_Y_LPARAM(l)};
        ClientToScreen(hwnd, &p);
        if (DragDetect(hwnd, p)) {
            ReleaseCapture();
            SendMessageW(hwnd, WM_NCLBUTTONDOWN, HTCAPTION, MAKELPARAM(p.x, p.y));
        } else if (GetForegroundWindow() == owner || (inspector && GetForegroundWindow() == inspector))
            SetTimer(hwnd, 1, GetDoubleClickTime(), NULL);
        return 0;
    }
    case WM_TIMER:
        if (w == 1) {
            KillTimer(hwnd, 1);
            postPanel(panelOpen);
            return 0;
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
    case WM_LBUTTONDBLCLK:
        KillTimer(hwnd,1);
        saved = (BarPosition){0};
        pinned = NULL;
        moved = 1;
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
    detail = baseHeight;
    if (trendCount && area.bottom - area.top >= px(baseHeight + trendHeight + 12))
        detail += trendHeight;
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
        HRGN region = CreateRoundRectRgn(0, 0, w + 1, h + 1, 2 * px(12), 2 * px(12));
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
        KillTimer(bar, 1);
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
            if (inspector)
                InvalidateRect(inspector, NULL, FALSE);
            InvalidateRect(bar, NULL, FALSE);
        }
    }
    POINT mouse;
    GetCursorPos(&mouse);
    return !inspector && focused && area.bottom - area.top >= px(baseHeight + 12) &&
                   PtInRect(&frame, mouse)
               ? 2
               : 1;
}
