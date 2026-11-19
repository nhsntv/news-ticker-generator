#!/usr/bin/env bash
# Builds a small, LGPL-only static ffmpeg with just what News Ticker
# Generator uses: raw RGBA input, ProRes / QuickTime Animation / VP9 / PNG
# encoders, and (on macOS) VideoToolbox H.264 / HEVC.
#
# Usage: scripts/build-ffmpeg.sh <output-dir>
set -euo pipefail

FFMPEG_VERSION="7.1.1"
VPX_VERSION="1.15.0"
OUT="$(mkdir -p "${1:-dist/ffmpeg}" && cd "${1:-dist/ffmpeg}" && pwd)"
WORK="$(pwd)/build/ffmpeg-src"
PREFIX="$WORK/prefix"
JOBS="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
mkdir -p "$WORK" "$PREFIX"
cd "$WORK"

if [ ! -f "$PREFIX/lib/libvpx.a" ]; then
  mkdir -p "libvpx-${VPX_VERSION}"
  curl -fsSL "https://chromium.googlesource.com/webm/libvpx/+archive/refs/tags/v${VPX_VERSION}.tar.gz" | tar xz -C "libvpx-${VPX_VERSION}"
  (cd "libvpx-${VPX_VERSION}" && ./configure --prefix="$PREFIX" --disable-examples --disable-tools --disable-docs \
      --disable-unit-tests --disable-shared --enable-static --enable-pic --enable-vp9 --disable-vp8 \
    && make -j"$JOBS" && make install)
fi

curl -fsSL "https://ffmpeg.org/releases/ffmpeg-${FFMPEG_VERSION}.tar.xz" | tar xJ
cd "ffmpeg-${FFMPEG_VERSION}"

PLATFORM_FLAGS=()
ENCODERS="prores_ks,qtrle,png,libvpx_vp9,rawvideo"
if [ "$(uname -s)" = "Darwin" ]; then
  PLATFORM_FLAGS+=(--enable-videotoolbox)
  ENCODERS="$ENCODERS,h264_videotoolbox,hevc_videotoolbox,prores_videotoolbox"
fi

PKG_CONFIG_PATH="$PREFIX/lib/pkgconfig" ./configure \
  --prefix="$PREFIX" \
  --pkg-config-flags=--static \
  --disable-gpl --disable-nonfree --disable-autodetect \
  --disable-doc --disable-debug --disable-ffplay --disable-ffprobe --disable-network \
  --disable-everything \
  --enable-zlib --enable-libvpx --enable-swscale \
  --enable-protocol=file,pipe,fd \
  --enable-demuxer=rawvideo \
  --enable-decoder=rawvideo \
  --enable-encoder="$ENCODERS" \
  --enable-muxer=mov,mp4,webm,matroska,null,image2 \
  --enable-filter=scale,format,null,copy \
  --enable-bsf=vp9_superframe,h264_metadata,hevc_metadata \
  "${PLATFORM_FLAGS[@]}"
make -j"$JOBS"
cp ffmpeg "$OUT/"
cp COPYING.LGPLv2.1 "$OUT/FFMPEG-LICENSE.txt"
echo "ffmpeg ${FFMPEG_VERSION} (LGPL, libvpx ${VPX_VERSION}) -> $OUT"
"$OUT/ffmpeg" -hide_banner -encoders | grep -E "prores|qtrle|vp9|videotoolbox" || true
