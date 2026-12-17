//go:build darwin && cgo

package main

/*
#cgo LDFLAGS: -framework Cocoa -framework CoreGraphics
#include <stdlib.h>
void setupBar(void);
int tickBar(int direct);
int isChinese(void);
void showValues(char **fields, int count);
void drawFixture(int chinese, int expanded);
*/
import "C"
import (
	"os"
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
func display(v view) {
	var fields []*C.char
	rows := v.details()
	for _, s := range append([]string{v.mode, v.speed, v.cache, v.status, v.when}, rows[:]...) {
		c := C.CString(s)
		defer C.free(unsafe.Pointer(c))
		fields = append(fields, c)
	}
	C.showValues(&fields[0], C.int(len(fields)))
}
func selfTest() {
	C.setupBar()
	zh, expanded := C.int(1), C.int(1)
	generation, turn := 48.6, 10.5
	first, duration := int64(2150), int64(20000)
	sample := Snapshot{LastAt: 1, TurnTPS: &turn, DurationMS: &duration, FirstTokenMS: &first, Input: 10000, Cached: 9420, Output: 210, Samples: 1}
	for _, arg := range os.Args[2:] {
		switch arg {
		case "en":
			zh = 0
		case "compact":
			expanded = 0
		case "generation":
			sample.LastTPS = &generation
			first = 1200
		case "waiting":
			sample = Snapshot{}
		}
	}
	v := format(sample, zh == 1)
	if sample.LastAt > 0 {
		v.when = "10:24:36"
	}
	display(v)
	C.drawFixture(zh, expanded)
}
func runOverlay(s *sampler, done <-chan struct{}, direct bool) {
	C.setupBar()
	zh := C.isChinese() != 0
	var prev view
	var follow C.int
	var nextCheck time.Time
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
		switch C.tickBar(follow) {
		case -1:
			return
		case 1:
			v := format(s.update(time.Now()), zh)
			if v != prev {
				display(v)
				prev = v
			}
		}
	}
}
