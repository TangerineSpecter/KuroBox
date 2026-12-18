#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "$(uname -m)" != arm64 || "$(rustc -vV | awk '/^host:/{print $2}')" != aarch64-apple-darwin ]]; then
  echo "仅支持 Apple Silicon，请使用原生 ARM64 终端和 Rust 工具链" >&2
  exit 1
fi
: "${TAURI_SIGNING_PRIVATE_KEY:?缺少更新签名私钥}"
: "${TAURI_SIGNING_PUBLIC_KEY:?缺少更新签名公钥}"
export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
config=$(node -e '
  const pubkey = process.env.TAURI_SIGNING_PUBLIC_KEY.trim();
  if (!Buffer.from(pubkey, "base64").toString().startsWith("untrusted comment:")) throw Error("公钥格式错误");
  console.log(JSON.stringify({plugins:{updater:{pubkey}},bundle:{createUpdaterArtifacts:true,macOS:{signingIdentity:"-"}}}));
')
# 单独构建，避免把应用部署版本传给宿主机的 Rust 过程宏。
(
  unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD
  pnpm build
  TAURI_CONFIG="$config" cargo build --manifest-path src-tauri/Cargo.toml --release --locked --features tauri/custom-protocol
)
pnpm tauri bundle --ci --config "$config"
bundle="${CARGO_TARGET_DIR:-src-tauri/target}/release/bundle"
out="$bundle/publish-aarch64"
mkdir -p "$out"
codesign --verify --deep --strict "$bundle/macos/KuroBox.app"
version=$(node -p 'require("./package.json").version')
if [[ "$(lipo -archs "$bundle/macos/KuroBox.app/Contents/MacOS/kurobox")" != arm64 ]]; then
  echo "应用必须只包含 ARM64 架构" >&2
  exit 1
fi
cp "$bundle/dmg/KuroBox_${version}_aarch64.dmg" "$out/KuroBox-aarch64.dmg"
for suffix in app.tar.gz app.tar.gz.sig; do
  cp "$bundle/macos/KuroBox.$suffix" "$out/KuroBox-aarch64.$suffix"
done
