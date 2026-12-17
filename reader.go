package main

import (
	"bufio"
	"encoding/json"
	"errors"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"strings"
	"time"
)

const (
	maxLine    = 8 << 20
	scanBudget = 32 << 20
)

type cursor struct {
	info    os.FileInfo
	offset  int64
	stream  stream
	desktop bool
}

// A bounded record reader. Partial lines are retried at the same offset on the
// next poll. A giant tool result is discarded without buffering the whole line.
func line(r *bufio.Reader) (data []byte, n int64, err error) {
	for {
		chunk, e := r.ReadSlice('\n')
		n += int64(len(chunk))
		if n > maxLine {
			data = nil
		} else if n == int64(len(chunk)) && e == nil {
			return chunk, n, nil
		} else {
			data = append(data, chunk...)
		}
		if e != bufio.ErrBufferFull {
			return data, n, e
		}
	}
}
func header(f *os.File) (*cursor, error) {
	b, n, e := line(bufio.NewReaderSize(f, 64<<10))
	if e != nil {
		return nil, e
	}
	var h struct {
		Type    string
		Payload struct {
			ID           string
			Originator   string
			ThreadSource string `json:"thread_source"`
		}
	}
	if len(b) == 0 || json.Unmarshal(b, &h) != nil || h.Type != "session_meta" || len(h.Payload.ID) == 0 {
		return nil, fs.ErrInvalid
	}
	origin := strings.ToLower(h.Payload.Originator)
	source := h.Payload.ThreadSource
	desktop := (origin == "codex desktop" || origin == "codex_desktop" || origin == "codex-desktop" || origin == "chatgpt desktop") && (source == "" || source == "user" || source == "subagent")
	return &cursor{desktop: desktop, offset: n, stream: stream{thread: key(strings.ToLower(h.Payload.ID))}}, nil
}

// Only a visible panel's request reaches this function. Keep offsets, never
// file handles, absolute paths, partial records, or user content between calls.
func (a *panel) poll(home string, now time.Time) Snapshot {
	a.touched = now
	a.Unavailable = false
	a.CatchingUp = false
	budget := int64(scanBudget)
	if home == "" {
		a.Unavailable = true
		return a.Snapshot
	}
	for _, dir := range []string{"sessions", "archived_sessions"} {
		base := filepath.Join(home, dir)
		info, err := os.Lstat(base)
		if os.IsNotExist(err) && dir == "archived_sessions" {
			continue
		}
		if err != nil || !info.IsDir() || info.Mode()&os.ModeSymlink != 0 {
			a.Unavailable = true
			continue
		}
		root, err := os.OpenRoot(base)
		if err != nil {
			a.Unavailable = true
			continue
		}
		err = fs.WalkDir(root.FS(), ".", func(name string, d fs.DirEntry, err error) error {
			if err != nil {
				a.Unavailable = true
				return nil
			}
			if d.IsDir() || !d.Type().IsRegular() || !strings.HasPrefix(d.Name(), "rollout-") {
				return nil
			}
			stat, e := d.Info()
			if e != nil {
				a.Unavailable = true
				return nil
			}
			if !stat.Mode().IsRegular() || stat.ModTime().UnixMilli() < a.Since {
				return nil
			}
			if !strings.HasSuffix(name, ".jsonl") {
				if strings.Contains(name, ".jsonl.") {
					a.Partial = true
				}
				return nil
			}
			if budget <= 0 {
				a.CatchingUp = true
				return fs.SkipAll
			}
			if err := a.consume(root, filepath.FromSlash(name), stat, &budget); err != nil && !errors.Is(err, io.EOF) {
				a.Unavailable = true
			}
			return nil
		})
		root.Close()
		if err != nil {
			a.Unavailable = true
		}
	}
	result := a.Snapshot
	for _, c := range a.files {
		if c.desktop && !c.stream.modern && c.stream.legacyAt > 0 && now.UnixMilli()-c.stream.legacyAt > 3000 {
			result.Partial = true
		}
	}
	return result
}
func (a *panel) consume(root *os.Root, name string, stat os.FileInfo, budget *int64) error {
	// Keep the same offset across an archive move. Replay replacements safely
	// using response-level deduplication across all files belonging to this panel.
	id := key(filepath.Base(name))
	c := a.files[id]
	if c != nil && (!os.SameFile(c.info, stat) || stat.Size() < c.offset || (stat.Size() == c.offset && !stat.ModTime().Equal(c.info.ModTime()))) {
		c = nil
	}
	if c != nil && (!c.desktop || stat.Size() == c.offset) {
		return nil
	}
	f, e := root.Open(name)
	if e != nil {
		return e
	}
	defer f.Close()
	if actual, e := f.Stat(); e != nil || !actual.Mode().IsRegular() || !os.SameFile(actual, stat) {
		return fs.ErrInvalid
	}
	if c == nil {
		c, e = header(f)
		if e != nil {
			return e
		}
		a.files[id] = c
		c.info = stat
		if !c.desktop {
			return nil
		}
		// Avoid walking through a long pre-existing history. Search backward for
		// a complete record from before the baseline, then scan forward from there.
		if stat.Size()-c.offset > 512<<10 {
			c.offset = tailStart(f, c.offset, stat.Size(), a.Since)
		}
	}
	c.info = stat
	r := bufio.NewReaderSize(io.NewSectionReader(f, c.offset, stat.Size()-c.offset), 64<<10)
	for c.offset < stat.Size() {
		if *budget <= 0 {
			a.CatchingUp = true
			break
		}
		b, n, err := line(r)
		if err != nil {
			return err
		}
		c.offset += n
		*budget -= n
		if len(b) == 0 {
			a.Partial = true
			c.stream.window.invalid = true
			c.stream.round.incomplete = true
			continue
		}
		c.stream.ingest(b, a)
	}
	return nil
}

func tailStart(f *os.File, first, end, since int64) int64 {
	// Only seek past records positively identified as older than panel open.
	// Missing/invalid timestamps fall back to forward replay.
	for width := int64(256 << 10); width < end-first; width *= 2 {
		pos := end - width
		r := bufio.NewReaderSize(io.NewSectionReader(f, pos, width), 64<<10)
		_, skip, err := line(r)
		if err != nil {
			continue
		}
		b, n, err := line(r)
		if err != nil {
			continue
		}
		var stamp struct {
			T time.Time `json:"timestamp"`
		}
		if json.Unmarshal(b, &stamp) == nil && !stamp.T.IsZero() && stamp.T.UnixMilli() < since {
			return pos + skip + n
		}
	}
	return first
}
