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
const compare = (x, y) => {
  const px = x.split(".").map(Number);
  const py = y.split(".").map(Number);
  for (let i = 0; i < 3; i++) {
    if (px[i] !== py[i]) return px[i] - py[i];
  }
  return 0;
};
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
console.log(`${current} → ${tag}，先推送 origin/${branch}，再推送标签，触发 macOS + Windows 联合构建`);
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
git("push", "origin", "HEAD:refs/heads/" + branch);
git("tag", "-a", tag, "-m", "KuroBox " + tag);
try {
  git("push", "origin", "refs/tags/" + tag);
} catch (error) {
  console.error(`分支已推送，核对远端标签后可重试 git push origin refs/tags/${tag}`);
  throw error;
}

const sha = git("rev-parse", "HEAD");
const workflow = "https://github.com/TangerineSpecter/KuroBox/actions/workflows/release.yml";
const url = `https://api.github.com/repos/TangerineSpecter/KuroBox/actions/workflows/release.yml/runs?event=push&head_sha=${sha}`;
console.log(`${tag} 已推送，正在确认 GitHub Actions 是否创建任务…`);
for (let i = 0; i < 8; i++) {
  await new Promise(resolve => setTimeout(resolve, 4000));
  try {
    const res = await fetch(url, { signal: AbortSignal.timeout(5000) });
    if (!res.ok) throw Error("GitHub HTTP " + res.status);
    const { workflow_runs: runs } = await res.json();
    const run = runs.find(r => r.head_branch === tag && r.head_sha === sha);
    if (run) {
      console.log(`构建任务已创建（${run.conclusion || run.status}） ${run.html_url}`);
      process.exitCode = run.conclusion && run.conclusion !== "success" ? 1 : 0;
      break;
    }
  } catch (err) {
    console.warn("查询任务失败", err.message);
  }
  if (i === 7) {
    console.error(`已推送 ${tag}，尚未确认任务。请查看 ${workflow}，若无记录，用 Run workflow 在 master 补跑 ${tag}。不要重复发版。`);
    process.exitCode = 1;
  }
}
