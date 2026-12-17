package main

import (
	"os"
	"path/filepath"
	"testing"
)

func TestPositionAcrossRestartsAndReset(t *testing.T) {
	path := filepath.Join(t.TempDir(), "Codex Speedbar", "position.json")
	if got := loadPlacement(path); got != (placement{}) {
		t.Fatal(got)
	}
	for _, p := range []placement{{"screen-A", 64, 28}, {"screen-B", 123.75, 246.5}, {}, {}} {
		if err := savePlacement(path, p); err != nil {
			t.Fatal(err)
		}
		if got := loadPlacement(path); got != p {
			t.Fatalf("got %+v, want %+v", got, p)
		}
	}
	if _, err := os.Stat(path); !os.IsNotExist(err) {
		t.Fatalf("reset should remove the preference: %v", err)
	}
}

func TestDamagedPositionUsesAutomaticCorner(t *testing.T) {
	path := filepath.Join(t.TempDir(), "position.json")
	for _, data := range []string{"{", "null", "{\"display\":\"screen-A\",\"top\":-50}", "{\"display\":\"screen-A\",\"right\":1e30}"} {
		if err := os.WriteFile(path, []byte(data), 0600); err != nil {
			t.Fatal(err)
		}
		if got := loadPlacement(path); got != (placement{}) {
			t.Fatal(got)
		}
	}
}

func TestPanelDirectionAndBounds(t *testing.T) {
	const compact, full, margin = 36, 414, 8
	for _, tc := range []struct {
		work, row, open int32
		up              bool
	}{
		{900, 848, 470, true},
		{900, 16, 16, false},   // Default top gap of 16.
		{900, 432, 432, false}, // Equal space: open downward.
		{900, 433, 55, true},
		{600, 275, 178, false}, // Shift only enough to fit on a short display.
		{600, 290, 8, true},
		{430, 386, 8, true},
	} {
		for h := int32(compact); h <= full; h++ {
			y, up := panelOrigin(tc.work, tc.row, compact, h, margin)
			if up != tc.up || y < margin || y+h > tc.work-margin || (h == full && y != tc.open) {
				t.Fatalf("%+v at height %d: top=%d up=%t", tc, h, y, up)
			}
			if tc.work == 900 && (up && y+h != tc.row+compact || !up && y != tc.row) {
				t.Fatalf("meter moved at height %d: %+v", h, tc)
			}
		}
	}
}
