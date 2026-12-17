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
	info   os.FileInfo
	offset int64
	stream stream
}

type panel struct {
	Snapshot
	selected digest
	files    map[digest]*cursor
	seen     map[digest]struct{}
	recent   []measurement
	keepFrom int64
}

func (a *panel) reset(id digest) {
	*a = panel{selected: id, files: make(map[digest]*cursor), seen: make(map[digest]struct{})}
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

// The SQLite path is a hint. Confine all log reads to a real sessions root
// and verify the file's own thread ID before accepting any events.
func openLog(home, path string) (*os.File, error) {
	if !filepath.IsAbs(path) || !strings.HasPrefix(filepath.Base(path), "rollout-") || !strings.HasSuffix(path, ".jsonl") {
		return nil, fs.ErrInvalid
	}
	for _, dir := range []string{"sessions", "archived_sessions"} {
		base := filepath.Join(home, dir)
		name, err := filepath.Rel(base, path)
		if err != nil || !filepath.IsLocal(name) {
			continue
		}
		info, err := os.Lstat(base)
		if err != nil || !info.IsDir() || info.Mode()&os.ModeSymlink != 0 {
			return nil, fs.ErrInvalid
		}
		root, err := os.OpenRoot(base)
		if err != nil {
			return nil, err
		}
		defer root.Close()
		stat, err := root.Lstat(name)
		if err != nil {
			return nil, err
		}
		if !stat.Mode().IsRegular() {
			return nil, fs.ErrInvalid
		}
		f, err := root.Open(name)
		if err != nil {
			return nil, err
		}
		if actual, e := f.Stat(); e != nil || !os.SameFile(actual, stat) {
			f.Close()
			return nil, fs.ErrInvalid
		}
		return f, nil
	}
	return nil, fs.ErrInvalid
}

func header(f *os.File, expected digest, root bool) (*cursor, error) {
	b, n, err := line(bufio.NewReaderSize(f, 64<<10))
	if err != nil {
		return nil, err
	}
	var h struct {
		Type    string
		Time    time.Time `json:"timestamp"`
		Payload struct {
			ID           string
			AgentPath    string `json:"agent_path"`
			FirstOrdinal int64  `json:"subagent_history_start_ordinal"`
		}
	}
	if json.Unmarshal(b, &h) != nil || h.Type != "session_meta" || h.Payload.ID == "" || key(strings.ToLower(h.Payload.ID)) != expected {
		return nil, fs.ErrInvalid
	}
	if h.Payload.AgentPath == "" {
		h.Payload.AgentPath = "/root"
	}
	return &cursor{offset: n, stream: stream{thread: expected, root: root, created: h.Time.UnixMilli(), firstOrdinal: h.Payload.FirstOrdinal, agentPath: h.Payload.AgentPath}}, nil
}

var errReplaced = errors.New("rollout replaced")

func (a *panel) consume(home string, log logFile, budget *int64) error {
	f, err := openLog(home, log.path)
	if err != nil {
		return err
	}
	defer f.Close()
	stat, err := f.Stat()
	if err != nil {
		return err
	}
	id := key(log.id)
	c := a.files[id]
	if c != nil && (!os.SameFile(c.info, stat) || stat.Size() < c.offset || (stat.Size() == c.offset && !stat.ModTime().Equal(c.info.ModTime()))) {
		return errReplaced
	}
	if c == nil {
		c, err = header(f, id, id == a.selected)
		if err != nil {
			return err
		}
		a.files[id] = c
	}
	c.info = stat
	if c.offset == stat.Size() {
		return nil
	}
	r := bufio.NewReaderSize(io.NewSectionReader(f, c.offset, stat.Size()-c.offset), 64<<10)
	for c.offset < stat.Size() {
		if *budget <= 0 {
			a.CatchingUp = true
			break
		}
		b, n, err := line(r)
		if err == io.EOF {
			return nil
		} // retry an incomplete tail at the next poll
		if err != nil {
			return err
		}
		c.offset += n
		*budget -= n
		if len(b) == 0 {
			c.stream.gap(a)
			continue
		}
		c.stream.ingest(b, a)
	}
	return nil
}

func (a *panel) poll(home string, now time.Time) Snapshot {
	id, err := selection(home)
	if err != nil {
		return Snapshot{Unavailable: true}
	}
	if id == "" {
		return Snapshot{NoSelection: true}
	}
	logs, err := family(home, id)
	if err != nil {
		return Snapshot{Unavailable: true}
	}
	snapshot := a.read(home, logs, now)
	// A cold replay can span a navigation. Never publish a stale result.
	current, err := selection(home)
	if err != nil {
		return Snapshot{Unavailable: true}
	}
	if current != id {
		return Snapshot{NoSelection: true}
	}
	return snapshot
}

func (a *panel) read(home string, logs []logFile, now time.Time) Snapshot {
	selected := key(logs[0].id)
	if a.selected != selected {
		a.reset(selected)
	}
	// When an edge disappears, rebuild so detached agents stop contributing.
	matches := 0
	for _, log := range logs {
		if a.files[key(log.id)] != nil {
			matches++
		}
	}
	if matches != len(a.files) {
		a.reset(selected)
	}
	budget := int64(scanBudget)
	a.keepFrom = now.UnixMilli() - historyMS
	a.CatchingUp = false
	missingChild := false
	for i, log := range logs {
		if budget <= 0 {
			a.CatchingUp = true
			break
		}
		err := a.consume(home, log, &budget)
		if errors.Is(err, errReplaced) {
			a.reset(selected)
			return Snapshot{CatchingUp: true}
		}
		if err != nil {
			if i == 0 {
				return Snapshot{Unavailable: true}
			}
			missingChild = true
			if c := a.files[key(log.id)]; c != nil {
				c.stream.inFlight = 0
			}
		}
	}
	result := a.live(now.UnixMilli())
	result.Partial = result.Partial || missingChild
	return result
}
