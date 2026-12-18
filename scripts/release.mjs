#!/usr/bin/env node
import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL("../", import.meta.url)));
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const args = process.argv.slice(2);
const dry = args.includes("--dry-run");
const [mode = "patch", extra] = args.filter(arg => arg !== "--dry-run");
const semver = /^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;
const fail = msg => { throw new Error(msg); };
const paths = ["package.json", "src-tauri/tauri.conf.json", "src-tauri/Cargo.toml", "src-tauri/Cargo.lock"];
const files = paths.map(path => readFileSync(path, "utf8"));
const current = JSON.parse(files[0]).version;
if (!semver.test(current)) fail("当前版本必须为 x.y.z");
const [a, b, c] = current.split(".").map(Number);
const choices = new Map([["patch", [a,b,c+1]], ["minor", [a,b+1,0]], ["major", [a+1,0,0]], ["current", [a,b,c]]]);
const version = choices.get(mode)?.join(".") ?? mode;
if (extra !== undefined || !semver.test(version)) fail("用法：pnpm release [patch|minor|major|current|x.y.z] [--dry-run]");
const compare = (x,y) => x.localeCompare(y, "en", { numeric: true });
if (compare(version, current) < 0) fail("不能降低版本");
const tag = "v" + version;
const patterns = [/("version": ")([^"]+)"/, /("version": ")([^"]+)"/, /(\[package\]\nname = "kurobox"\nversion = ")([^"]+)"/, /(\[\[package\]\]\nname = "kurobox"\nversion = ")([^"]+)"/];
const updated = files.map((body,i) => {
  if (body.match(patterns[i])?.[2] !== current) fail(paths[i] + " 版本不一致");
  return body.replace(patterns[i], (_, prefix) => prefix + version + '"');
});
const branch = git("branch", "--show-current");
if (!branch) fail("请先切换到发布分支");
const latest = git("tag", "--list", "v*", "--sort=-version:refname").split("\n").find(t => semver.test(t.slice(1)));
if (latest && compare(version, latest.slice(1)) <= 0) fail("版本必须高于 " + latest);
console.log(`${current} → ${tag}，原子推送 origin/${branch} 和标签，触发 macOS Apple Silicon 构建`);
if (dry) {
  console.log("仅预览，未修改文件或访问远端");
  process.exit(0);
}
if (branch !== "master") fail("请在 master 分支发布");
if (git("status", "--porcelain")) fail("请先提交工作区的修改");
if (git("ls-remote", "--tags", "--refs", "origin", "v*").split("\n").some(line => {
  const v = line.split("refs/tags/v")[1];
  return semver.test(v) && compare(version,v) <= 0;
})) fail("远程已有相同或更高版本");
execFileSync("pnpm", ["build"], { stdio: "inherit" });
if (version !== current) {
  paths.forEach((path,i) => writeFileSync(path, updated[i]));
  git("commit", "-m", "release: 发布 KuroBox " + tag, "--", ...paths);
}
git("tag", "-a", tag, "-m", "KuroBox " + tag);
try {
  git("push", "--atomic", "origin", "HEAD:refs/heads/" + branch, "refs/tags/" + tag);
} catch (error) {
  console.error(`已保留本地提交和标签，核对远端后重试 git push --atomic origin HEAD:refs/heads/${branch} refs/tags/${tag}`);
  throw error;
}
console.log("查看构建 https://github.com/TangerineSpecter/KuroBox/actions/workflows/release.yml");
