import { existsSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { createHash, verify } from "node:crypto";

const read = path => readFileSync(path, "utf8").trim();
const git = (...args) => execFileSync("git", args, { encoding: "utf8" }).trim();
const { version } = JSON.parse(read("package.json"));
const tag = "v" + version;
if (
  process.env.GITHUB_REF_NAME !== tag ||
  !/^v\d+\.\d+\.\d+$/.test(tag) ||
  JSON.parse(read("src-tauri/tauri.conf.json")).version !== version ||
  !read("src-tauri/Cargo.toml").includes('name = "kurobox"\nversion = "' + version + '"')
) {
  throw Error("标签与项目版本不匹配");
}

const previous = git("tag", "--merged", "HEAD", "--sort=-version:refname")
  .split("\n")
  .find(t => /^v\d+\.\d+\.\d+$/.test(t) && t !== tag);
const entries = git("log", "--no-merges", "--format=%s", previous ? previous + "..HEAD" : "HEAD")
  .split("\n")
  .filter(s => s && !s.startsWith("release:"))
  .slice(0, 20);
const notes = entries.map(s => "- " + s).join("\n") || "黑猫相册 " + tag;

const decode = text => Buffer.from(text, "base64").toString().split(/\r?\n/);
const pubKeyRaw = process.env.TAURI_SIGNING_PUBLIC_KEY;
if (!pubKeyRaw) throw Error("缺少 TAURI_SIGNING_PUBLIC_KEY");
const key = Buffer.from(decode(pubKeyRaw)[1], "base64");
const publicKey = {
  key: Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key.subarray(10)]),
  type: "spki",
  format: "der"
};

function verifySignedAsset(archiveName, extraFile) {
  const archivePath = "publish/" + archiveName;
  const sigPath = archivePath + ".sig";
  if (!existsSync(archivePath) || !existsSync(sigPath)) {
    throw Error("缺少签名更新产物: " + archiveName);
  }
  if (extraFile && !statSync("publish/" + extraFile).size) {
    throw Error("缺少安装包文件: " + extraFile);
  }
  const signature = read(sigPath);
  const [, raw, comment, global] = decode(signature);
  const sig = Buffer.from(raw, "base64");
  const bytes = readFileSync(archivePath);
  const payload =
    sig.toString("ascii", 0, 2) === "ED"
      ? createHash("blake2b512").update(bytes).digest()
      : bytes;
  if (
    !comment.split("\t").includes("version:" + version) ||
    !bytes.length ||
    !key.subarray(2, 10).equals(sig.subarray(2, 10)) ||
    !verify(null, payload, publicKey, sig.subarray(10)) ||
    !verify(
      null,
      Buffer.concat([sig.subarray(10), Buffer.from(comment.replace(/^trusted comment: /, ""))]),
      publicKey,
      Buffer.from(global, "base64")
    )
  ) {
    throw Error(archiveName + " 安装包为空或签名无效");
  }
  return {
    signature,
    url: "https://github.com/TangerineSpecter/KuroBox/releases/download/" + tag + "/" + archiveName
  };
}

const platforms = {
  "darwin-aarch64": verifySignedAsset("KuroBox-aarch64.app.tar.gz", "KuroBox-aarch64.dmg"),
  "windows-x86_64": verifySignedAsset("KuroBox-x86_64-setup.exe", null)
};

writeFileSync("notes.md", notes + "\n");
writeFileSync(
  "publish/latest.json",
  JSON.stringify({ version, notes, pub_date: new Date().toISOString(), platforms }, null, 2)
);
