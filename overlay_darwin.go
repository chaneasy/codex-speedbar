//go:build darwin && cgo

package main

/*
#cgo LDFLAGS: -framework Cocoa -framework CoreGraphics -framework QuartzCore -framework ColorSync
#include <stdlib.h>
void setupBar(void);
int tickBar(int direct, int moving, int pulse);
void presentBar(double fraction);
int isChinese(void);
int reduceMotion(void);
#include "bar_darwin.h"
*/
import "C"
import (
	"os"
	"strconv"
	"strings"
	"syscall"
	"time"
	"unsafe"
)

var owner *os.File

func claim() bool {
	exe, err := os.Executable()
	if err != nil {
		return false
	}
	f, err := os.Open(exe)
	if err != nil {
		return false
	}
	if syscall.Flock(int(f.Fd()), syscall.LOCK_EX|syscall.LOCK_NB) != nil {
		f.Close()
		return false
	}
	owner = f
	return true
}
func display(v view, zh bool) {
	var fields []*C.char
	rows := append(v.previous.fields(), v.session.fields()...)
	for _, s := range append([]string{v.mode, v.speed, v.cache, v.status, v.when}, rows[:]...) {
		c := C.CString(s)
		defer C.free(unsafe.Pointer(c))
		fields = append(fields, c)
	}
	var warn C.int
	if v.warning {
		warn = 1
	}
	description := C.CString(v.description(zh))
	defer C.free(unsafe.Pointer(description))
	C.showValues(&fields[0], C.int(len(fields)), warn, description)
}
func showIcon(frame iconFrame) {
	var strokes [3]C.IconStroke
	for i, s := range frame {
		strokes[i] = C.IconStroke{x: C.double(s.x), dx: C.double(s.dx), dy: C.double(s.dy), alpha: C.double(s.alpha)}
	}
	C.setIconBars(&strokes[0])
}

func selfTest() {
	C.setupBar()
	var elapsedMS uint64
	var dark, up C.int
	var reduced bool
	zh, expanded := C.int(1), C.double(1)
	requestRate, turn, decode := 48.6, 10.5, 62.4
	first, duration := int64(2150), int64(20000)
	input, output, cached := int64(10000), int64(210), int64(9080)
	sample := Snapshot{LastAt: 1, Input: 1250000, Cached: 1177500, Output: 24150, Samples: 42,
		Previous: completedTurn{At: 1, TPS: &turn, RequestTPS: &requestRate, DecodeTPS: &decode, Requests: throughput{210, 6034, 3}, CacheInput: &input, DurationMS: &duration, FirstTokenMS: &first, Input: &input, Output: &output, Cached: &cached},
		History:  turnHistory{Completed: 12, Latencies: 12, FirstTokenMS: 18120, TimedOutput: 24150, TimedMS: 835600, Requests: throughput{24150, 610000, 42}, Decodes: throughput{12120, 200000, 12}}}
	for _, arg := range os.Args[2:] {
		switch arg {
		case "up":
			up = 1
		case "dark":
			dark = 1
		case "reduced":
			reduced = true
		case "partial":
			sample.CacheUnknown, sample.CacheInput = true, 1200000
		case "error":
			sample = Snapshot{Unavailable: true}
		case "wide":
			sample.LiveTPS, sample.Estimated, sample.Cached = 999.9, true, sample.Input
		case "en":
			zh = 0
		case "compact":
			expanded = 0
		case "generation":
			sample.LastTPS = &requestRate
			first = 1200
		case "live":
			sample.LastTPS, sample.LiveTPS, sample.Estimated = &requestRate, 52.3, true
		case "measured":
			sample.LiveTPS, sample.Estimated = 52.3, false
		case "waiting":
			sample = Snapshot{}
		default:
			if action, n, ok := strings.Cut(arg, "="); ok && (action == "open-ms" || action == "close-ms") {
				elapsed, _ := strconv.ParseUint(n, 10, 32)
				open := action == "open-ms"
				var d disclosure
				start := time.Unix(0, 0)
				d.update(start, !open, true)
				d.update(start, open, false)
				expanded = C.double(d.update(start.Add(time.Duration(elapsed)*time.Millisecond), open, false))
			}
			if n, ok := strings.CutPrefix(arg, "frame="); ok {
				frame, _ := strconv.ParseUint(n, 10, 32)
				elapsedMS = frame * 80
			}
			if n, ok := strings.CutPrefix(arg, "icon-ms="); ok {
				elapsedMS, _ = strconv.ParseUint(n, 10, 32)
			}
		}
	}
	v := format(sample, zh == 1)
	if sample.LastAt > 0 {
		v.when = "10:24:36"
		if v.live {
			v.when = "10:24:39"
		}
		if zh == 1 {
			v.previous.note = "10:24:36 完成"
		} else {
			v.previous.note = "10:24:36"
		}
	}
	display(v, zh == 1)
	showIcon(v.icon(int64(elapsedMS), reduced))
	C.drawFixture(zh, expanded, dark, up)
}
func runOverlay(s *sampler, done <-chan struct{}, direct bool) {
	C.setupBar()
	path := placementPath()
	saved := loadPlacement(path)
	key := C.CString(saved.Display)
	C.restorePosition(key, C.double(saved.Right), C.double(saved.Top))
	C.free(unsafe.Pointer(key))
	zh := C.isChinese() != 0
	showIcon(view{}.icon(0, true))
	var prev view
	var motion disclosure
	var follow C.int
	var nextCheck time.Time
	var reducedMotion bool
	if direct {
		follow = 1
	}
	for {
		select {
		case <-done:
			return
		default:
		}
		if time.Now().After(nextCheck) {
			reducedMotion = C.reduceMotion() != 0
			nextCheck = time.Now().Add(3 * time.Second)
			active, err := os.Stat(owner.Name())
			if err != nil {
				return
			}
			held, err := owner.Stat()
			if err != nil || !os.SameFile(active, held) {
				return
			}
		}
		var moving, pulse C.int
		if motion.moving() {
			moving = 1
		}
		if prev.live && !reducedMotion {
			pulse = 1
		}
		state := C.tickBar(follow, moving, pulse)
		var pos C.BarPosition
		if C.takePosition(&pos) != 0 {
			persistPlacement(path, placement{C.GoString(&pos.display[0]), float64(pos.right), float64(pos.top)})
		}
		switch state {
		case 3: // WindowServer owns placement until the mouse is released.
			motion.last = time.Now()
		case 0:
			s.hidden = true
			motion = disclosure{}
		case -1:
			return
		case 1, 2:
			now := time.Now()
			v := s.displayView(now, zh)
			if v.live || prev.live {
				showIcon(v.icon(now.UnixMilli(), reducedMotion))
			}
			if v != prev {
				display(v, zh)
				prev = v
			}
			C.presentBar(C.double(motion.update(now, state == 2, reducedMotion)))
		}
	}
}
