import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { redact, secretValues, parseEnvFile, redactFileInPlace, redactFolder, MASK } from "../lib/redact.mts";

// Fake values only. They look like real tokens but open nothing.
const FAKE_PAT = "github_pat_11FAKEFAKE0abcdefghijklmnopqrstuvwxyz0123456789";
const FAKE_PLAIN = "plain-secret-value-123456";

test("redact removes a token-shaped fake PAT from a sample log", () => {
  const log = `git push https://x-access-token:${FAKE_PAT}@github.com/tomiwu/x.git failed`;
  const out = redact(log, []);
  assert.ok(!out.includes(FAKE_PAT));
  assert.ok(out.includes(MASK));
});

test("redact removes known values that have no token shape", () => {
  const out = redact(`token=${FAKE_PLAIN} again ${FAKE_PLAIN}`, [FAKE_PLAIN]);
  assert.ok(!out.includes(FAKE_PLAIN));
});

test("redact removes other token shapes and Bearer headers", () => {
  const text = "ghp_abcdefghijklmnopqrstuvwxyz0123 sk-ant-api03-abcdefghijklmnop Authorization: Bearer abcdefghijklmnopqrstuvwx";
  const out = redact(text, []);
  assert.equal(out, `${MASK} ${MASK} Authorization: ${MASK}`);
});

test("redact keeps normal text", () => {
  assert.equal(redact("Issue #81: merged.", ["unused-secret-value"]), "Issue #81: merged.");
});

test("secretValues picks secret names and ignores short or other values", () => {
  const values = secretValues({ GH_TOKEN: FAKE_PAT, CURSOR_API_KEY: FAKE_PLAIN, PROJECT: "xmas-tree-leds", SHORT_KEY: "abc" });
  assert.deepEqual(values, [FAKE_PAT, FAKE_PLAIN]);
});

test("parseEnvFile reads KEY=value lines and unquotes", () => {
  const env = parseEnvFile(`# c\nA_TOKEN="${FAKE_PLAIN}"\nB=2\n`);
  assert.equal(env.A_TOKEN, FAKE_PLAIN);
  assert.equal(env.B, "2");
});

test("redactFileInPlace and redactFolder clean log files", () => {
  const dir = mkdtempSync(join(tmpdir(), "redact-"));
  writeFileSync(join(dir, "a.log"), `line ${FAKE_PAT}\n`);
  writeFileSync(join(dir, "b.log"), "clean\n");
  assert.equal(redactFolder(dir, [], 0), 1);
  assert.ok(!readFileSync(join(dir, "a.log"), "utf8").includes(FAKE_PAT));
  assert.equal(redactFileInPlace(join(dir, "b.log"), []), false);
});

test("a process that installs the stream wrapper never prints a fake PAT", () => {
  const script = `
    import { wrapStream } from ${JSON.stringify(new URL("../lib/redact.mts", import.meta.url).pathname)};
    wrapStream(process.stdout, [${JSON.stringify(FAKE_PLAIN)}]);
    wrapStream(process.stderr, []);
    console.log("out ${FAKE_PAT} ${FAKE_PLAIN}");
    console.error("err ${FAKE_PAT}");
  `;
  const r = spawnSync(process.execPath, ["--experimental-strip-types", "--disable-warning=ExperimentalWarning", "--input-type=module", "-e", script], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  for (const text of [r.stdout, r.stderr]) {
    assert.ok(!text.includes(FAKE_PAT));
    assert.ok(!text.includes(FAKE_PLAIN));
  }
  assert.ok(r.stdout.includes(MASK) && r.stderr.includes(MASK));
});
