"""Report medians from the two benchmark runners. No third-party dependencies."""
from collections import defaultdict
from pathlib import Path
import re
from statistics import median
import sys


def samples(directory, implementation):
    rows = defaultdict(list)
    for line in (directory / f"{implementation}.txt").read_text().splitlines():
        if line.startswith("Benchmark"):
            name, _, value, unit, *_ = line.split()
            if unit != "ns/op":
                raise ValueError(line)
            rows[re.sub(r"-\d+$", "", name[9:])].append(float(value))
    if len(rows) != 11 or any(len(values) != 5 for values in rows.values()):
        raise ValueError(f"Incomplete {implementation} benchmark")
    for line in (directory / f"{implementation}-macos.txt").read_text().splitlines():
        fields = line.split()
        if fields[0] in ("hidden", "standby"):
            for index, metric in [(3, "CPU (%)"), (5, "RSS (MiB)"), (8, "footprint (MiB)")]:
                rows[f"{fields[0]} {metric}"].append(float(fields[index].rstrip("%")))
        elif fields[0] == "icon":
            rows["native icon (us)"].append(float(fields[1]))
            rows["window list (us)"].append(float(fields[5]))
    if len(rows) != 19 or any(len(samples) != (3 if key.startswith(("hidden", "standby")) else 5)
                              for key, samples in rows.items()):
        raise ValueError(f"Incomplete {implementation} native samples")
    return {name: median(values) for name, values in rows.items()}


def chart(go, rust):
    # Each metric has its own unit. Normalize within rows only.
    rows = [
        ("hidden CPU (%)", "后台 CPU · 单核", 1, "%", 4),
        ("hidden footprint (MiB)", "后台内存", 1, " MiB", 2),
        ("standby footprint (MiB)", "待命进程内存", 1, " MiB", 2),
        ("Poll/Unchanged", "无变化轮询", 1e3, " µs", 2),
        ("Poll/Append", "增量轮询", 1e3, " µs", 2),
        ("Replay/ToolBytes=8192/File", "8.84 MiB 日志回放", 1e6, " ms", 2),
        ("native icon (us)", "图标离屏重绘", 1, " µs", 2),
        ("window list (us)", "窗口列表查询", 1, " µs", 2),
    ]
    svg = ['''<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 940 530" role="img" aria-labelledby="title desc">
<title id="title">Speedbar 在 Apple M1 Pro 上的同机复测</title>
<desc id="desc">每行以 Go 版为 100%，彩色条为 Rust 版相对用量或耗时。越短越好。</desc>
<style>
svg {color-scheme:light dark; --ink:#152e33;--muted:#51696b;--bg:#f8faf9;--track:#d9e3e2;--good:#00765b;--bad:#ac4524}
@media(prefers-color-scheme:dark){svg{--ink:#f0f6f5;--muted:#b9cfcc;--bg:#172326;--track:#415558;--good:#68dfb6;--bad:#ffad8e}}
text{font:17px -apple-system,"PingFang SC","Microsoft YaHei",sans-serif;fill:var(--ink);font-variant-numeric:tabular-nums}
.muted{fill:var(--muted);font-size:15px}.good{fill:var(--good)}.bad{fill:var(--bad)}.num{text-anchor:end}
</style>
<rect width="940" height="530" rx="14" fill="var(--bg)"/>
<text x="28" y="42" style="font-size:24px;font-weight:600">Speedbar 同机复测</text>
<text x="911" y="41" class="muted num">Apple M1 Pro  /  macOS 27.0.1</text>
<text x="28" y="83" class="muted">指标中位数</text>
<text x="321" y="83" class="muted num">Go 0.2.1</text>
<text x="466" y="83" class="muted num">Rust 0.3.0</text>
<text x="501" y="83" class="muted">每项以 Go 为 100%，越短越好</text>
<text x="911" y="83" class="muted num">变化</text>''']
    for i, (key, label, scale, unit, digits) in enumerate(rows):
        a, b = go[key] / scale, rust[key] / scale
        ratio = b / a
        color = "good" if ratio <= 1 else "bad"
        svg.append(f'''<g transform="translate(0 {128+i*51})">
<text x="28">{label}</text><text x="321" class="num">{a:.{digits}f}{unit}</text>
<text x="466" class="num">{b:.{digits}f}{unit}</text>
<rect x="501" y="-12" width="280" height="12" rx="3" fill="var(--track)"/>
<rect x="501" y="-12" width="{280*ratio:.2f}" height="12" rx="3" class="{color}"/>
<text x="911" class="num {color}">{100*(ratio-1):+.2f}%</text></g>''')
    return "\n".join(svg + ["</svg>", ""])


if __name__ == "__main__":
    root = Path(sys.argv[1])
    go, rust = samples(root, "go"), samples(root, "rust")
    if sys.argv[2:] == ["--svg"]:
        (root / "comparison.svg").write_text(chart(go, rust))
    print("metric (ns/op unless specified)\tGo\tRust\treduction")
    for key, old in go.items():
        new = rust[key]
        delta = f"{100*(1-new/old):.2f}%" if old else "n/a"
        print(f"{key}\t{old:g}\t{new:g}\t{delta}")
