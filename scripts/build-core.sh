#!/usr/bin/env bash
# Builds the Rust engine and generates the Swift bindings.
#
#   scripts/build-core.sh            # release build for this machine
#   scripts/build-core.sh --debug    # debug build (Linux dev only)
#
# On macOS this produces Packages/AuroraKit/Frameworks/AuroraCoreFFI.xcframework containing a
# universal (arm64 + x86_64) static library, which Packages/AuroraKit links.
# On Linux it produces core/target/release/libaurora_ffi.so for Swift tests.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CORE="$ROOT/core"
KIT="$ROOT/Packages/AuroraKit"
PROFILE=release
[[ "${1:-}" == "--debug" ]] && PROFILE=debug
CARGO_FLAGS=()
[[ "$PROFILE" == release ]] && CARGO_FLAGS+=(--release)

cd "$CORE"

if [[ "$(uname)" == "Darwin" ]]; then
  export MACOSX_DEPLOYMENT_TARGET=14.0
  TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)
  for t in "${TARGETS[@]}"; do
    rustup target add "$t" >/dev/null 2>&1 || true
    cargo build -p aurora-ffi --lib "${CARGO_FLAGS[@]}" --target "$t"
  done
  LIB_FOR_BINDGEN="$CORE/target/aarch64-apple-darwin/$PROFILE/libaurora_ffi.dylib"
else
  cargo build -p aurora-ffi --lib "${CARGO_FLAGS[@]}"
  LIB_FOR_BINDGEN="$CORE/target/$PROFILE/libaurora_ffi.so"
fi

GEN="$ROOT/build/generated"
rm -rf "$GEN" && mkdir -p "$GEN"
cargo run -q -p aurora-ffi --bin uniffi-bindgen -- generate \
  --library "$LIB_FOR_BINDGEN" --language swift --out-dir "$GEN" 2>/dev/null \
  || cargo run -q -p aurora-ffi --bin uniffi-bindgen -- generate --library "$LIB_FOR_BINDGEN" --language swift --out-dir "$GEN"

mkdir -p "$KIT/Sources/AuroraFFI" "$KIT/Sources/aurora_ffiFFI"
cp "$GEN/aurora_ffi.swift" "$KIT/Sources/AuroraFFI/aurora_ffi.swift"
cp "$GEN/aurora_ffiFFI.h" "$KIT/Sources/aurora_ffiFFI/aurora_ffiFFI.h"

if [[ "$(uname)" == "Darwin" ]]; then
  UNIVERSAL="$ROOT/build/universal"
  HEADERS="$ROOT/build/headers"
  XCF="$KIT/Frameworks/AuroraCoreFFI.xcframework"
  rm -rf "$UNIVERSAL" "$HEADERS" "$XCF"
  mkdir -p "$KIT/Frameworks"
  mkdir -p "$UNIVERSAL" "$HEADERS"
  lipo -create \
    "$CORE/target/aarch64-apple-darwin/$PROFILE/libaurora_ffi.a" \
    "$CORE/target/x86_64-apple-darwin/$PROFILE/libaurora_ffi.a" \
    -output "$UNIVERSAL/libaurora_ffi.a"
  cp "$GEN/aurora_ffiFFI.h" "$HEADERS/"
  cat > "$HEADERS/module.modulemap" <<'MAP'
module aurora_ffiFFI {
    header "aurora_ffiFFI.h"
    export *
}
MAP
  xcodebuild -create-xcframework \
    -library "$UNIVERSAL/libaurora_ffi.a" -headers "$HEADERS" \
    -output "$XCF"
  echo "Built $XCF"
  echo "Native libraries required by the static library:"
  cargo rustc -q -p aurora-ffi --lib "${CARGO_FLAGS[@]}" --target aarch64-apple-darwin --crate-type staticlib -- --print native-static-libs 2>&1 | grep native-static-libs || true
fi
echo "Swift bindings written to $KIT/Sources/AuroraFFI/aurora_ffi.swift"
