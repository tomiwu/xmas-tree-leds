// xmas-tree-leds Sandcastle loop: implement -> independent review -> local checks -> PR -> CI -> squash merge.
//
// One iteration:
//   1. Find the open "Sandcastle" issues. An issue is ready when every "Blocked by #N" issue is closed.
//      Order: priority label (critical, high, medium, low), then the lowest number.
//   2. If the issue has an open PR (branch sandcastle/issue-<N>-*), resume it: wait for CI, fix CI failures.
//      If CI is green, the loop squash-merges the PR (merge rule from Tomasz, 2026-12-03: merge when all CI is green).
//   3. Else: sandbox on a new branch. Claude Code implements. A second agent reviews: Cursor CLI models from
//      REVIEW_CURSOR_MODELS, or Claude Code (REVIEW_CLAUDE_MODEL) when that list is empty or no model works.
//      Local checks run; the fixer gets the log (up to MAX_FIX_ATTEMPTS).
//   4. Push, open the PR, wait up to CI_WAIT_MINUTES for GitHub Actions. On a CI failure the fixer gets
//      the failed job logs (up to MAX_FIX_ATTEMPTS). Green CI: squash merge, delete the branch,
//      close the issue if it is still open, record it in finishedIssues, post "pr_merged", go on to the next ready issue.
//      Before a new issue starts, read it again and skip it when it is closed or a loop PR for it is already merged.
//      "No commits" on an issue that is already done does not post "ci_failed".
//      CI not green after the fix attempts: no merge, post "ci_failed".
//   5. No ready issue: post "loop_idle" once, poll every IDLE_POLL_MINUTES.
//      No open Sandcastle issue: post "done" and stop.
// Events go to LOOP_WEBHOOK_URL with "Authorization: Bearer LOOP_WEBHOOK_KEY" (orchestrator env only).
// Status for the loop-health routine: STATUS_FILE (state, lastOutputAt).

import * as sandcastle from "@ai-hero/sandcastle";
import { podman } from "@ai-hero/sandcastle/sandboxes/podman";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, readdirSync, readFileSync, statSync, writeFileSync, renameSync } from "node:fs";
import { join } from "node:path";

const PROJECT = process.env.PROJECT ?? "xmas-tree-leds";
const STATUS_FILE = process.env.STATUS_FILE ?? `/tmp/${PROJECT}-loop.status.json`;
const IMAGE = process.env.SANDCASTLE_IMAGE ?? `localhost/sandcastle:${PROJECT}`;
const CLAUDE_MODEL = process.env.CLAUDE_MODEL ?? "claude-sonnet-5-5";
const REVIEW_CURSOR_MODELS = (process.env.REVIEW_CURSOR_MODELS ?? "grok-4.7-high,cursor-grok-4.6-high")
  .split(",").map((m) => m.trim()).filter(Boolean);
const REVIEW_CLAUDE_MODEL = process.env.REVIEW_CLAUDE_MODEL ?? "opus";
const MAX_FIX_ATTEMPTS = Number(process.env.MAX_FIX_ATTEMPTS ?? "3");
const CI_WAIT_MS = Number(process.env.CI_WAIT_MINUTES ?? "30") * 60_000;
const IDLE_POLL_MS = Number(process.env.IDLE_POLL_MINUTES ?? "10") * 60_000;
const LIMIT_WAIT_MS = 30 * 60_000;
const LABEL = "Sandcastle";
const LOG_DIR = ".sandcastle/logs";
const NOTIFIED_FILE = join(LOG_DIR, "notified.json");
const LIMIT_ERROR = /usage limit|rate limit|quota|credit|out of (fast )?requests|insufficient|limit reached/i;
const MODEL_NOT_AVAILABLE = /not included in your (?:weekly )?usage|ActionRequiredError|model not found|invalid model|unknown model/i;
const PRIORITY: Record<string, number> = {
  "priority: critical": 0, "priority: high": 1, "priority: medium": 2, "priority: low": 3,
};

interface Issue { number: number; title: string; body: string; labels: { name: string }[] }
interface Pr { number: number; url: string; headRefName: string }
type Ci = "pass" | "fail" | "pending" | "none";

// ---------- status, events, logging ----------

let state = "starting";
let current: { issue?: number; pr?: string } = {};
// Issues this process already finished. The picker skips them, so a stale GitHub issue list cannot start the same issue again.
const finishedIssues = new Set<number>();

function newestLogMtime(): number {
  let newest = 0;
  try {
    for (const f of readdirSync(LOG_DIR)) newest = Math.max(newest, statSync(join(LOG_DIR, f)).mtimeMs);
  } catch { /* no logs yet */ }
  return newest;
}

function writeStatus(extra: Record<string, unknown> = {}) {
  const newest = newestLogMtime();
  const lastOutputAt = new Date(newest > 0 ? newest : Date.now()).toISOString();
  const body = { project: PROJECT, state, pid: process.pid, ...current, lastOutputAt, updatedAt: new Date().toISOString(), ...extra };
  try {
    const tmp = `${STATUS_FILE}.tmp`;
    writeFileSync(tmp, JSON.stringify(body, null, 2));
    renameSync(tmp, STATUS_FILE);
  } catch (e) { console.log(`status write failed: ${e}`); }
}

function setState(next: string, extra: Record<string, unknown> = {}) {
  state = next;
  console.log(`[state] ${next} ${JSON.stringify({ ...current, ...extra })}`);
  writeStatus(extra);
}

async function post(event: string, data: { issue?: number; pr?: string } = {}) {
  const url = process.env.LOOP_WEBHOOK_URL;
  const key = process.env.LOOP_WEBHOOK_KEY;
  if (!url || !key) { console.log(`[event] ${event} not sent: webhook URL or key missing`); return; }
  const body = { source: "sandcastle-loop", project: PROJECT, event, ...data, at: new Date().toISOString() };
  try {
    const res = await fetch(url, {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${key}` },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(20_000),
    });
    console.log(`[event] ${event} sent: HTTP ${res.status}`);
  } catch (e) {
    console.log(`[event] ${event} failed: ${`${e}`.slice(0, 200)}`);
  }
}

function notified(): Record<string, string> {
  try { return JSON.parse(readFileSync(NOTIFIED_FILE, "utf8")); } catch { return {}; }
}
function markNotified(key: string) {
  const all = notified();
  all[key] = new Date().toISOString();
  writeFileSync(NOTIFIED_FILE, JSON.stringify(all, null, 2));
}

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

// ---------- git and GitHub ----------

function sh(cmd: string, args: string[]): string {
  return execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"] }).trim();
}

function priority(issue: Issue): number {
  const values = issue.labels.map((l) => PRIORITY[l.name]).filter((v) => v !== undefined);
  return values.length ? Math.min(...values) : PRIORITY["priority: medium"];
}

function blockers(issue: Issue): number[] {
  return [...(issue.body ?? "").matchAll(/Blocked by:?\s*\**\s*((?:#\d+[\s,and]*)+)/gi)]
    .flatMap((m) => [...m[1].matchAll(/#(\d+)/g)].map((n) => Number(n[1])));
}

function openSandcastleIssues(): Issue[] {
  return JSON.parse(sh("gh", ["issue", "list", "--state", "open", "--label", LABEL, "--limit", "200",
    "--json", "number,title,body,labels"]));
}

function isOpen(n: number, cache: Map<number, boolean>): boolean {
  if (!cache.has(n)) {
    const s = spawnSync("gh", ["issue", "view", String(n), "--json", "state", "--jq", ".state"], { encoding: "utf8" });
    cache.set(n, s.stdout.trim() === "OPEN");
  }
  return cache.get(n)!;
}

function readyIssues(open: Issue[], skip: Set<number>): Issue[] {
  const cache = new Map<number, boolean>(open.map((i) => [i.number, true]));
  return open
    .filter((i) => !skip.has(i.number) && !finishedIssues.has(i.number) && blockers(i).every((b) => !isOpen(b, cache)))
    .sort((a, b) => priority(a) - priority(b) || a.number - b.number);
}

function readIssueState(n: number): string {
  return spawnSync("gh", ["issue", "view", String(n), "--json", "state", "--jq", ".state"], { encoding: "utf8" }).stdout.trim();
}

// True when a merged PR has a branch name sandcastle/issue-<N>-*.
function hasMergedLoopPr(n: number): boolean {
  const r = spawnSync("gh", ["pr", "list", "--state", "merged", "--limit", "200", "--json", "headRefName"], { encoding: "utf8" });
  if (r.status !== 0) return false;
  try {
    const prs: { headRefName: string }[] = JSON.parse(r.stdout || "[]");
    const prefix = `sandcastle/issue-${n}-`;
    return prs.some((p) => p.headRefName.startsWith(prefix));
  } catch { return false; }
}

// True when this process already finished the issue, the issue is closed, or a loop PR for it is merged.
function isAlreadyDone(n: number): boolean {
  return finishedIssues.has(n) || readIssueState(n) === "CLOSED" || hasMergedLoopPr(n);
}

async function ensureIssueClosed(n: number, prUrl?: string) {
  for (let i = 0; i < 3; i++) {
    if (readIssueState(n) === "CLOSED") return;
    const args = ["issue", "close", String(n)];
    if (prUrl) args.push("--comment", `Merged in ${prUrl}.`);
    spawnSync("gh", args, { encoding: "utf8" });
    if (i < 2) await sleep(1_000);
  }
}

function openPrFor(issue: number): Pr | undefined {
  const prs: Pr[] = JSON.parse(sh("gh", ["pr", "list", "--state", "open", "--limit", "100", "--json", "number,url,headRefName"]));
  return prs.find((p) => p.headRefName.startsWith(`sandcastle/issue-${issue}-`));
}

function ciState(url: string): Ci {
  const r = spawnSync("gh", ["pr", "checks", url, "--json", "name,bucket"], { encoding: "utf8" });
  const text = `${r.stdout}${r.stderr}`;
  if (/no checks reported/i.test(text)) return "none";
  let checks: { name: string; bucket: string }[] = [];
  try { checks = JSON.parse(r.stdout || "[]"); } catch { return "pending"; }
  if (!checks.length) return "none";
  if (checks.some((c) => c.bucket === "fail" || c.bucket === "cancel")) return "fail";
  if (checks.some((c) => c.bucket === "pending")) return "pending";
  return checks.every((c) => c.bucket === "pass") ? "pass" : "fail";
}

async function waitForCi(url: string): Promise<Ci> {
  const start = Date.now();
  let seen = false;
  while (Date.now() - start < CI_WAIT_MS) {
    const s = ciState(url);
    if (s === "pass" || s === "fail") return s;
    if (s === "pending") seen = true;
    // No checks after 5 minutes: CI does not run for this PR.
    if (s === "none" && !seen && Date.now() - start > 5 * 60_000) return "none";
    console.log(`CI for ${url}: ${s}. Wait.`);
    writeStatus();
    await sleep(30_000);
  }
  return ciState(url) === "pass" ? "pass" : "pending";
}

function failedCiLog(url: string): string {
  const r = spawnSync("gh", ["pr", "checks", url, "--json", "name,bucket,link"], { encoding: "utf8" });
  let checks: { name: string; bucket: string; link: string }[] = [];
  try { checks = JSON.parse(r.stdout || "[]"); } catch { /* empty */ }
  const failed = checks.filter((c) => c.bucket === "fail" || c.bucket === "cancel");
  if (!failed.length) return "No GitHub Actions check ran for this PR. Check .github/workflows/ci.yml (triggers: pull_request and push to main).";
  return failed.map((c) => {
    const jobId = c.link?.match(/job\/(\d+)/)?.[1];
    const raw = jobId ? spawnSync("gh", ["api", `repos/{owner}/{repo}/actions/jobs/${jobId}/logs`], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).stdout : "";
    const clean = (raw ?? "").replace(/\x1b\[[0-9;]*m/g, "").split("\n")
      .filter((l) => !/Downloading|Downloaded|Compiling [a-z0-9_-]+ v|Checking https|Fresh /.test(l));
    return `## CI job ${c.name}\n${clean.slice(-150).join("\n")}`;
  }).join("\n").slice(-12_000);
}

// ---------- agents ----------

function logHas(name: string, re: RegExp): boolean {
  try {
    const files = readdirSync(LOG_DIR).filter((f) => f.endsWith(`-${name}.log`))
      .map((f) => join(LOG_DIR, f)).sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
    return files.length > 0 && re.test(readFileSync(files[0], "utf8").slice(-4000));
  } catch { return false; }
}

class LimitError extends Error {}

type RunOptions = Omit<Parameters<sandcastle.Sandbox["run"]>[0], "agent">;

async function runClaude(box: sandcastle.Sandbox, options: RunOptions, model = CLAUDE_MODEL) {
  try {
    return await box.run({ ...options, agent: sandcastle.claudeCode(model, { effort: "high" }) });
  } catch (e) {
    if (LIMIT_ERROR.test(`${e}`) || logHas(options.name ?? "", LIMIT_ERROR)) throw new LimitError(`${e}`);
    throw e;
  }
}

// Name of the reviewer of the current issue (for the PR text).
let reviewer = `Claude Code (${REVIEW_CLAUDE_MODEL})`;

// Review by a second agent: Cursor CLI models first (when REVIEW_CURSOR_MODELS has any), else Claude Code.
async function runReview(box: sandcastle.Sandbox, args: Record<string, string>) {
  for (const model of REVIEW_CURSOR_MODELS) {
    const name = `reviewer-${model}`;
    try {
      const r = await box.run({ name, maxIterations: 1, promptFile: "./.sandcastle/review-prompt.md", promptArgs: args, agent: sandcastle.cursor(model) });
      if (!logHas(name, MODEL_NOT_AVAILABLE) && !logHas(name, LIMIT_ERROR)) {
        console.log(`Review done with Cursor CLI (${model}).`);
        reviewer = `Cursor CLI (${model})`;
        return;
      }
      console.log(`Review model ${model} is not available. Try the next one.`);
    } catch (e) {
      console.log(`Review with ${model} failed: ${`${e}`.slice(0, 200)}. Try the next one.`);
    }
  }
  console.log(`Review with Claude Code (${REVIEW_CLAUDE_MODEL}).`);
  reviewer = `Claude Code (${REVIEW_CLAUDE_MODEL})`;
  await runClaude(box, { name: "reviewer-claude", maxIterations: 1, promptFile: "./.sandcastle/review-prompt.md", promptArgs: args }, REVIEW_CLAUDE_MODEL);
}

async function runChecks(box: sandcastle.Sandbox): Promise<{ ok: boolean; log: string }> {
  const cmd = [
    "if [ -x scripts/precommit.sh ]; then scripts/precommit.sh;",
    "elif [ -f Cargo.toml ]; then cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace;",
    "else echo 'No Cargo.toml and no scripts/precommit.sh yet.'; fi",
  ].join(" ");
  const r = await box.exec(`(${cmd}) > /tmp/checks.log 2>&1; rc=$?; tail -n 200 /tmp/checks.log; exit $rc`);
  return { ok: r.exitCode === 0, log: `## local checks (scripts/precommit.sh or cargo fmt/clippy/test)\n${r.stdout}` };
}

function prepareBranch(branch: string) {
  spawnSync("git", ["fetch", "origin", branch]);
  spawnSync("git", ["branch", "-f", branch, `origin/${branch}`]);
}

async function withSandbox<T>(branch: string, fn: (box: sandcastle.Sandbox) => Promise<T>): Promise<T> {
  const box = await sandcastle.createSandbox({ branch, sandbox: podman({ imageName: IMAGE }) });
  try { return await fn(box); } finally { await box.close(); }
}

// ---------- one issue ----------

async function implement(issue: Issue, branch: string): Promise<boolean> {
  const args = { ISSUE: String(issue.number), BRANCH: branch };
  return withSandbox(branch, async (box) => {
    setState("implementing");
    const impl = await runClaude(box, { name: "implementer", maxIterations: 1, promptFile: "./.sandcastle/implement-prompt.md", promptArgs: args });
    if (!impl.commits.length) { console.log(`No commits for #${issue.number}.`); return false; }
    setState("reviewing");
    await runReview(box, args);
    for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
      setState("checking", { attempt });
      const result = await runChecks(box);
      if (result.ok) return true;
      console.log(`Local checks failed for #${issue.number} (attempt ${attempt}).`);
      if (attempt === MAX_FIX_ATTEMPTS) return false;
      setState("fixing", { attempt: attempt + 1 });
      await runClaude(box, { name: `fixer-${attempt + 1}`, maxIterations: 1, promptFile: "./.sandcastle/fix-prompt.md", promptArgs: { ...args, CHECK_LOG: result.log.slice(-12_000) } });
    }
    return false;
  });
}

// Wait for CI and fix CI failures. Returns true when CI is green.
async function driveCi(issue: Issue, branch: string, url: string): Promise<boolean> {
  for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
    setState("waiting_ci", { attempt });
    const ci = await waitForCi(url);
    if (ci === "pass") return true;
    if (ci === "pending") { console.log(`CI still runs after ${CI_WAIT_MS / 60_000} min for ${url}. Check again later.`); return false; }
    if (attempt === MAX_FIX_ATTEMPTS) break;
    console.log(`CI ${ci} for ${url}. Run the CI fixer (attempt ${attempt + 1}).`);
    const log = failedCiLog(url);
    prepareBranch(branch);
    setState("fixing_ci", { attempt: attempt + 1 });
    await withSandbox(branch, (box) => runClaude(box, {
      name: `ci-fixer-${attempt + 1}`, maxIterations: 1, promptFile: "./.sandcastle/fix-prompt.md",
      promptArgs: { ISSUE: String(issue.number), BRANCH: branch, CHECK_LOG: log },
    }));
    sh("git", ["push", "-f", "origin", branch]);
    await sleep(20_000);
  }
  const key = `ci_failed:${url}`;
  if (!notified()[key]) {
    spawnSync("gh", ["issue", "comment", String(issue.number), "--body",
      `Sandcastle: CI still fails after ${MAX_FIX_ATTEMPTS} fix attempts on ${url}. The loop skips this issue until a human looks at it.`]);
    await post("ci_failed", { issue: issue.number, pr: url });
    markNotified(key);
  }
  return false;
}

function prState(url: string): string {
  return spawnSync("gh", ["pr", "view", url, "--json", "state", "--jq", ".state"], { encoding: "utf8" }).stdout.trim();
}

// CI is green: squash merge, delete the branch, close the issue if GitHub did not, post "pr_merged".
// Returns true when the PR is merged. On a merge error: no "pr_merged", an issue comment and "ci_failed".
async function mergeGreen(issue: Issue, url: string, branch: string): Promise<boolean> {
  setState("merging", { pr: url });
  const merge = spawnSync("gh", ["pr", "merge", url, "--squash"], { encoding: "utf8" });
  if (merge.status !== 0 && prState(url) !== "MERGED") {
    const reason = `${merge.stderr}`.trim().slice(0, 300);
    console.log(`Merge of ${url} failed: ${reason}`);
    const key = `merge_failed:${url}`;
    if (!notified()[key]) {
      spawnSync("gh", ["issue", "comment", String(issue.number), "--body",
        `Sandcastle: CI is green but the squash merge of ${url} failed: ${reason}. The loop skips this issue until a human looks at it.`]);
      await post("ci_failed", { issue: issue.number, pr: url });
      markNotified(key);
    }
    return false;
  }
  finishedIssues.add(issue.number);
  spawnSync("gh", ["api", "-X", "DELETE", `repos/{owner}/{repo}/git/refs/heads/${branch}`], { encoding: "utf8" });
  spawnSync("git", ["branch", "-D", branch], { encoding: "utf8" });
  await ensureIssueClosed(issue.number, url);
  const key = `pr_merged:${url}`;
  if (!notified()[key]) {
    await post("pr_merged", { issue: issue.number, pr: url });
    markNotified(key);
  }
  console.log(`PR ${url} is green and merged.`);
  return true;
}

// Returns "merged" | "red" | "pending" | "stuck"
async function work(issue: Issue): Promise<string> {
  current = { issue: issue.number };
  if (isAlreadyDone(issue.number)) {
    finishedIssues.add(issue.number);
    await ensureIssueClosed(issue.number);
    console.log(`Issue #${issue.number} is already done. Skip.`);
    return "merged";
  }
  const existing = openPrFor(issue.number);
  if (existing) {
    current.pr = existing.url;
    const s = ciState(existing.url);
    if (s === "pass") return (await mergeGreen(issue, existing.url, existing.headRefName)) ? "merged" : "red";
    if (notified()[`ci_failed:${existing.url}`]) return "red";
    console.log(`Resume the open PR ${existing.url} (CI: ${s}).`);
    prepareBranch(existing.headRefName);
    const ok = await driveCi(issue, existing.headRefName, existing.url);
    if (ok) return (await mergeGreen(issue, existing.url, existing.headRefName)) ? "merged" : "red";
    return ciState(existing.url) === "pending" ? "pending" : "red";
  }

  console.log(`\n=== Issue #${issue.number}: ${issue.title} ===\n`);
  const branch = `sandcastle/issue-${issue.number}-${Date.now()}`;
  const passed = await implement(issue, branch);
  if (!passed) {
    if (isAlreadyDone(issue.number)) {
      finishedIssues.add(issue.number);
      await ensureIssueClosed(issue.number);
      spawnSync("git", ["push", "origin", "--delete", branch], { encoding: "utf8" });
      spawnSync("git", ["branch", "-D", branch], { encoding: "utf8" });
      console.log(`Issue #${issue.number} is already done (no new commits). Do not post ci_failed.`);
      return "merged";
    }
    spawnSync("git", ["push", "-f", "origin", branch]);
    spawnSync("gh", ["issue", "comment", String(issue.number), "--body",
      `Sandcastle: the local checks failed after ${MAX_FIX_ATTEMPTS} fix attempts (or the agent made no commit). Branch: \`${branch}\`. The loop skips this issue.`]);
    await post("ci_failed", { issue: issue.number });
    return "stuck";
  }
  sh("git", ["push", "-f", "origin", branch]);
  const commits = sh("git", ["log", "--reverse", "--format=%B", `main..${branch}`]);
  const url = sh("gh", ["pr", "create", "--base", "main", "--head", branch, "--title", issue.title, "--body",
    `This PR implements #${issue.number}.\n\n${commits}\n\nAuthor: Claude Code (${CLAUDE_MODEL}). Independent review: ${reviewer}.\nLocal checks pass in the Sandcastle image (no Xtensa toolchain; firmware builds in CI only, PRD D7).\n\nMerge rule: the loop squash-merges this PR when all CI checks are green.\n\nCloses #${issue.number}`]);
  current.pr = url;
  console.log(`PR: ${url}`);
  const ok = await driveCi(issue, branch, url);
  if (ok) return (await mergeGreen(issue, url, branch)) ? "merged" : "red";
  return ciState(url) === "pending" ? "pending" : "red";
}

// ---------- main ----------

async function main() {
  setState("starting");
  const heartbeat = setInterval(() => writeStatus(), 60_000);
  heartbeat.unref();
  const skip = new Set<number>();
  let idlePosted = false;

  while (true) {
    sh("git", ["checkout", "-q", "main"]);
    sh("git", ["pull", "-q", "--rebase", "origin", "main"]);
    const open = openSandcastleIssues();
    if (!open.length) {
      current = {};
      setState("done");
      await post("done");
      console.log("All Sandcastle issues are closed. Stopping.");
      return;
    }
    const ready = readyIssues(open, skip);
    let worked = false;
    for (const issue of ready) {
      let result: string;
      try {
        result = await work(issue);
      } catch (e) {
        if (e instanceof LimitError) {
          setState("limit_wait", { reason: `${e}`.slice(0, 200) });
          console.log(`Claude limit. Wait ${LIMIT_WAIT_MS / 60_000} min, then retry.`);
          await sleep(LIMIT_WAIT_MS);
          worked = true;
          break;
        }
        throw e;
      }
      console.log(`Issue #${issue.number}: ${result}.`);
      if (result === "stuck" || result === "red") skip.add(issue.number);
      // Pending waits for CI: look at the next ready issue. After a merge, start again from main.
      if (result === "pending") continue;
      worked = true;
      break;
    }
    if (worked) { idlePosted = false; continue; }

    current = {};
    setState("waiting", { reason: "no issue to work on: blocked by an open issue, waiting for CI, or skipped", open: open.length });
    if (!idlePosted) { await post("loop_idle"); idlePosted = true; }
    await sleep(IDLE_POLL_MS);
  }
}

process.on("SIGTERM", () => { setState("stopped"); process.exit(143); });
process.on("SIGINT", () => { setState("stopped"); process.exit(130); });

try {
  await main();
} catch (e) {
  console.error(`Loop crashed: ${e instanceof Error ? e.stack ?? e.message : e}`);
  setState("crashed", { error: `${e}`.slice(0, 300) });
  await post("loop_crashed", current);
  process.exitCode = 1;
}
