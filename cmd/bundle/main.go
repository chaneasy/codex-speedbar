// Build self-contained, deterministic local marketplaces for the four targets.
package main

import (
	"archive/zip"
	"bytes"
	"crypto/sha256"
	"encoding/json"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"time"
)

func check(err error) {
	if err != nil {
		panic(err)
	}
}
func read(name string) []byte { b, e := os.ReadFile(name); check(e); return b }
func main() {
	var meta struct{ Version string }
	plugin := read("packaging/plugin.json")
	check(json.Unmarshal(plugin, &meta))
	check(os.MkdirAll("dist", 0755))
	tmp, e := os.MkdirTemp("dist", "build-")
	check(e)
	defer os.RemoveAll(tmp)
	var sums strings.Builder
	for _, target := range []string{"darwin-arm64", "darwin-amd64", "windows-amd64", "windows-arm64"} {
		osname, arch, _ := strings.Cut(target, "-")
		exe := "speedbar"
		cfg := read("packaging/mcp.json")
		if osname == "windows" {
			exe += ".exe"
			cfg = bytes.ReplaceAll(cfg, []byte("./bin/speedbar"), []byte("./bin/speedbar.exe"))
		}
		dst := filepath.Join(tmp, exe)
		cmd := exec.Command("go", "build", "-buildvcs=false", "-trimpath", "-ldflags=-s -w -buildid=", "-o", dst, ".")
		cmd.Env = append(os.Environ(), "GOOS="+osname, "GOARCH="+arch, "CGO_ENABLED=0", "GOFLAGS=")
		cmd.Stderr = os.Stderr
		check(cmd.Run())
		var data bytes.Buffer
		z := zip.NewWriter(&data)
		add := func(name string, b []byte, mode os.FileMode) {
			hdr := &zip.FileHeader{Name: "codex-speedbar/" + name, Method: zip.Deflate, Modified: time.Date(2026, 1, 1, 0, 0, 0, 0, time.UTC)}
			hdr.SetMode(mode)
			w, err := z.CreateHeader(hdr)
			check(err)
			_, err = w.Write(b)
			check(err)
		}
		root := "plugins/codex-speedbar/"
		binary := read(dst)
		add(".agents/plugins/marketplace.json", read("packaging/marketplace.json"), 0644)
		add(root+".codex-plugin/plugin.json", plugin, 0644)
		add(root+".mcp.json", cfg, 0644)
		add(root+"bin/"+exe, binary, 0755)
		add("README.md", read("README.md"), 0644)
		add("BINARY-SHA256.txt", fmt.Appendf(nil, "%x  %sbin/%s\n", sha256.Sum256(binary), root, exe), 0644)
		check(z.Close())
		name := "codex-speedbar-" + meta.Version + "-" + strings.Replace(target, "darwin", "macos", 1) + ".zip"
		check(os.WriteFile(filepath.Join("dist", name), data.Bytes(), 0644))
		fmt.Fprintf(&sums, "%x  %s\n", sha256.Sum256(data.Bytes()), name)
		fmt.Println(name)
	}
	check(os.WriteFile("dist/SHA256SUMS.txt", []byte(sums.String()), 0644))
}
