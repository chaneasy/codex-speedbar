//go:build windows

package main

import (
	"fmt"
	"path/filepath"
	"strings"
	"syscall"
	"time"
	"unsafe"
)

// The Windows build uses Win32 directly. It needs no console, PowerShell,
// script policy changes, browser runtime, window hooks or input monitoring.
var (
	user         = syscall.NewLazyDLL("user32.dll")
	kernel       = syscall.NewLazyDLL("kernel32.dll")
	gdi          = syscall.NewLazyDLL("gdi32.dll")
	defProc      = user.NewProc("DefWindowProcW")
	getPos       = user.NewProc("GetCursorPos")
	getRect      = user.NewProc("GetWindowRect")
	move         = user.NewProc("SetWindowPos")
	getPID       = user.NewProc("GetWindowThreadProcessId")
	queryName    = kernel.NewProc("QueryFullProcessImageNameW")
	del          = gdi.NewProc("DeleteObject")
	selectObject = gdi.NewProc("SelectObject")
	textOut      = user.NewProc("DrawTextW")
	setInk       = gdi.NewProc("SetTextColor")
)

func ptr[T any](p *T) uintptr { return uintptr(unsafe.Pointer(p)) }
func wide(s string) *uint16   { w, _ := syscall.UTF16PtrFromString(s); return w }
func claim() bool {
	h, _, err := kernel.NewProc("CreateMutexW").Call(0, 1, ptr(wide(`Local\CodexSpeedbarWindow_v2`)))
	if h == 0 {
		return false
	}
	if err == syscall.Errno(183) {
		syscall.CloseHandle(syscall.Handle(h))
		return false
	}
	return true
}

type point struct{ X, Y int32 }
type rect struct{ L, T, R, B int32 }
type msg struct {
	hwnd    uintptr
	kind    uint32
	w, l    uintptr
	stamp   uint32
	pt      point
	private uint32
}
type windowClass struct {
	style                            uint32
	callback                         uintptr
	classExtra, windowExtra          int32
	module, icon, cursor, background uintptr
	menu, name                       *uint16
}
type paint struct {
	dc                   uintptr
	erase                int32
	area                 rect
	restore, incremental int32
	reserved             [32]byte
}

var ui struct {
	hwnd, owner           uintptr
	focused               bool
	zh, dark, hover, drag bool
	dx, dy                int32
	grab                  point
	host, frame           rect
	data                  view
	dpi                   int32
}

func px(i int32) int32 { return (i*ui.dpi + 48) / 96 }
func local(en, zh string) string {
	if ui.zh {
		return zh
	}
	return en
}
func darkTheme() bool {
	// Read the current app theme preference only.
	var n uint32 = 4
	var light uint32
	result, _, _ := syscall.NewLazyDLL("advapi32.dll").NewProc("RegGetValueW").Call(0x80000001, ptr(wide(`Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`)), ptr(wide("AppsUseLightTheme")), 16, 0, ptr(&light), ptr(&n))
	return result == 0 && light == 0
}
func redraw(h uintptr) { user.NewProc("InvalidateRect").Call(h, 0, 0) }
func paintBar(h uintptr) {
	var ps paint
	dc, _, _ := user.NewProc("BeginPaint").Call(h, ptr(&ps))
	if dc == 0 {
		return
	}
	defer user.NewProc("EndPaint").Call(h, ptr(&ps))
	bg, ink, muted, accent, rule := uintptr(0xffffff), uintptr(0x292322), uintptr(0x746661), uintptr(0xd94651), uintptr(0xeee9e8)
	if ui.dark {
		bg, ink, muted, accent, rule = 0x211d1c, 0xf7f2f2, 0xb6aaa7, 0xffabb3, 0x433a38
	}
	fill := func(x, y, w, h int32, color uintptr) {
		b, _, _ := gdi.NewProc("CreateSolidBrush").Call(color)
		r := rect{px(x), px(y), px(x + w), px(y + h)}
		user.NewProc("FillRect").Call(dc, ptr(&r), b)
		del.Call(b)
	}
	fill(0, 0, 268, 246, bg)
	gdi.NewProc("SetBkMode").Call(dc, 1)
	font := func(size int32, weight uintptr) uintptr {
		v, _, _ := gdi.NewProc("CreateFontW").Call(uintptr(-px(size)), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, ptr(wide("Segoe UI")))
		return v
	}
	small, large := font(12, 450), font(14, 650)
	defer del.Call(small)
	defer del.Call(large)
	label := func(s string, x, y, w int32, col, f uintptr, right bool) {
		r := rect{px(x), px(y), px(x + w), px(y + 20)}
		flags := uintptr(0x20 | 0x04 | 0x8000 | 0x800)
		if right {
			flags |= 2
		}
		original, _, _ := selectObject.Call(dc, f)
		setInk.Call(dc, col)
		textOut.Call(dc, ptr(wide(s)), ^uintptr(0), ptr(&r), flags)
		selectObject.Call(dc, original)
	}
	for i := int32(0); i < 3; i++ {
		fill(12+i*5, 17-i*4, 3, 6+i*4, accent)
	}
	v := ui.data
	if v.speed == "—" {
		label(v.mode, 33, 7, 125, muted, small, false)
	} else {
		label(v.mode, 33, 7, 31, muted, small, false)
		label(v.speed, 64, 7, 60, ink, large, true)
		label("tok/s", 128, 7, 36, muted, small, false)
	}
	fill(166, 10, 1, 14, rule)
	label(local("Cache", "缓存"), 175, 7, 37, muted, small, false)
	label(v.cache, 211, 7, 46, accent, small, true)
	if ui.hover {
		fill(12, 34, 244, 1, rule)
		fill(12, 138, 244, 1, rule)
		labels := [7]string{local("Generation", "生成速度"), local("Turn average", "整轮均速"), local("Time to first token", "首字延迟"), local("Turn duration", "本轮耗时"), local("Input tokens", "输入 Token"), local("Output tokens", "输出 Token"), local("Total tokens", "合计 Token")}
		for i, value := range v.details() {
			y := int32(40 + i*23)
			if i >= 4 {
				y += 13
			}
			label(labels[i], 13, y, 120, muted, small, false)
			label(value, 132, y, 123, ink, small, true)
		}
		label(v.status, 13, 216, 177, accent, small, false)
		label(v.when, 193, 216, 62, muted, small, true)
	}
}
func mouse() point { var m point; getPos.Call(ptr(&m)); return m }
func wndproc(h, kind, w, l uintptr) uintptr {
	switch kind {
	case 0xf:
		paintBar(h)
		return 0
	case 0x14:
		return 1
	case 0x21:
		return 3 // MA_NOACTIVATE
	case 0x201:
		m := mouse()
		ui.drag = true
		ui.grab = point{m.X - ui.frame.L, m.Y - ui.frame.T}
		user.NewProc("SetCapture").Call(h)
		return 0
	case 0x200:
		if ui.drag {
			m := mouse()
			ui.dx = ui.host.R - m.X + ui.grab.X - px(268)
			ui.dy = m.Y - ui.grab.Y - ui.host.T
			place()
		}
		return 0
	case 0x202, 0x215:
		if ui.drag {
			ui.drag = false
			user.NewProc("ReleaseCapture").Call()
		}
		return 0
	case 0x203:
		ui.dx = px(22)
		ui.dy = px(58)
		place()
		return 0
	}
	r, _, _ := defProc.Call(h, kind, w, l)
	return r
}
func place() {
	h := int32(34)
	if ui.hover {
		h = 246
	}
	w := px(268)
	h = px(h)
	r := ui.host
	x := max(r.L+px(6), r.R-max(px(6), ui.dx)-w)
	y := max(r.T+px(6), min(r.T+ui.dy, r.B-h-px(6)))
	next := rect{x, y, x + w, y + h}
	if next == ui.frame && ui.focused {
		return
	}
	ui.frame = next
	ui.focused = true
	move.Call(ui.hwnd, ^uintptr(0), uintptr(x), uintptr(y), uintptr(w), uintptr(h), 0x50) // TOPMOST, NOACTIVATE | SHOWWINDOW
	region, _, _ := gdi.NewProc("CreateRoundRectRgn").Call(0, 0, uintptr(w+1), uintptr(h+1), uintptr(px(22)), uintptr(px(22)))
	ok, _, _ := user.NewProc("SetWindowRgn").Call(ui.hwnd, region, 1)
	if ok == 0 {
		del.Call(region)
	}
	redraw(ui.hwnd)
}
func foreground() bool {
	h, _, _ := user.NewProc("GetForegroundWindow").Call()
	if h == 0 {
		return false
	}
	if h != ui.owner {
		var pid uint32
		getPID.Call(h, ptr(&pid))
		process, err := syscall.OpenProcess(0x1000, false, pid)
		if err != nil {
			return false
		}
		defer syscall.CloseHandle(process)
		var buf [1024]uint16
		n := uint32(len(buf))
		ok, _, _ := queryName.Call(uintptr(process), 0, ptr(&buf[0]), ptr(&n))
		if ok == 0 {
			return false
		}
		switch strings.ToLower(filepath.Base(syscall.UTF16ToString(buf[:n]))) {
		case "codex.exe", "chatgpt.exe", "chatgpt-desktop.exe":
		default:
			return false
		}
		ui.owner = h
	}
	if minimized, _, _ := user.NewProc("IsIconic").Call(h); minimized != 0 {
		return false
	}
	dpi, _, _ := user.NewProc("GetDpiForWindow").Call(h)
	if dpi > 0 && int32(dpi) != ui.dpi {
		ui.dx = ui.dx * int32(dpi) / ui.dpi
		ui.dy = ui.dy * int32(dpi) / ui.dpi
		ui.dpi = int32(dpi)
	}
	ok, _, _ := getRect.Call(h, ptr(&ui.host))
	return ok != 0 && ui.host.R-ui.host.L > px(285) && ui.host.B-ui.host.T > px(264)
}
func selfTest() { fmt.Println(version) }
func runOverlay(s *sampler, done <-chan struct{}, direct bool) {
	user.NewProc("SetProcessDpiAwarenessContext").Call(^uintptr(3))
	lang, _, _ := kernel.NewProc("GetUserDefaultUILanguage").Call()
	ui.zh = lang&1023 == 4
	ui.dpi = 96
	ui.dx = 22
	ui.dy = 58
	mod, _, _ := kernel.NewProc("GetModuleHandleW").Call(0)
	cursor, _, _ := user.NewProc("LoadCursorW").Call(0, 32512)
	class := windowClass{style: 8, callback: syscall.NewCallback(wndproc), module: mod, cursor: cursor, name: wide("CodexSpeedbarOverlay")}
	if id, _, _ := user.NewProc("RegisterClassW").Call(ptr(&class)); id == 0 {
		return
	}
	h, _, _ := user.NewProc("CreateWindowExW").Call(0x08000088, ptr(class.name), ptr(wide("Codex Speedbar")), 0x80000000, 0, 0, 268, 34, 0, 0, mod, 0)
	if h == 0 {
		return
	}
	ui.hwnd = h
	defer user.NewProc("DestroyWindow").Call(h)
	var m msg
	var nextTheme time.Time
	for {
		for {
			ok, _, _ := user.NewProc("PeekMessageW").Call(ptr(&m), 0, 0, 0, 1)
			if ok == 0 {
				break
			}
			if m.kind == 0x12 {
				return
			}
			user.NewProc("DispatchMessageW").Call(ptr(&m))
		}
		delay := 80 * time.Millisecond
		if !foreground() {
			if ui.focused {
				user.NewProc("ShowWindow").Call(h, 0)
				ui.hover = false
				ui.focused = false
				ui.drag = false
				ui.owner = 0
			}
			if direct {
				return
			}
			delay = 350 * time.Millisecond
		} else {
			now := time.Now()
			if now.After(nextTheme) {
				ui.dark = darkTheme()
				nextTheme = now.Add(5 * time.Second)
				redraw(h)
			}
			if !ui.drag {
				m := mouse()
				r := ui.frame
				ui.hover = ui.focused && m.X >= r.L && m.X < r.R && m.Y >= r.T && m.Y < r.B
			} else {
				delay = 16 * time.Millisecond
			}
			v := format(s.update(now), ui.zh)
			if v != ui.data {
				ui.data = v
				redraw(h)
			}
			place()
		}
		select {
		case <-done:
			return
		case <-time.After(delay):
		}
	}
}
