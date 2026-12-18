#!/usr/bin/env bash
set -euo pipefail

echo "=== KuroBox (黑猫相册) macOS 开发环境自检 ==="
echo ""

OS_NAME="$(uname -s)"
ARCH_NAME="$(uname -m)"
if [[ "$OS_NAME" != "Darwin" ]]; then
  echo "[错误] 当前系统为 ${OS_NAME}，本项目仅面向 macOS 桌面端。"
  exit 1
fi

if [[ "$ARCH_NAME" != arm64 ]]; then
  echo "[错误] KuroBox 仅支持 Apple Silicon，请使用原生 ARM64 终端。"
  exit 1
fi

MACOS_VER="$(sw_vers -productVersion)"
echo "[OK] 系统: macOS ${MACOS_VER} (${ARCH_NAME})"

MISSING=0

check_cmd() {
  local cmd="$1"
  local label="$2"
  local hint="$3"
  if command -v "$cmd" >/dev/null 2>&1; then
    local ver
    case "$cmd" in
      node) ver="$(node -v)" ;;
      pnpm) ver="v$(pnpm -v)" ;;
      rustc) ver="$(rustc -V)" ;;
      cargo) ver="$(cargo -V)" ;;
      swift) ver="$(swift --version 2>&1 | head -n 1)" ;;
      *) ver="$(command -v "$cmd")" ;;
    esac
    echo "[OK] ${label}: ${ver}"
  else
    echo "[缺失] ${label} 未安装 -> ${hint}"
    MISSING=1
  fi
}

check_cmd node  "Node.js" "推荐使用 nvm 安装 Node 20+ (https://nodejs.org)"
check_cmd pnpm  "pnpm"    "运行: npm install -g pnpm"
check_cmd rustc "Rust"    "运行: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
check_cmd cargo "Cargo"   "随 Rust 工具链一起安装"
check_cmd swift "Swift / Xcode CLT" "运行: xcode-select --install"

if xcode-select -p >/dev/null 2>&1; then
  echo "[OK] Xcode Command Line Tools: $(xcode-select -p)"
else
  echo "[缺失] Xcode Command Line Tools -> 运行: xcode-select --install"
  MISSING=1
fi

echo ""
if [[ "$MISSING" -eq 0 ]]; then
  echo "✅ 所有依赖工具链已就绪，可运行 ./scripts/dev.sh 启动 macOS 桌面端。"
else
  echo "⚠️  请先补齐上方缺失项后重新运行 ./scripts/doctor.sh"
  exit 1
fi
