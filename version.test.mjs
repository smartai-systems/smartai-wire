import test from "node:test";
import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { nextVersion, syncVersion } from "./version.mjs";

test("prereleases increment their serial and independent build number", () => {
  assert.equal(nextVersion("0.1.0-alpha.5"), "0.1.0-alpha.6+1");
  assert.equal(nextVersion("1.2.3-beta.9+99"), "1.2.3-beta.10+100");
  assert.equal(nextVersion("2.0.0-rc.1+30"), "2.0.0-rc.2+31");
});
test("stable builds advance the patch", () => {
  assert.equal(nextVersion("1.2.9+50"), "1.2.10+51");
});
test("reject malformed or overflowing Windows versions", () => {
  for (const v of ["0.1", "1.2.3-alpha.01", "1.2.3+65535", "1.2.65535", "65536.0.0", "1.2.3+dev"]) {
    assert.throws(() => nextVersion(v), v);
  }
});
test("sync targets only Wire, keeps retries identical and detects drift before writing", t => {
  const dir = mkdtempSync(join(tmpdir(), "wire-version-"));
  t.after(() => rmSync(dir, {recursive:true, force:true}));
  const names = ["package.json","package-lock.json","src-tauri/Cargo.toml","src-tauri/Cargo.lock","src-tauri/tauri.conf.json"];
  mkdirSync(join(dir,"src-tauri"));
  for (const name of names) cpSync(new URL(name, import.meta.url),join(dir,name));
  const old = syncVersion(dir,false);
  const expected = nextVersion(old);
  const snapshots = names.map(name=>readFileSync(join(dir,name),"utf8"));
  assert.equal(syncVersion(dir,true),expected);
  assert.equal(syncVersion(dir,false),expected);
  names.forEach((name,i)=> assert.equal(readFileSync(join(dir,name),"utf8").replaceAll(expected,old),snapshots[i]));
  const cargo = join(dir,"src-tauri/Cargo.toml");
  writeFileSync(cargo,readFileSync(cargo,"utf8").replace(expected,"9.9.9"));
  assert.throws(()=>syncVersion(dir,true),/expected/);
  assert.equal(JSON.parse(readFileSync(join(dir,"package.json"))).version,expected);
});
