import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import path from "node:path";

const rootDir = path.resolve(import.meta.dirname, "..");
process.chdir(rootDir);

if (process.platform !== "win32") {
  throw new Error("请在 Windows x64 构建机运行 scripts/package-windows.mjs");
}

const privKey = process.env.TAURI_SIGNING_PRIVATE_KEY;
const pubKey = (process.env.TAURI_SIGNING_PUBLIC_KEY || "").trim();
if (!privKey) throw new Error("缺少更新签名私钥 TAURI_SIGNING_PRIVATE_KEY");
if (!pubKey) throw new Error("缺少更新签名公钥 TAURI_SIGNING_PUBLIC_KEY");
if (!Buffer.from(pubKey, "base64").toString().startsWith("untrusted comment:")) {
  throw new Error("TAURI_SIGNING_PUBLIC_KEY 公钥格式错误");
}

// Tauri 2 在 Windows 上会自动合并 src-tauri/tauri.windows.conf.json，这里仅注入签名公钥与更新产物开关
const overrideConfig = JSON.stringify({
  plugins: { updater: { pubkey: pubKey } },
  bundle: { createUpdaterArtifacts: true }
});

const targetDir = process.env.CARGO_TARGET_DIR || "src-tauri/target";
const overridePath = path.join(targetDir, "tauri-updater-override.conf.json");

const run = (cmd, args, env = process.env) => {
  execFileSync(cmd, args, { stdio: "inherit", env, shell: process.platform === "win32" });
};

// 构建前端与 Rust release 二进制时隔离签名私钥；cargo build 通过环境变量读取 TAURI_CONFIG，不受 cmd.exe 引号转义影响
const buildEnv = { ...process.env, TAURI_CONFIG: overrideConfig };
delete buildEnv.TAURI_SIGNING_PRIVATE_KEY;
delete buildEnv.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;

run("pnpm", ["build"], buildEnv);
run(
  "cargo",
  ["build", "--manifest-path", "src-tauri/Cargo.toml", "--release", "--locked", "--features", "tauri/custom-protocol"],
  buildEnv
);

mkdirSync(targetDir, { recursive: true });
writeFileSync(overridePath, overrideConfig, "utf8");
try {
  run(
    "pnpm",
    ["tauri", "bundle", "--ci", "--bundles", "nsis", "--config", overridePath],
    {
      ...process.env,
      TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD || ""
    }
  );
} finally {
  rmSync(overridePath, { force: true });
}

const bundleDir = path.join(targetDir, "release", "bundle");
const nsisDir = path.join(bundleDir, "nsis");
const outDir = path.join(bundleDir, "publish-x86_64");
mkdirSync(outDir, { recursive: true });

const { version } = JSON.parse(readFileSync("package.json", "utf8"));
const rawExe = path.join(nsisDir, `KuroBox_${version}_x64-setup.exe`);
const rawSig = `${rawExe}.sig`;
if (!existsSync(rawExe) || !statSync(rawExe).size) {
  throw new Error(`未找到 Windows NSIS 安装包: ${rawExe}`);
}
if (!existsSync(rawSig) || !statSync(rawSig).size) {
  throw new Error(`未找到 Windows 更新签名文件: ${rawSig}`);
}

copyFileSync(rawExe, path.join(outDir, "KuroBox-x86_64-setup.exe"));
copyFileSync(rawSig, path.join(outDir, "KuroBox-x86_64-setup.exe.sig"));
console.log(`已输出 Windows 签名发布包至 ${outDir}`);
