//go:build darwin && cgo

package main

/*
#cgo LDFLAGS: -framework Cocoa -framework CoreGraphics
#include <stdlib.h>
void setupBar(void);
int tickBar(int direct);
int isChinese(void);
void showValues(const char*,const char*,const char*,const char*,const char*,const char*,const char*);
void drawFixture(void);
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
	for _, s := range []string{v.speed, v.cache, v.when, v.input, v.output, v.total, v.status} {
		c := C.CString(s)
		defer C.free(unsafe.Pointer(c))
		fields = append(fields, c)
	}
	C.showValues(fields[0], fields[1], fields[2], fields[3], fields[4], fields[5], fields[6])
}
func selfTest() {
	C.setupBar()
	display(view{"≈48.6", "94.2%", "10:24:36", "128500", "12300", "140800", "仅完成后更新"})
	C.drawFixture()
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
