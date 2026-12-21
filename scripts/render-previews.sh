#!/bin/bash
# Render only synthetic data, using the same AppKit code as the plugin.
set -eo pipefail
cd "$(dirname "$0")/.."
# Build the current fixtures even when the packaged plugin predates them.
if [[ -z ${RUST_BIN:-} ]]; then
    cargo build --release --locked --bin speedbar
    RUST_BIN=${CARGO_TARGET_DIR:-target}/release/speedbar
fi
work=$(mktemp -d)
trap 'rm -r "$work"' EXIT
export TZ=Asia/Shanghai
render() {
    "$RUST_BIN" --self-test "${locale[@]}" "$@"
}
encode() {
    # One palette across frames prevents the quiet text and backgrounds from flickering.
    ffmpeg -v error -y -framerate "$2" -i "$work/$1-%03d.png" \
        -filter_complex 'split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle' \
        -loop 0 "$work/$3.gif"
}
demo() {
    render live "$@" > "$(printf '%s/demo-%03d.png' "$work" "$frame")"
    frame=$((frame+1))
}
for lang in zh-CN en; do
    locale=()
    suffix=''
    if [[ $lang == en ]]; then locale=(en dark); suffix=-en; fi
    for name in compact speedbar overview overview-help history history-ranges requests request-detail tasks; do
        case "$name" in
            compact) args=(live compact) ;;
            speedbar) args=(live) ;;
            overview) args=(overview) ;;
            overview-help) args=(live help=3) ;;
            history-ranges) args=(live ranges) ;;
            request-detail) args=(live request) ;;
            *) args=(live "$name") ;;
        esac
        render "${args[@]}" > "$work/$name-$lang.png"
    done
    for ((i=0;i<120;i++)); do
        file=$(printf '%03d' "$i")
        render live compact trend-ms=$((250*i)) icon-ms=$((50*i)) > "$work/trend-$file.png"
        if (( i<24 )); then render live compact icon-ms=$((40*i)) > "$work/live-$file.png"; fi
    done
    encode trend 20 "speedbar-trend$suffix"
    encode live 25 "speedbar-live$suffix"
    frame=0
    demo overview
    demo help=3
    demo history
    demo ranges
    demo history range=1
    demo requests hover=42
    demo request
    demo tasks
    encode demo 1 "speedbar-demo-$lang"
    rm "$work"/{demo,trend,live}-*.png
done
cp "$work"/*.png "$work"/*.gif docs/images/
