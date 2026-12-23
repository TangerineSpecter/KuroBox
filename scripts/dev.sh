#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

MODE="${1:-desktop}"

print_help() {
  cat <<'EOF'
黑猫相册 (KuroBox) macOS 桌面端本地启动脚本

用法:
  ./scripts/dev.sh              默认启动 Tauri 2.0 macOS 原生桌面端（热更新开发模式）
  ./scripts/dev.sh --web        仅启动 Vite 前端预览服务（http://127.0.0.1:1420，内置演示数据）
  ./scripts/dev.sh --check      全链路构建校验（Swift Bridge + TypeScript + Vite + Rust Cargo）
  ./scripts/dev.sh --build      打包 macOS 桌面应用（.app 与 .dmg）
  ./scripts/dev.sh --doctor     仅执行本地工具链自检
  ./scripts/dev.sh --help       显示帮助信息
EOF
}

ensure_node_deps() {
  if [[ ! -d "$ROOT_DIR/node_modules" ]]; then
    echo ">>> 首次启动，正在安装前端依赖 (pnpm install)..."
    pnpm install
  fi
}

build_swift_bridge() {
  local config="${1:-debug}"
  echo ">>> 编译 Swift 原生桥接静态库 (MacBridge - ${config})..."
  swift build --disable-sandbox -c "$config" --package-path "$ROOT_DIR/swift-bridge"
}

case "$MODE" in
  -h|--help|help)
    print_help
    exit 0
    ;;
  --doctor|doctor)
    bash "$ROOT_DIR/scripts/doctor.sh"
    exit 0
    ;;
  --web|web)
    ensure_node_deps
    echo ">>> 启动 Vite 桌面端前端预览服务: http://127.0.0.1:1420"
    exec pnpm dev
    ;;
  --check|check)
    bash "$ROOT_DIR/scripts/doctor.sh"
    ensure_node_deps
    build_swift_bridge debug
    echo ">>> 执行 TypeScript 类型检查与前端构建..."
    pnpm build
    echo ">>> 执行 Rust 核心引擎检查 (cargo check)..."
    cargo check --manifest-path "$ROOT_DIR/src-tauri/Cargo.toml"
    echo "✅ 全链路校验通过！"
    ;;
  --build|build)
    bash "$ROOT_DIR/scripts/doctor.sh"
    ensure_node_deps
    build_swift_bridge release
    echo ">>> 打包 macOS 桌面应用 (.app / .dmg)..."
    exec pnpm tauri build --config src-tauri/tauri.macos.conf.json
    ;;
  desktop|--desktop)
    bash "$ROOT_DIR/scripts/doctor.sh"
    ensure_node_deps
    build_swift_bridge debug
    echo ">>> 启动黑猫相册 (KuroBox) macOS 桌面端..."
    exec pnpm tauri dev --config src-tauri/tauri.macos.conf.json
    ;;
  *)
    echo "[错误] 未知参数: $MODE"
    echo ""
    print_help
    exit 1
    ;;
esac
