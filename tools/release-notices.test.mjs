import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { prepare, verify } from "./release-notices.mjs";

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
  assert.ok(notice.includes("https://creativecommons.org/licenses/by-sa/4.0/"));
});
