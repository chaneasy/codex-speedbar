//go:build windows

package main

import (
	"fmt"
	"math"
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
	updateWindow = user.NewProc("UpdateWindow")
	getPos       = user.NewProc("GetCursorPos")
	getWindow    = user.NewProc("GetWindow")
	getClassName = user.NewProc("GetClassNameW")
	systemParams = user.NewProc("SystemParametersInfoW")
	getDPI       = syscall.NewLazyDLL("shcore.dll").NewProc("GetDpiForMonitor")
	getRect      = user.NewProc("GetWindowRect")
	monitorFor   = user.NewProc("MonitorFromWindow")
	monitorAt    = user.NewProc("MonitorFromPoint")
	monitorInfo  = user.NewProc("GetMonitorInfoW")
	enumMonitors = user.NewProc("EnumDisplayMonitors")
	waitMessages = user.NewProc("MsgWaitForMultipleObjectsEx")
	move         = user.NewProc("SetWindowPos")
	getPID       = user.NewProc("GetWindowThreadProcessId")
	queryName    = kernel.NewProc("QueryFullProcessImageNameW")
	del          = gdi.NewProc("DeleteObject")
	selectObject = gdi.NewProc("SelectObject")
	textOut      = user.NewProc("DrawTextW")
	setDIBits    = gdi.NewProc("SetDIBitsToDevice")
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
	focused, expandUp     bool
	zh, dark, hover, drag bool
	dx, dy                int32
	saved                 placement
	pinned                uintptr
	path                  string
	workArea, frame       rect
	data                  view
	icon                  iconFrame
	pixels                []uint32
	motion                disclosure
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

func reducedMotion() bool {
	const spiGetClientAreaAnimation = 0x1042
	var enabled int32
	ok, _, _ := systemParams.Call(spiGetClientAreaAnimation, 0, ptr(&enabled), 0)
	return ok != 0 && enabled == 0
}

const (
	defaultGap     = 16
	panelWidth     = 280
	compactHeight  = 36
	stripTop       = 80 + (metricCount-2)*17
	sectionHeight  = stripTop + 43
	expandedHeight = compactHeight + 2*sectionHeight + 30
)

// The meter row stays at the anchored edge. Slide the details behind the
// opposite edge of the window without reversing their reading order.
func rowOffset(y int32) int32 {
	if !ui.expandUp {
		return 0
	}
	h := ui.frame.B - ui.frame.T
	if y < compactHeight {
		return h - px(compactHeight)
	}
	return h - px(expandedHeight) - px(compactHeight)
}

func iconRect() rect {
	dy := rowOffset(0)
	return rect{px(10), dy + px(10), px(26), dy + px(26)}
}

func revealColor(ink, bg uintptr, y int32) uintptr {
	if y < compactHeight || ui.motion.position == 1 {
		return ink
	}
	height := ui.frame.B - ui.frame.T
	distance := height - px(y+10)
	if ui.expandUp {
		distance = px(y+10) + rowOffset(y)
	}
	weight := min(1.0, float64(px(expandedHeight)-height)/float64(px(26)))
	weight *= min(1.0, max(0.0, 1-float64(distance)/float64(px(32))))
	return blend(ink, bg, weight)
}
func blend(ink, bg uintptr, weight float64) uintptr {
	var color uintptr
	for shift := 0; shift < 24; shift += 8 {
		a, b := float64((ink>>shift)&255), float64((bg>>shift)&255)
		color |= uintptr(math.Round(a+(b-a)*weight)) << shift
	}
	return color
}

// GDI uses COLORREF for brushes but 32-bit DIBs use 0xRRGGBB.
func bgr(c uintptr) uintptr { return (c&255)<<16 | (c & 0xff00) | (c>>16)&255 }

// Rasterize the three round-ended strokes into a small top-down bitmap. One
// blit replaces the entire icon without clearing the header between frames.
func drawIcon(dc, foreground, background uintptr) {
	n := px(26) - px(10)
	if int32(cap(ui.pixels)) < n*n {
		ui.pixels = make([]uint32, n*n)
	}
	pixels := ui.pixels[:n*n]
	scale := float64(n) / 16
	for y := int32(0); y < n; y++ {
		for x := int32(0); x < n; x++ {
			alpha := ui.icon.coverage((float64(x)+.5)/scale, (float64(y)+.5)/scale, scale)
			pixels[y*n+x] = uint32(blend(background, foreground, alpha))
		}
	}
	// BITMAPINFOHEADER, BI_RGB, one plane, 32 bits per pixel.
	info := [10]int32{40, n, -n, 1 | 32<<16}
	setDIBits.Call(dc, uintptr(px(10)), uintptr(iconRect().T), uintptr(n), uintptr(n), 0, 0, 0, uintptr(n), ptr(&pixels[0]), ptr(&info), 0)
}

func paintBar(h uintptr) {
	var ps paint
	dc, _, _ := user.NewProc("BeginPaint").Call(h, ptr(&ps))
	if dc == 0 {
		return
	}
	defer user.NewProc("EndPaint").Call(h, ptr(&ps))
	bg, ink, muted, accent := uintptr(0xffffff), uintptr(0x161d21), uintptr(0x536169), uintptr(0x00765b)
	strip, rule, outline, warning := uintptr(0xeff2f4), uintptr(0xd9dfe3), uintptr(0xcdd5da), uintptr(0x915000)
	if ui.dark {
		bg, ink, muted, accent = 0x202427, 0xf5f8fa, 0xb5bfc7, 0x62e4b7
		strip, rule, outline, warning = 0x2e3439, 0x40494f, 0x50595f, 0xffc77c
	}
	v := ui.data
	tint, status, hit := accent, muted, accent
	if v.speed == "—" {
		tint = muted
	}
	if v.warning {
		tint, status = warning, warning
	}
	if v.cache == "—" {
		hit = muted
	}
	if icon := iconRect(); ps.area.L >= icon.L && ps.area.T >= icon.T && ps.area.R <= icon.R && ps.area.B <= icon.B {
		drawIcon(dc, tint, bg)
		return
	}
	width, height := px(panelWidth), ui.frame.B-ui.frame.T
	// Present the entire resized frame in one blit.
	target := dc
	mem, _, _ := gdi.NewProc("CreateCompatibleDC").Call(target)
	if mem != 0 {
		defer gdi.NewProc("DeleteDC").Call(mem)
		bitmap, _, _ := gdi.NewProc("CreateCompatibleBitmap").Call(target, uintptr(width), uintptr(height))
		if bitmap != 0 {
			defer del.Call(bitmap)
			old, _, _ := selectObject.Call(mem, bitmap)
			defer selectObject.Call(mem, old)
			defer gdi.NewProc("BitBlt").Call(target, 0, 0, uintptr(width), uintptr(height), mem, 0, 0, 0x00cc0020)
			dc = mem
		}
	}
	paintRect := func(r rect, radius int32, color uintptr) {
		brush, _, _ := gdi.NewProc("CreateSolidBrush").Call(bgr(color))
		defer del.Call(brush)
		if radius == 0 {
			user.NewProc("FillRect").Call(dc, ptr(&r), brush)
			return
		}
		diameter := uintptr(2 * radius)
		region, _, _ := gdi.NewProc("CreateRoundRectRgn").Call(uintptr(r.L), uintptr(r.T), uintptr(r.R+1), uintptr(r.B+1), diameter, diameter)
		if region != 0 {
			gdi.NewProc("FillRgn").Call(dc, region, brush)
			del.Call(region)
		}
	}
	fill := func(x, y, w, h, r int32, color uintptr) {
		dy := rowOffset(y)
		if dy+px(y+h) <= 0 || dy+px(y) >= height {
			return
		}
		paintRect(rect{px(x), dy + px(y), px(x + w), dy + px(y+h)}, px(r), revealColor(color, bg, y))
	}
	paintRect(rect{0, 0, width, height}, 0, outline)
	border := px(1)
	paintRect(rect{border, border, width - border, height - border}, px(12)-border, bg)
	drawIcon(dc, tint, bg)
	gdi.NewProc("SetBkMode").Call(dc, 1)
	font := func(size int32, weight uintptr) uintptr {
		f, _, _ := gdi.NewProc("CreateFontW").Call(uintptr(-px(size)), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, ptr(wide("Segoe UI")))
		return f
	}
	const (
		left   = 0
		center = 1
		right  = 2
	)
	// Coordinates remain in DIPs until the final edge rounding.
	label := func(s string, x, y, w, h int32, col, f, align uintptr) {
		dy := rowOffset(y)
		if s == "" || dy+px(y) >= height || dy+px(y+h) <= 0 {
			return
		}
		r := rect{px(x), dy + px(y), px(x + w), dy + px(y+h)}
		original, _, _ := selectObject.Call(dc, f)
		defer selectObject.Call(dc, original)
		setInk.Call(dc, bgr(revealColor(col, bg, y)))
		flags := uintptr(0x20|0x04|0x8000|0x800) | align
		textOut.Call(dc, ptr(wide(s)), ^uintptr(0), ptr(&r), flags)
	}
	small, medium, bold := font(11, 450), font(11, 550), font(13, 650)
	defer del.Call(small)
	defer del.Call(medium)
	defer del.Call(bold)
	if v.speed == "—" {
		label(v.mode, 32, 0, 123, 36, muted, medium, left)
	} else {
		label(v.mode, 32, 0, 32, 36, ink, medium, left)
		speed := bold
		if len([]rune(v.speed)) < 6 {
			speed = font(15, 680)
			defer del.Call(speed)
		}
		label(v.speed, 64, 0, 54, 36, ink, speed, right)
		label("tok/s", 122, 0, 33, 36, muted, small, left)
	}
	fill(155, 11, 1, 14, 0, rule)
	label(local("Cache hit", "缓存命中"), 156, 0, 60, 36, ink, medium, center)
	label(v.cache, 216, 0, 54, 36, hit, bold, right)
	if height <= px(compactHeight) {
		return
	}
	large, detail, unit, caption := font(21, 665), font(12, 555), font(12, 450), font(10, 450)
	defer del.Call(large)
	defer del.Call(detail)
	defer del.Call(unit)
	defer del.Call(caption)
	measure := func(s string, f uintptr) int32 {
		var size point
		orig, _, _ := selectObject.Call(dc, f)
		words, _ := syscall.UTF16FromString(s)
		gdi.NewProc("GetTextExtentPoint32W").Call(dc, ptr(&words[0]), uintptr(len(words)-1), ptr(&size))
		selectObject.Call(dc, orig)
		return (size.X*96 + ui.dpi - 1) / ui.dpi
	}
	tokens := [3]string{local("Input tokens", "输入 Token"), local("Output tokens", "输出 Token"), local("Total tokens", "合计 Token")}
	for g, group := range [2]section{v.previous, v.session} {
		y := int32(compactHeight + g*sectionHeight)
		if rowOffset(y)+px(y) >= height {
			break
		}
		if g == 0 && ui.expandUp {
			edge := rowOffset(0)
			paintRect(rect{px(10), edge - px(1), px(270), edge}, 0, rule)
		} else {
			fill(10, y, 260, 1, 0, rule)
		}
		label(group.title, 14, y+1, 95, 28, ink, bold, left)
		label(group.note, 109, y+1, 157, 28, muted, small, right)
		fill(140, y+29, 1, 42, 0, rule)
		for i, x := range []int32{14, 153} {
			label(group.labels[i], x, y+29, 113, 16, muted, small, left)
			value, suffix, _ := strings.Cut(group.values[i], " ")
			width := int32(113)
			if suffix != "" {
				width -= measure(suffix, unit) + 4
			}
			f := large
			if measure(value, f) > width {
				f = font(16, 650)
				defer del.Call(f)
			}
			label(value, x, y+45, width, 26, ink, f, left)
			if suffix != "" {
				offset := min(width, measure(value, f)) + 4
				label(suffix, x+offset, y+52, 113-offset, 18, muted, unit, left)
			}
		}
		for i, name := range group.labels[2:] {
			top := y + 74 + int32(i)*17
			label(name, 14, top, 158, 17, muted, unit, left)
			label(group.values[i+2], 172, top, 94, 17, ink, detail, right)
		}
		fill(10, y+stripTop, 260, 36, 7, strip)
		for i, name := range tokens {
			x, end := int32(10+(260*i+1)/3), int32(10+(260*(i+1)+1)/3)
			if i > 0 {
				fill(x, y+stripTop+4, 1, 28, 0, rule)
			}
			label(name, x+2, y+stripTop+3, end-x-4, 14, muted, caption, center)
			label(group.tokens[i], x+2, y+stripTop+17, end-x-4, 16, ink, bold, center)
		}
	}
	fill(10, expandedHeight-30, 260, 1, 0, rule)
	label(v.status, 14, expandedHeight-30, 190, 30, status, small, left)
	label(v.when, 206, expandedHeight-30, 60, 30, muted, small, right)
}
func mouse() point { var m point; getPos.Call(ptr(&m)); return m }

// MONITORINFOEXW includes both the work area and the display device name.
type displayInfo struct {
	size         uint32
	bounds, work rect
	flags        uint32
	device       [32]uint16
}

func readDisplay(m uintptr) (displayInfo, bool) {
	var info displayInfo
	info.size = uint32(unsafe.Sizeof(info))
	ok, _, _ := monitorInfo.Call(m, ptr(&info))
	return info, ok != 0
}

var findPinned = syscall.NewCallback(func(m, dc, bounds, data uintptr) uintptr {
	info, ok := readDisplay(m)
	if ok && syscall.UTF16ToString(info.device[:]) == ui.saved.Display {
		ui.pinned = m
		return 0
	}
	return 1
})

// Re-resolve the saved display at startup and after a display change. Keep
// the preference when unplugged so reconnecting restores the old position.
func resolvePinned() {
	ui.pinned = 0
	if ui.saved.Display != "" {
		enumMonitors.Call(0, 0, findPinned, 0)
	}
}

func monitorDPI(m uintptr) int32 {
	var x, y uint32
	if hr, _, _ := getDPI.Call(m, 0, ptr(&x), ptr(&y)); hr == 0 && x > 0 {
		return int32(x)
	}
	return 96
}

func selectDisplay() bool {
	m := ui.pinned
	if m == 0 {
		m, _, _ = monitorFor.Call(ui.owner, 2)
	} // MONITOR_DEFAULTTONEAREST
	info, ok := readDisplay(m)
	if !ok {
		ui.pinned = 0
		return false
	}
	ui.workArea = info.work
	ui.dpi = monitorDPI(m)
	ui.dx, ui.dy = px(defaultGap), px(defaultGap)
	if ui.pinned != 0 {
		ui.dx = int32(math.Round(ui.saved.Right * float64(ui.dpi) / 96))
		ui.dy = int32(math.Round(ui.saved.Top * float64(ui.dpi) / 96))
	}
	return info.work.R-info.work.L >= px(panelWidth+12) && info.work.B-info.work.T >= px(compactHeight+12)
}

func finishDrag(h uintptr) {
	var frame rect
	if ok, _, _ := getRect.Call(h, ptr(&frame)); ok == 0 || frame == ui.frame {
		return
	}
	// On both 64-bit targets POINT is passed by value. Use the drop point
	// when the meter straddles two monitors, as on macOS.
	mousePos := mouse()
	var m uintptr
	if mousePos.X >= frame.L && mousePos.X < frame.R && mousePos.Y >= frame.T && mousePos.Y < frame.B {
		pointBits := uintptr(uint32(mousePos.X)) | uintptr(uint32(mousePos.Y))<<32
		m, _, _ = monitorAt.Call(pointBits, 2)
	} else {
		m, _, _ = monitorFor.Call(h, 2)
	}
	info, ok := readDisplay(m)
	if !ok {
		return
	}
	meterTop := frame.T
	if ui.expandUp {
		meterTop = frame.B - px(compactHeight)
	}
	ui.dpi = monitorDPI(m)
	r := info.work
	dx := max(px(6), min(r.R-frame.L-px(panelWidth), r.R-r.L-px(panelWidth+6)))
	dy := max(px(6), min(meterTop-r.T, r.B-r.T-px(compactHeight+6)))
	ui.saved = placement{syscall.UTF16ToString(info.device[:]), float64(dx) * 96 / float64(ui.dpi), float64(dy) * 96 / float64(ui.dpi)}
	ui.pinned = m
	ui.frame = frame
	persistPlacement(ui.path, ui.saved)
}

func wndproc(h, kind, w, l uintptr) uintptr {
	switch kind {
	case 0xf:
		paintBar(h)
		return 0
	case 0x14:
		return 1
	case 0x21:
		return 3 // MA_NOACTIVATE
	case 0x84: // WM_NCHITTEST: let Windows move the panel in its native drag loop.
		return 2 // HTCAPTION
	case 0x231: // WM_ENTERSIZEMOVE
		ui.drag = true
		return 0
	case 0x232: // WM_EXITSIZEMOVE
		if ui.drag {
			ui.drag = false
			ui.motion.last = time.Now()
			finishDrag(h)
		}
		return 0
	case 0xa3: // WM_NCLBUTTONDBLCLK
		ui.saved = placement{}
		ui.pinned = 0
		persistPlacement(ui.path, ui.saved)
		return 0
	case 0x7e: // WM_DISPLAYCHANGE
		resolvePinned()
	}
	r, _, _ := defProc.Call(h, kind, w, l)
	return r
}
func place() {
	progress := ui.motion.position
	w := px(panelWidth)
	h := px(compactHeight) + int32(math.Round(float64(px(expandedHeight)-px(compactHeight))*progress))
	r := ui.workArea
	x := max(r.L+px(6), r.R-max(px(6), ui.dx)-w)
	offset, up := panelOrigin(r.B-r.T, ui.dy, px(compactHeight), h, px(6))
	y := r.T + offset
	if ui.expandUp != up {
		ui.expandUp = up
		redraw(ui.hwnd)
	}
	next := rect{x, y, x + w, y + h}
	// A click can put the main window back in front. Never promote this
	// window into the topmost band or re-raise it on animation frames.
	above, _, _ := getWindow.Call(ui.hwnd, 3) // GW_HWNDPREV
	raise := !ui.focused || above == ui.owner
	if next == ui.frame && !raise {
		return
	}
	ui.frame = next
	ui.focused = true
	flags := uintptr(0x50) // SWP_NOACTIVATE | SWP_SHOWWINDOW
	if !raise {
		flags |= 0x04 // SWP_NOZORDER
	}
	move.Call(ui.hwnd, 0, uintptr(x), uintptr(y), uintptr(w), uintptr(h), flags) // HWND_TOP
	region, _, _ := gdi.NewProc("CreateRoundRectRgn").Call(0, 0, uintptr(w+1), uintptr(h+1), uintptr(px(12)*2), uintptr(px(12)*2))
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
	// File dialogs may have the very same process image as the main window.
	if enabled, _, _ := user.NewProc("IsWindowEnabled").Call(h); enabled == 0 {
		return false
	}
	if h != ui.owner {
		if owner, _, _ := getWindow.Call(h, 4); owner != 0 {
			return false
		} // GW_OWNER
		var class [256]uint16
		count, _, _ := getClassName.Call(h, ptr(&class[0]), uintptr(len(class)))
		if count == 0 || syscall.UTF16ToString(class[:count]) == "#32770" {
			return false
		}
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
		if ui.focused {
			user.NewProc("ShowWindow").Call(ui.hwnd, 0)
		}
		ui.owner = h
		ui.focused = false
		ui.motion = disclosure{}
		ui.drag = false
	}
	if minimized, _, _ := user.NewProc("IsIconic").Call(h); minimized != 0 {
		return false
	}
	return selectDisplay()
}
func selfTest() { fmt.Println(version) }
func runOverlay(s *sampler, done <-chan struct{}, direct bool) {
	user.NewProc("SetProcessDpiAwarenessContext").Call(^uintptr(3))
	lang, _, _ := kernel.NewProc("GetUserDefaultUILanguage").Call()
	ui.zh = lang&1023 == 4
	ui.dpi = 96
	ui.path = placementPath()
	ui.saved = loadPlacement(ui.path)
	resolvePinned()
	mod, _, _ := kernel.NewProc("GetModuleHandleW").Call(0)
	cursor, _, _ := user.NewProc("LoadCursorW").Call(0, 32512)
	class := windowClass{style: 8, callback: syscall.NewCallback(wndproc), module: mod, cursor: cursor, name: wide("CodexSpeedbarOverlay")}
	if id, _, _ := user.NewProc("RegisterClassW").Call(ptr(&class)); id == 0 {
		return
	}
	h, _, _ := user.NewProc("CreateWindowExW").Call(0x08000080, ptr(class.name), ptr(wide("Codex Speedbar")), 0x80000000, 0, 0, panelWidth, compactHeight, 0, 0, mod, 0)
	if h == 0 {
		return
	}
	ui.hwnd = h
	defer user.NewProc("DestroyWindow").Call(h)
	var m msg
	var nextTheme time.Time
	var reduceMotion bool
	for {
		started := time.Now()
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
		delay := 50 * time.Millisecond
		if !foreground() {
			s.hidden = true
			if ui.focused {
				user.NewProc("ShowWindow").Call(h, 0)
				ui.hover = false
				ui.focused = false
				ui.drag = false
				ui.motion = disclosure{}
			}
			if direct {
				if alive, _, _ := user.NewProc("IsWindow").Call(ui.owner); alive == 0 {
					return
				}
			}
			delay = 250 * time.Millisecond
		} else {
			now := time.Now()
			if now.After(nextTheme) {
				ui.dark = darkTheme()
				reduceMotion = reducedMotion()
				nextTheme = now.Add(5 * time.Second)
				redraw(h)
			}
			if !ui.drag {
				m := mouse()
				r := ui.frame
				ui.hover = ui.workArea.B-ui.workArea.T >= px(expandedHeight+12) && ui.focused && m.X >= r.L && m.X < r.R && m.Y >= r.T && m.Y < r.B
			}
			ui.motion.update(now, ui.hover, reduceMotion)
			v := s.displayView(now, ui.zh)
			if ui.drag || ui.motion.moving() {
				delay = time.Second / 60
			} else if v.live && !reduceMotion {
				delay = time.Second / 30
			}
			frame := v.icon(now.UnixMilli(), reduceMotion)
			if v != ui.data {
				ui.data = v
				user.NewProc("SetWindowTextW").Call(h, ptr(wide(v.description(ui.zh))))
				redraw(h)
			} else if frame != ui.icon {
				icon := iconRect()
				user.NewProc("InvalidateRect").Call(h, ptr(&icon), 0)
			}
			ui.icon = frame
			place()
			updateWindow.Call(h)
		}
		select {
		case <-done:
			return
		default:
		}
		// Wake for input immediately, including the initial mouse down at idle.
		if left := delay - time.Since(started); left > 0 {
			waitMessages.Call(0, 0, uintptr((left+time.Millisecond-1)/time.Millisecond), 0x04ff, 4) // QS_ALLINPUT, MWMO_INPUTAVAILABLE
		}
	}
}
