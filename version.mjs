import { readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = fileURLToPath(new URL(".", import.meta.url));
const number = "(0|[1-9][0-9]*)";
const format = new RegExp("^" + number + "\\." + number + "\\." + number +
  "(?:-(alpha|beta|rc)\\." + number + ")?(?:\\+" + number + ")?$");

export function nextVersion(current) {
  const parts = format.exec(current);
  if (!parts) throw new Error("Expected major.minor.patch, optional alpha.N/beta.N/rc.N, and optional +build.");
  const [, major, minor, patch, channel, serial, build] = parts;
  const nextPatch = Number(patch) + (channel ? 0 : 1);
  const nextBuild = Number(build || 0) + 1;
  if ([major, minor, nextPatch, nextBuild].some(n => Number(n) > 65535) ||
      (channel && !Number.isSafeInteger(Number(serial) + 1))) throw new Error("Version component overflow.");
  return [major, minor, nextPatch].join(".") + (channel ? "-" + channel + "." + (Number(serial) + 1) : "") + "+" + nextBuild;
}

export function syncVersion(dir, advance) {
  const read = name => readFileSync(resolve(dir, name), "utf8");
  const current = JSON.parse(read("package.json")).version;
  const next = nextVersion(current);
  const target = advance ? next : current;
  const edits = [];
  function edit(name, pattern, count) {
    const old = read(name);
    let matches = 0;
    const text = old.replace(pattern, (matched, prefix, value) => {
      if (value !== current) throw new Error(name + " has " + value + ", expected " + current);
      matches++;
      return prefix + target + '"';
    });
    if (matches !== count) throw new Error("Could not locate the application version in " + name);
    edits.push({name, old, text});
  }
  const versionField = /(^  "version":\s*")([^"]+)"/m;
  edit("package.json", versionField, 1);
  edit("package-lock.json", /(^  "version":\s*"|^    "":\s*\{\s*"name":\s*"smartai-wire",\s*"version":\s*")([^"]+)"/gm, 2);
  edit("src-tauri/tauri.conf.json", versionField, 1);
  const rustVersion = /(^\[(?:package|\[package\])\]\r?\nname = "smartai-wire"\r?\nversion = ")([^"]+)"/m;
  edit("src-tauri/Cargo.toml", rustVersion, 1);
  edit("src-tauri/Cargo.lock", rustVersion, 1);
  if (advance) {
    const written = [];
    try {
      for (const edit of edits) {
        written.push(edit);
        writeFileSync(resolve(dir, edit.name), edit.text);
      }
    } catch (error) {
      for (const edit of written) writeFileSync(resolve(dir, edit.name), edit.old);
      throw error;
    }
  }
  return target;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const mode = process.argv[2];
  if (!["next", "check"].includes(mode)) throw new Error("Use next or check.");
  console.log(syncVersion(root, mode === "next"));
}
