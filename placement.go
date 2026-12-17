package main

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
)

// Offsets are in logical units from a display's work area. An empty display
// selects the automatic corner on the screen containing most of Codex.
type placement struct {
	Display string  `json:"display"`
	Right   float64 `json:"right"`
	Top     float64 `json:"top"`
}

func placementPath() string {
	dir, err := os.UserConfigDir()
	if err != nil {
		return ""
	}
	return filepath.Join(dir, "Codex Speedbar", "position.json")
}

func loadPlacement(path string) placement {
	var p placement
	data, err := os.ReadFile(path)
	if err != nil || json.Unmarshal(data, &p) != nil || p.Display == "" || p.Right < 0 || p.Top < 0 || p.Right > 1e6 || p.Top > 1e6 {
		return placement{}
	}
	return p
}

// Write only after a completed drag. A missing file is the default setting.
func savePlacement(path string, p placement) error {
	if path == "" {
		return os.ErrInvalid
	}
	if p.Display == "" {
		if err := os.Remove(path); !os.IsNotExist(err) {
			return err
		}
		return nil
	}
	data, err := json.Marshal(p)
	if err != nil {
		return err
	}
	dir := filepath.Dir(path)
	if err := os.MkdirAll(dir, 0700); err != nil {
		return err
	}
	f, err := os.CreateTemp(dir, ".position-*")
	if err != nil {
		return err
	}
	defer os.Remove(f.Name())
	_, err = f.Write(data)
	if closeErr := f.Close(); err == nil {
		err = closeErr
	}
	if err != nil {
		return err
	}
	return os.Rename(f.Name(), path)
}

func persistPlacement(path string, p placement) {
	if err := savePlacement(path, p); err != nil {
		fmt.Fprintln(os.Stderr, "Speedbar could not save window position:", err)
	}
}

// panelOrigin measures from the top of the work area. Pick the larger side
// of the compact row, shifting only when neither side fits the current frame.
func panelOrigin(workHeight, rowTop, compact, height, margin int32) (int32, bool) {
	top := max(margin, min(rowTop, workHeight-compact-margin))
	up := top > workHeight-compact-top
	if up {
		top -= height - compact
	}
	return max(margin, min(top, workHeight-height-margin)), up
}
