import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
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

const winBaseConfig = JSON.parse(readFileSync("src-tauri/tauri.windows.conf.json", "utf8"));
const mergedConfig = JSON.stringify({
  ...winBaseConfig,
  plugins: { updater: { pubkey: pubKey } },
  bundle: {
    ...winBaseConfig.bundle,
    createUpdaterArtifacts: true
  }
});

const run = (cmd, args, env = process.env) => {
  execFileSync(cmd, args, { stdio: "inherit", env, shell: process.platform === "win32" });
};

// 构建前端与 Rustrelease 二进制时隔离签名私钥
const buildEnv = { ...process.env, TAURI_CONFIG: mergedConfig };
delete buildEnv.TAURI_SIGNING_PRIVATE_KEY;
delete buildEnv.TAURI_SIGNING_PRIVATE_KEY_PASSWORD;

run("pnpm", ["build"], buildEnv);
run(
  "cargo",
  ["build", "--manifest-path", "src-tauri/Cargo.toml", "--release", "--locked", "--features", "tauri/custom-protocol"],
  buildEnv
);

run(
  "pnpm",
  ["tauri", "bundle", "--ci", "--bundles", "nsis", "--config", mergedConfig],
  {
    ...process.env,
    TAURI_SIGNING_PRIVATE_KEY_PASSWORD: process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD || ""
  }
);

const targetDir = process.env.CARGO_TARGET_DIR || "src-tauri/target";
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
