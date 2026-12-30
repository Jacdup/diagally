import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { prepare, verify } from "./release-notices.mjs";

test("the package CLI requires clean tracked, staged and untracked sources", (t) => {
  const cwd = mkdtempSync(join(tmpdir(), "diagally-checkout-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  const env = { ...process.env };
  delete env.GITHUB_ACTIONS;
  const options = { cwd, env, encoding: "utf8" };
  const git = (...args) => execFileSync("git", args, options).trim();
  const script = "tools/release-notices.mjs";
  const cli = (action) => spawnSync(process.execPath, [script, action, "target/package"], options);
  mkdirSync(join(cwd, "tools"));
  for (const file of [script, "LICENSE", "NOTICE.md", ".gitignore"]) {
    copyFileSync(new URL("../" + file, import.meta.url), join(cwd, file));
  }
  git("init", "--quiet");
  git("add", ".");
  git("-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false",
    "commit", "--quiet", "-m", "Test fixture");
  for (const action of ["prepare", "verify"]) {
    const result = cli(action);
    assert.equal(result.status, 0, result.stderr);
  }
  const source = readFileSync(join(cwd, "target/package/SOURCE.txt"), "utf8");
  assert.ok(source.trim().endsWith("/tree/" + git("rev-parse", "HEAD")));
  function rejectChanges() {
    for (const action of ["prepare", "verify"]) {
      const result = cli(action);
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, /clean checkout/);
    }
  }
  writeFileSync(join(cwd, "NOTICE.md"), "changed");
  rejectChanges();
  git("add", "NOTICE.md");
  rejectChanges();
  git("restore", "--source=HEAD", "--staged", "--worktree", "NOTICE.md");
  writeFileSync(join(cwd, "extra.rs"), "fn extra() {}");
  rejectChanges();
});

test("both desktop packages carry the notices and the exact source revision", (t) => {
  const dir = mkdtempSync(join(tmpdir(), "diagally-test-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  const revision = "b".repeat(40);
  prepare(dir, revision);
  verify(dir, revision);
  assert.match(readFileSync(join(dir, "SOURCE.txt"), "utf8"), new RegExp("/tree/" + revision));
  assert.throws(() => verify(dir, "a".repeat(40)), /SOURCE.txt/);
  writeFileSync(join(dir, "NOTICE.md"), "");
  assert.throws(() => verify(dir, revision), /NOTICE.md/);
  const { bundle } = JSON.parse(readFileSync(new URL("../app/deb.conf.json", import.meta.url)));
  for (const file of ["LICENSE", "NOTICE.md", "SOURCE.txt"]) {
    assert.equal(bundle.linux.deb.files["/usr/share/doc/diagally/" + file],
      "../../target/release-notices/" + file);
  }
});

test("release notices preserve the pinned data credits", () => {
  const root = new URL("../", import.meta.url);
  const notice = readFileSync(new URL("NOTICE.md", root), "utf8");
  const codes = JSON.parse(readFileSync(new URL("app/public/obd-codes.source.json", root)));
  assert.ok(notice.includes(codes.revision));
  const pids = readFileSync(new URL("docs/pids.md", root), "utf8");
  const source = pids.match(/https:\/\/github.com\/OBDb\/SAEJ1979\/blob\/\w+\/signalsets\/v3\/default.json/);
  assert.ok(source && notice.includes(source[0]));
  assert.ok(notice.includes("https://github.com/provrb/obdium/tree/7dce1f761c85df3dc983beba56ca2aef060e64ee"));
  assert.ok(notice.includes("https://github.com/OBDb/Suzuki-Baleno/blob/a54edfe02a41e9d61f141270b0fb3ddc901c5377/signalsets/v3/default.json"));
  assert.ok(notice.includes("https://creativecommons.org/licenses/by-sa/4.0/"));
});
