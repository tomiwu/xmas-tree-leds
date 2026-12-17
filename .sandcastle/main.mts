// xmas-tree-leds Sandcastle loop: implement -> independent review -> local checks -> PR -> CI -> squash merge.
//
// One iteration:
//   1. Find the open "Sandcastle" issues. An issue is ready when every "Blocked by #N" issue is closed.
//      Stale `blocked` labels are removed. Issues with the `loop-failed` label wait for a human.
//      Order: priority label (critical, high, medium, low), then the lowest number.
//   2. If the issue has an open PR (branch sandcastle/issue-<N>-*), resume it: wait for CI, fix CI failures.
//      A PR that changes 0 files is closed. If CI is green on the exact head SHA, the loop squash-merges the PR
//      with --match-head-commit (merge rule from Tomasz, 2026-12-03). It never uses an admin override.
//   3. Else: sandbox on a new branch. Claude Code implements. A second agent reviews: Cursor CLI models from
//      REVIEW_CURSOR_MODELS, or Claude Code (REVIEW_CLAUDE_MODEL, a different model than the author).
//      Local checks run; the fixer gets the log (up to MAX_FIX_ATTEMPTS).
//   4. Push, open the PR ("pr_opened"), wait up to CI_WAIT_MINUTES for GitHub Actions. On a CI failure the fixer gets
//      the failed job logs (up to MAX_FIX_ATTEMPTS). If no job started or a billing annotation exists, the loop stops
//      with a blocker (no fixer try). Green CI: squash merge, delete the branch, close the issue.
//   5. A Claude 5-hour or weekly limit changes the loop to the local Cursor CLI fallback chain (project-blueprint v0.4,
//      see lib/chain.mts). The loop goes back to Claude at the start of a phase after the reset. If no fallback can run
//      (no CURSOR_API_KEY in .sandcastle/.env, CURSOR_FALLBACK=0, or every fallback fails), the loop pauses until the
//      reset time ("limit_wait"). The same issue is retried after the reset. It is not marked as failed.
//   6. No ready issue: post "loop_idle" once, poll every IDLE_POLL_MINUTES. Idle polls do not count for MAX_ITERATIONS.
//      No open Sandcastle issue: post "done" and stop.
// Events (pr_opened, ci_failed, loop_idle, loop_crashed, done) go to LOOP_WEBHOOK_URL with "Authorization: Bearer
// LOOP_WEBHOOK_KEY" (orchestrator env only, never in the container).
// Status for the loop-health routine: STATUS_FILE with last_progress_at (see writeStatus).
// Pure rules are in .sandcastle/lib and have tests: scripts/loop-tests.sh.

import * as sandcastle from "@ai-hero/sandcastle";
import { podman } from "@ai-hero/sandcastle/sandboxes/podman";
import { spawnSync } from "node:child_process";
import type { SpawnSyncOptions, SpawnSyncReturns } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, statSync, statfsSync, unlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { blockerReason, evaluateChecks } from "./lib/checks.mts";
import type { Ci, CheckRun } from "./lib/checks.mts";
import { BLOCKED_LABEL, FAILED_LABEL, blockers, orderReady, shouldStopForCap, staleBlocked } from "./lib/issues.mts";
import type { Issue } from "./lib/issues.mts";
import { MODEL_NOT_AVAILABLE, classifyFailure, formatWarsaw, parseResetTime } from "./lib/limit.mts";
import {
  agentBeforePhase, agentLabel, buildChain, isDisallowedCursorModel, nextAgentAfterStall, parseCursorModels, pickReviewModel,
} from "./lib/chain.mts";
import type { Agent } from "./lib/chain.mts";
import { parseEnvFile, redact, redactFolder, secretValues, wrapStream } from "./lib/redact.mts";
import { failureText, isTransientOutcome, retrySync } from "./lib/retry.mts";
import { IdleWatch, MIN, descendants } from "./lib/watch.mts";

const PROJECT = process.env.PROJECT ?? "xmas-tree-leds";
const STATE_DIR = process.env.STATE_DIR ?? `/workspace/${PROJECT}-state`;
const STATUS_FILE = process.env.STATUS_FILE ?? join(STATE_DIR, `${PROJECT}-loop.status.json`);
const LIMIT_FILE = join(STATE_DIR, `${PROJECT}-limit.json`);
const IMAGE = process.env.SANDCASTLE_IMAGE ?? `localhost/sandcastle:${PROJECT}`;
const CLAUDE_MODEL = process.env.CLAUDE_MODEL ?? "claude-sonnet-5-5";
// Review models from REVIEW_CURSOR_MODELS. Composer 2.5, Grok and -fast ids are not allowed (blueprint v0.4).
const REVIEW_CURSOR_MODELS = (process.env.REVIEW_CURSOR_MODELS ?? "")
  .split(",").map((m) => m.trim()).filter(Boolean).filter((m) => {
    if (!isDisallowedCursorModel(m)) return true;
    console.log(`Review model ${m} is not allowed (no Composer 2.5, no Grok, no -fast). Skip it.`);
    return false;
  });
const REVIEW_CLAUDE_MODEL = process.env.REVIEW_CLAUDE_MODEL ?? "opus";
const MAX_FIX_ATTEMPTS = Number(process.env.MAX_FIX_ATTEMPTS ?? "3");
const MAX_ITERATIONS = Number(process.env.MAX_ITERATIONS ?? "0");
const CI_WAIT_MS = Number(process.env.CI_WAIT_MINUTES ?? "30") * MIN;
const IDLE_POLL_MS = Number(process.env.IDLE_POLL_MINUTES ?? "10") * MIN;
const LIMIT_FALLBACK_MS = 30 * MIN;
const LIMIT_MARGIN_MS = MIN;
const MIN_FREE_BYTES = Number(process.env.MIN_FREE_GB ?? "1.5") * 1024 ** 3;
const DEFAULT_REQUIRED = "fmt,clippy,test,coverage,wasm,firmware-esp32,firmware-esp32s3,crap";
const LABEL = "Sandcastle";
const LOG_DIR = ".sandcastle/logs";
const NOTIFIED_FILE = join(LOG_DIR, "notified.json");

interface Pr { number: number; url: string; headRefName: string }
type MergeResult = "merged" | "red" | "pending";
type Data = { issue?: number; pr?: string };

// ---------- secrets stay out of logs ----------

const SECRETS = secretValues({
  ...parseEnvFile(existsSync(".sandcastle/.env") ? readFileSync(".sandcastle/.env", "utf8") : ""),
  ...process.env,
});
wrapStream(process.stdout as never, SECRETS);
wrapStream(process.stderr as never, SECRETS);

// ---------- status, progress, events ----------

let state = "starting";
let current: Data = {};
const startedAt = new Date().toISOString();
// Monotonic clock: box sleep does not count as idle time.
const watch = new IdleWatch(() => performance.now());
let lastProgressAt = startedAt;
let lastLogMtime = 0;
let lastRedactMs = Date.now();
// Issues this process already finished. The picker skips them, so a stale GitHub issue list cannot start the same issue again.
const finishedIssues = new Set<number>();

function markProgress(at: Date = new Date()) {
  watch.mark();
  lastProgressAt = at.toISOString();
}

function newestLogMtime(): number {
  let newest = 0;
  try {
    for (const f of readdirSync(LOG_DIR)) newest = Math.max(newest, statSync(join(LOG_DIR, f)).mtimeMs);
  } catch { /* no logs yet */ }
  return newest;
}

// Agent log output is progress.
function syncLogProgress() {
  const newest = newestLogMtime();
  if (newest > lastLogMtime) { lastLogMtime = newest; markProgress(new Date(newest)); }
}

// Fields: project, state, pid, issue, pr, started_at, last_progress_at (wall time of the last progress),
// idle_seconds (monotonic), updated_at, and for a pause: resume_at, resume_at_warsaw, reason.
function writeStatus(extra: Record<string, unknown> = {}) {
  const body = {
    project: PROJECT, state, pid: process.pid, ...current, started_at: startedAt,
    last_progress_at: lastProgressAt, idle_seconds: Math.round(watch.idleMs() / 1000),
    updated_at: new Date().toISOString(), ...extra,
  };
  try {
    const tmp = `${STATUS_FILE}.tmp`;
    writeFileSync(tmp, redact(JSON.stringify(body, null, 2), SECRETS));
    renameSync(tmp, STATUS_FILE);
  } catch (e) { console.log(`status write failed: ${e}`); }
}

let stateExtra: Record<string, unknown> = {};
function setState(next: string, extra: Record<string, unknown> = {}) {
  state = next;
  stateExtra = extra;
  markProgress();
  console.log(`[state] ${next} ${JSON.stringify({ ...current, ...extra })}`);
  writeStatus(extra);
}

async function post(event: string, data: Data = {}) {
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
function sleepSync(ms: number) { Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms); }

// ---------- process tree, stop ----------

function killTree() {
  const ps = spawnSync("ps", ["-eo", "pid=,ppid="], { encoding: "utf8" }).stdout ?? "";
  for (const pid of descendants(ps, process.pid).reverse()) {
    try { process.kill(pid, "SIGKILL"); } catch { /* already gone */ }
  }
}

// Only this project's own podman store: every container in it belongs to this loop.
function removeOwnContainers() {
  if (!(process.env.CONTAINERS_STORAGE_CONF ?? "").includes(`${PROJECT}-podman`)) return;
  spawnSync("podman", ["rm", "-f", "-a"], { timeout: 60_000 });
}

function shutdown(next: string, code: number): never {
  setState(next);
  killTree();
  removeOwnContainers();
  process.exit(code);
}

// ---------- git and GitHub (transient errors are retried with backoff) ----------

function run(cmd: string, args: string[], opts: SpawnSyncOptions = {}): SpawnSyncReturns<string> {
  return retrySync(
    () => spawnSync(cmd, args, { encoding: "utf8", timeout: 180_000, maxBuffer: 64 * 1024 * 1024, ...opts }) as SpawnSyncReturns<string>,
    sleepSync,
  );
}
const gh = (args: string[], opts: SpawnSyncOptions = {}) => run("gh", args, opts);

// A transient failure (for example `gh` killed by the OOM killer, status null and empty stderr) that stays after the retries.
class TransientCommandError extends Error {}

function sh(cmd: string, args: string[]): string {
  const r = run(cmd, args);
  if (r.status !== 0) {
    const text = `${cmd} ${args.slice(0, 2).join(" ")} failed: ${failureText(r).slice(0, 300)}`;
    throw isTransientOutcome(r) ? new TransientCommandError(text) : new Error(text);
  }
  return (r.stdout ?? "").trim();
}

function openSandcastleIssues(): Issue[] {
  return JSON.parse(sh("gh", ["issue", "list", "--state", "open", "--label", LABEL, "--limit", "200",
    "--json", "number,title,body,labels"]));
}

function readIssueState(n: number): string {
  return (gh(["issue", "view", String(n), "--json", "state", "--jq", ".state"]).stdout ?? "").trim();
}

function readyIssues(open: Issue[], skip: Set<number>): Issue[] {
  const cache = new Map<number, boolean>(open.map((i) => [i.number, true]));
  const isOpen = (n: number) => {
    if (!cache.has(n)) cache.set(n, readIssueState(n) === "OPEN");
    return cache.get(n) as boolean;
  };
  for (const issue of staleBlocked(open, isOpen)) {
    gh(["issue", "edit", String(issue.number), "--remove-label", BLOCKED_LABEL]);
    console.log(`Removed the stale '${BLOCKED_LABEL}' label from #${issue.number}.`);
  }
  return orderReady(open, skip, finishedIssues, isOpen);
}

// True when a merged PR has a branch name sandcastle/issue-<N>-*.
function hasMergedLoopPr(n: number): boolean {
  const r = gh(["pr", "list", "--state", "merged", "--limit", "200", "--json", "headRefName"]);
  if (r.status !== 0) return false;
  try {
    const prs: { headRefName: string }[] = JSON.parse(r.stdout || "[]");
    return prs.some((p) => p.headRefName.startsWith(`sandcastle/issue-${n}-`));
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
    gh(args);
    if (i < 2) await sleep(1_000);
  }
}

// `loop-failed` keeps a failed issue visible on GitHub. The picker skips it until a human removes the label.
function markLoopFailed(n: number) {
  gh(["label", "create", FAILED_LABEL, "--color", "B60205", "--description", "The Sandcastle loop could not finish this issue", "--force"]);
  gh(["issue", "edit", String(n), "--add-label", FAILED_LABEL]);
}

function openPrFor(issue: number): Pr | undefined {
  const prs: Pr[] = JSON.parse(sh("gh", ["pr", "list", "--state", "open", "--limit", "100", "--json", "number,url,headRefName"]));
  return prs.find((p) => p.headRefName.startsWith(`sandcastle/issue-${issue}-`));
}

function prChangedFiles(url: string): number {
  return Number((gh(["pr", "view", url, "--json", "changedFiles", "--jq", ".changedFiles"]).stdout ?? "").trim() || "-1");
}

function branchChangedFiles(branch: string): number {
  const r = run("git", ["diff", "--name-only", `main...${branch}`]);
  return r.status === 0 ? (r.stdout ?? "").split("\n").filter(Boolean).length : -1;
}

// ---------- CI: decide on the exact head SHA ----------

let requiredCache: { at: number; names: string[] } | undefined;
function requiredChecks(): string[] {
  if (requiredCache && Date.now() - requiredCache.at < 10 * MIN) return requiredCache.names;
  const r = gh(["api", "repos/{owner}/{repo}/branches/main/protection/required_status_checks", "--jq", ".contexts[]"]);
  const fromApi = (r.stdout ?? "").split("\n").map((s) => s.trim()).filter(Boolean);
  const names = r.status === 0 && fromApi.length ? fromApi : (process.env.REQUIRED_CHECKS ?? DEFAULT_REQUIRED).split(",");
  requiredCache = { at: Date.now(), names };
  return names;
}

function headSha(url: string): string {
  return (gh(["pr", "view", url, "--json", "headRefOid", "--jq", ".headRefOid"]).stdout ?? "").trim();
}

function checkRuns(sha: string): CheckRun[] | undefined {
  const r = gh(["api", "--paginate", `repos/{owner}/{repo}/commits/${sha}/check-runs?per_page=100`,
    "--jq", ".check_runs[] | {id,name,status,conclusion}"]);
  if (r.status !== 0) return undefined;
  return (r.stdout ?? "").split("\n").filter(Boolean).map((l) => JSON.parse(l));
}

function ciStateForSha(sha: string): Ci {
  const runs = sha ? checkRuns(sha) : undefined;
  return runs ? evaluateChecks(requiredChecks(), runs) : "pending";
}

const ciState = (url: string): Ci => ciStateForSha(headSha(url));

class CiBlocker extends Error {}

// A fixer try cannot help when no job started or a billing or plan annotation exists. Stop and report.
function assertNoCiBlocker(sha: string) {
  const runs = checkRuns(sha) ?? [];
  const failed = runs.filter((r) => r.conclusion && r.conclusion !== "success" && r.conclusion !== "skipped").slice(0, 6);
  const notes = failed.flatMap((r) =>
    (gh(["api", `repos/{owner}/{repo}/check-runs/${r.id}/annotations`, "--jq", ".[].message"]).stdout ?? "").split("\n").filter(Boolean));
  const reason = blockerReason(runs, notes);
  if (reason) throw new CiBlocker(`CI blocker on ${sha.slice(0, 9)}: ${reason}`);
}

async function waitForCi(url: string): Promise<Ci> {
  const start = Date.now();
  let seen = false;
  while (Date.now() - start < CI_WAIT_MS) {
    const s = ciState(url);
    if (s === "pass" || s === "fail") return s;
    if (s === "pending") seen = true;
    // No checks after 5 minutes: CI does not run for this PR.
    if (s === "none" && !seen && Date.now() - start > 5 * MIN) return "none";
    console.log(`CI for ${url}: ${s}. Wait.`);
    markProgress();
    writeStatus();
    await sleep(30_000);
  }
  return ciState(url) === "pass" ? "pass" : "pending";
}

function failedCiLog(url: string): string {
  const r = gh(["pr", "checks", url, "--json", "name,bucket,link"]);
  let checks: { name: string; bucket: string; link: string }[] = [];
  try { checks = JSON.parse(r.stdout || "[]"); } catch { /* empty */ }
  const failed = checks.filter((c) => c.bucket === "fail" || c.bucket === "cancel");
  if (!failed.length) return "No GitHub Actions check ran for this PR. Check .github/workflows/ci.yml (triggers: pull_request and push to main).";
  return failed.map((c) => {
    const jobId = c.link?.match(/job\/(\d+)/)?.[1];
    const raw = jobId ? gh(["api", `repos/{owner}/{repo}/actions/jobs/${jobId}/logs`]).stdout : "";
    const clean = (raw ?? "").replace(/\x1b\[[0-9;]*m/g, "").split("\n")
      .filter((l) => !/Downloading|Downloaded|Compiling [a-z0-9_-]+ v|Checking https|Fresh /.test(l));
    return `## CI job ${c.name}\n${clean.slice(-150).join("\n")}`;
  }).join("\n").slice(-12_000);
}

// ---------- agents ----------

// Text of the newest agent log of THIS try (files changed since `sinceMs`), so an old limit text never counts.
function tryLogText(name: string, sinceMs: number): string {
  try {
    const files = readdirSync(LOG_DIR).filter((f) => f.endsWith(`-${name}.log`))
      .map((f) => ({ path: join(LOG_DIR, f), mtime: statSync(join(LOG_DIR, f)).mtimeMs }))
      .filter((f) => f.mtime >= sinceMs - 1_000).sort((a, b) => b.mtime - a.mtime);
    return files.length ? readFileSync(files[0].path, "utf8").slice(-4000) : "";
  } catch { return ""; }
}

class LimitError extends Error {}
class RuntimeFault extends Error {}

type RunOptions = Omit<Parameters<sandcastle.Sandbox["run"]>[0], "agent">;
type RunResult = Awaited<ReturnType<sandcastle.Sandbox["run"]>>;

// ---------- agent chain (project-blueprint v0.4) ----------

// Sandcastle copies the keys of .sandcastle/.env into the container. The Cursor CLI can log in only when that file
// has CURSOR_API_KEY. Never log the value.
function cursorKeyInEnvFile(): boolean {
  try {
    const line = readFileSync(".sandcastle/.env", "utf8").split("\n").find((l) => /^\s*CURSOR_API_KEY\s*=/.test(l)) ?? "";
    return line.replace(/^[^=]*=/, "").trim().replace(/^["']|["']$/g, "").length > 0;
  } catch { return false; }
}

const CURSOR_MODELS = parseCursorModels(process.env.CURSOR_MODELS ?? process.env.CURSOR_MODEL);
const CURSOR_READY = (process.env.CURSOR_FALLBACK ?? "1") !== "0" && cursorKeyInEnvFile();
const CHAIN = buildChain(CLAUDE_MODEL, CURSOR_MODELS, CURSOR_READY);
// Review during the fallback: Luna first, then Hydrogen. pickReviewModel skips the author model.
const FALLBACK_REVIEW_MODELS = parseCursorModels(process.env.CURSOR_REVIEW_MODEL ?? "gpt-6-luna-medium,gemini-4-hydrogen-medium");

console.log(
  `Agent chain: ${CHAIN.map(agentLabel).join(" -> ")}.` +
    (CURSOR_READY
      ? ` A Claude limit changes to the Cursor CLI until the reset. Fallback review: ${FALLBACK_REVIEW_MODELS.join(" or ")}.`
      : " Cursor CLI fallback is off (no CURSOR_API_KEY in .sandcastle/.env, or CURSOR_FALLBACK=0)."),
);

// Index in CHAIN of the agent that runs the next phase.
let agentIndex = 0;
// Wall-clock time (ms) when the Claude limit resets. Undefined: Claude has no known limit.
let claudeResetAtMs: number | undefined;
// Name of the author of the current issue (for the PR text).
let author = agentLabel(CHAIN[0]);

// A stall of a Cursor fallback model: a limit, a model that is not available, or a login error.
const CURSOR_STALL = /usage limit|rate limit|limit reached|hit your (?:[\w-]+ ){0,2}limit|quota|not logged in|authentication required|unauthorized/i;

// At the start of a phase: go back to Claude when the reset time has passed.
function beginPhase() {
  const back = agentBeforePhase(CHAIN, agentIndex, claudeResetAtMs, Date.now());
  if (back === agentIndex) return;
  console.log(`The Claude limit reset time has passed. Change from ${agentLabel(CHAIN[agentIndex])} back to ${agentLabel(CHAIN[back])}.`);
  agentIndex = back;
  claudeResetAtMs = undefined;
}

// Time until which the loop pauses when no agent is left: the known Claude reset, the reset in the text, or 30 min.
function pauseTarget(text: string): Date {
  if (claudeResetAtMs !== undefined && claudeResetAtMs > Date.now()) return new Date(claudeResetAtMs);
  const reset = parseResetTime(text);
  return reset ? new Date(reset.getTime() + LIMIT_MARGIN_MS) : new Date(Date.now() + LIMIT_FALLBACK_MS);
}

// No agent is left after a Claude limit (or after every fallback failed): pause until the Claude reset.
function giveUp(text: string): never {
  const until = pauseTarget(text);
  claudeResetAtMs = undefined;
  agentIndex = 0;
  throw new LimitError(`${text}\nresume_at=${until.toISOString()}`);
}

// Remember the Claude reset time from the limit text of this try.
function noteClaudeLimit(text: string) {
  const reset = parseResetTime(text);
  claudeResetAtMs = reset ? reset.getTime() + LIMIT_MARGIN_MS : Date.now() + LIMIT_FALLBACK_MS;
  console.log(`Claude limit: Claude is free again at ${formatWarsaw(new Date(claudeResetAtMs))}.`);
}

// Move to the next agent after a stall. Throws LimitError (pause) when no agent is left.
function advanceAfterStall(text: string) {
  const next = nextAgentAfterStall(CHAIN, agentIndex);
  if (next < 0) giveUp(text);
  console.log(`Change from ${agentLabel(CHAIN[agentIndex])} to ${agentLabel(CHAIN[next])} and run the phase again.`);
  agentIndex = next;
}

// Run one author or fixer phase with the current agent of the chain.
async function runAgent(box: sandcastle.Sandbox, options: RunOptions): Promise<RunResult> {
  beginPhase();
  for (;;) {
    const current = CHAIN[agentIndex];
    const onCursor = current.kind === "cursor";
    const started = Date.now();
    let failure = "";
    try {
      const result = await box.run({
        ...options,
        agent: onCursor ? sandcastle.cursor(current.model) : sandcastle.claudeCode(current.model, { effort: "high" }),
      });
      const log = tryLogText(options.name ?? "", started);
      const stalled = onCursor
        ? MODEL_NOT_AVAILABLE.test(log) || classifyFailure(log) === "limit" || CURSOR_STALL.test(log)
        : classifyFailure(log) === "limit" && !result.commits.length;
      if (!stalled) {
        if (!onCursor || options.name === "implementer") author = agentLabel(current);
        return result;
      }
      failure = `stall text in the agent log: ${log.slice(-300)}`;
    } catch (e) {
      const text = `${e}\n${tryLogText(options.name ?? "", started)}`;
      const kind = classifyFailure(text);
      // A container fault is not a limit and not a stall.
      if (kind === "runtime") throw new RuntimeFault(text.slice(0, 400));
      if (!onCursor && kind !== "limit") throw e;
      failure = text;
    }
    console.log(`${agentLabel(current)} stalled in ${options.name ?? "phase"}: ${failure.slice(0, 300)}`);
    if (!onCursor && classifyFailure(failure) === "limit") noteClaudeLimit(failure);
    advanceAfterStall(failure);
  }
}

// Name of the reviewer of the current issue (for the PR text).
let reviewer = `Claude Code (${REVIEW_CLAUDE_MODEL})`;

// One review try with a Cursor CLI model. True when the review is done.
async function tryCursorReview(box: sandcastle.Sandbox, model: string, args: Record<string, string>): Promise<boolean> {
  const name = `reviewer-${model}`;
  const started = Date.now();
  try {
    await box.run({ name, maxIterations: 1, promptFile: "./.sandcastle/review-prompt.md", promptArgs: args, agent: sandcastle.cursor(model) });
    const log = tryLogText(name, started);
    if (!MODEL_NOT_AVAILABLE.test(log) && classifyFailure(log) !== "limit" && !CURSOR_STALL.test(log)) {
      console.log(`Review done with Cursor CLI (${model}).`);
      reviewer = `Cursor CLI (${model})`;
      return true;
    }
    console.log(`Review model ${model} is not available. Try the next one.`);
  } catch (e) {
    if (classifyFailure(`${e}`) === "runtime") throw new RuntimeFault(`${e}`.slice(0, 400));
    console.log(`Review with ${model} failed: ${`${e}`.slice(0, 200)}. Try the next one.`);
  }
  return false;
}

// Review by a second agent, always a different model than the author.
// Claude author: Cursor CLI models from REVIEW_CURSOR_MODELS, else Claude Code (REVIEW_CLAUDE_MODEL).
// Cursor fallback author: a different allowed Cursor model (FALLBACK_REVIEW_MODELS, then the chain).
async function runReview(box: sandcastle.Sandbox, args: Record<string, string>) {
  beginPhase();
  const current: Agent = CHAIN[agentIndex];
  if (current.kind === "cursor") {
    if (await reviewWithFallbackModels(box, args, current.model)) return;
    giveUp(`No fallback review model could review the work of ${agentLabel(current)}.`);
  }
  for (const model of REVIEW_CURSOR_MODELS) {
    if (await tryCursorReview(box, model, args)) return;
  }
  await reviewWithClaude(box, args);
}

// Try each allowed review model that differs from the author. True when one review is done.
async function reviewWithFallbackModels(box: sandcastle.Sandbox, args: Record<string, string>, authorModel: string): Promise<boolean> {
  const candidates = [...FALLBACK_REVIEW_MODELS, ...CURSOR_MODELS];
  const order = candidates.filter((m, i) => candidates.indexOf(m) === i && pickReviewModel(authorModel, [m]));
  for (const model of order) {
    if (await tryCursorReview(box, model, args)) return true;
  }
  return false;
}

async function reviewWithClaude(box: sandcastle.Sandbox, args: Record<string, string>) {
  console.log(`Review with Claude Code (${REVIEW_CLAUDE_MODEL}).`);
  reviewer = `Claude Code (${REVIEW_CLAUDE_MODEL})`;
  const started = Date.now();
  try {
    await box.run({ name: "reviewer-claude", maxIterations: 1, promptFile: "./.sandcastle/review-prompt.md", promptArgs: args,
      agent: sandcastle.claudeCode(REVIEW_CLAUDE_MODEL, { effort: "high" }) });
    return;
  } catch (e) {
    const text = `${e}\n${tryLogText("reviewer-claude", started)}`;
    const kind = classifyFailure(text);
    if (kind === "runtime") throw new RuntimeFault(text.slice(0, 400));
    if (kind !== "limit") throw e;
    if (!CURSOR_READY) throw new LimitError(text);
    // The Claude review hit the limit: review with a different allowed Cursor model until the reset.
    noteClaudeLimit(text);
    agentIndex = nextAgentAfterStall(CHAIN, 0);
    if (await reviewWithFallbackModels(box, args, CLAUDE_MODEL)) return;
    giveUp(text);
  }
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
  run("git", ["fetch", "origin", branch]);
  run("git", ["branch", "-f", branch, `origin/${branch}`]);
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
    const impl = await runAgent(box, { name: "implementer", maxIterations: 1, promptFile: "./.sandcastle/implement-prompt.md", promptArgs: args });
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
      await runAgent(box, { name: `fixer-${attempt + 1}`, maxIterations: 1, promptFile: "./.sandcastle/fix-prompt.md", promptArgs: { ...args, CHECK_LOG: result.log.slice(-12_000) } });
    }
    return false;
  });
}

// Wait for CI and fix CI failures. Returns true when CI is green. Throws CiBlocker when a fixer try cannot help.
async function driveCi(issue: Issue, branch: string, url: string): Promise<boolean> {
  for (let attempt = 0; attempt <= MAX_FIX_ATTEMPTS; attempt++) {
    setState("waiting_ci", { attempt });
    const ci = await waitForCi(url);
    if (ci === "pass") return true;
    if (ci === "pending") { console.log(`CI still runs after ${CI_WAIT_MS / MIN} min for ${url}. Check again later.`); return false; }
    assertNoCiBlocker(headSha(url));
    if (attempt === MAX_FIX_ATTEMPTS) break;
    console.log(`CI ${ci} for ${url}. Run the CI fixer (attempt ${attempt + 1}).`);
    const log = failedCiLog(url);
    prepareBranch(branch);
    setState("fixing_ci", { attempt: attempt + 1 });
    await withSandbox(branch, (box) => runAgent(box, {
      name: `ci-fixer-${attempt + 1}`, maxIterations: 1, promptFile: "./.sandcastle/fix-prompt.md",
      promptArgs: { ISSUE: String(issue.number), BRANCH: branch, CHECK_LOG: log },
    }));
    sh("git", ["push", "-f", "origin", branch]);
    await sleep(20_000);
  }
  const key = `ci_failed:${url}`;
  if (!notified()[key]) {
    gh(["issue", "comment", String(issue.number), "--body",
      `Sandcastle: CI still fails after ${MAX_FIX_ATTEMPTS} fix attempts on ${url}. The loop skips this issue until a human looks at it.`]);
    await post("ci_failed", { issue: issue.number, pr: url });
    markNotified(key);
  }
  return false;
}

function prState(url: string): string {
  return (gh(["pr", "view", url, "--json", "state", "--jq", ".state"]).stdout ?? "").trim();
}

// Squash merge on the exact green head SHA (--match-head-commit). No admin override, no bypass.
async function mergeGreen(issue: Issue, url: string, branch: string): Promise<MergeResult> {
  setState("merging", { pr: url });
  const sha = headSha(url);
  const ci = ciStateForSha(sha);
  if (ci !== "pass") { console.log(`Head ${sha.slice(0, 9)} of ${url} is not green (${ci}). No merge.`); return ci === "pending" ? "pending" : "red"; }
  const merge = gh(["pr", "merge", url, "--squash", "--match-head-commit", sha]);
  if (merge.status !== 0 && prState(url) !== "MERGED") {
    const reason = `${merge.stderr}`.trim().slice(0, 300);
    console.log(`Merge of ${url} failed: ${reason}`);
    const key = `merge_failed:${url}`;
    if (!notified()[key]) {
      gh(["issue", "comment", String(issue.number), "--body",
        `Sandcastle: CI is green but the squash merge of ${url} failed: ${reason}. The loop skips this issue until a human looks at it.`]);
      await post("ci_failed", { issue: issue.number, pr: url });
      markNotified(key);
    }
    return "red";
  }
  finishedIssues.add(issue.number);
  gh(["api", "-X", "DELETE", `repos/{owner}/{repo}/git/refs/heads/${branch}`]);
  run("git", ["branch", "-D", branch]);
  await ensureIssueClosed(issue.number, url);
  console.log(`PR ${url} is green and merged.`);
  return "merged";
}

async function resumeOpenPr(issue: Issue, existing: Pr): Promise<string> {
  current.pr = existing.url;
  const s = ciState(existing.url);
  if (s === "pass") return mergeGreen(issue, existing.url, existing.headRefName);
  if (notified()[`ci_failed:${existing.url}`]) return "red";
  console.log(`Resume the open PR ${existing.url} (CI: ${s}).`);
  prepareBranch(existing.headRefName);
  const ok = await driveCi(issue, existing.headRefName, existing.url);
  if (ok) return mergeGreen(issue, existing.url, existing.headRefName);
  return ciState(existing.url) === "pending" ? "pending" : "red";
}

function closeEmptyPr(pr: Pr) {
  console.log(`PR ${pr.url} changes 0 files. Close it. It is not work done.`);
  gh(["pr", "close", pr.url, "--delete-branch", "--comment", "Sandcastle: this PR changes 0 files. The loop closed it and does not count it as work done."]);
}

async function finishWithoutCommits(issue: Issue, branch: string): Promise<string> {
  if (isAlreadyDone(issue.number)) {
    finishedIssues.add(issue.number);
    await ensureIssueClosed(issue.number);
    run("git", ["push", "origin", "--delete", branch]);
    run("git", ["branch", "-D", branch]);
    console.log(`Issue #${issue.number} is already done (no new commits). Do not post ci_failed.`);
    return "merged";
  }
  run("git", ["push", "-f", "origin", branch]);
  gh(["issue", "comment", String(issue.number), "--body",
    `Sandcastle: the local checks failed after ${MAX_FIX_ATTEMPTS} fix attempts, or the agent made no change. Branch: \`${branch}\`. The loop skips this issue.`]);
  await post("ci_failed", { issue: issue.number });
  return "stuck";
}

// Returns "merged" | "red" | "pending" | "stuck"
async function work(issue: Issue): Promise<string> {
  current = { issue: issue.number };
  author = agentLabel(CHAIN[0]);
  reviewer = `Claude Code (${REVIEW_CLAUDE_MODEL})`;
  if (isAlreadyDone(issue.number)) {
    finishedIssues.add(issue.number);
    await ensureIssueClosed(issue.number);
    console.log(`Issue #${issue.number} is already done. Skip.`);
    return "merged";
  }
  const existing = openPrFor(issue.number);
  if (existing && prChangedFiles(existing.url) === 0) closeEmptyPr(existing);
  else if (existing) return resumeOpenPr(issue, existing);

  console.log(`\n=== Issue #${issue.number}: ${issue.title} ===\n`);
  const branch = `sandcastle/issue-${issue.number}-${Date.now()}`;
  const passed = await implement(issue, branch);
  if (!passed || branchChangedFiles(branch) === 0) return finishWithoutCommits(issue, branch);
  sh("git", ["push", "-f", "origin", branch]);
  const commits = sh("git", ["log", "--reverse", "--format=%B", `main..${branch}`]);
  const url = sh("gh", ["pr", "create", "--base", "main", "--head", branch, "--title", issue.title, "--body",
    `This PR implements #${issue.number}.\n\n${commits}\n\nAuthor: ${author}. Independent review: ${reviewer}.\nLocal checks pass in the Sandcastle image (no Xtensa toolchain; firmware builds in CI only, PRD D7).\n\nMerge rule: the loop squash-merges this PR when all required CI checks are green on the exact head SHA.\n\nCloses #${issue.number}`]);
  current.pr = url;
  console.log(`PR: ${url}`);
  await post("pr_opened", { issue: issue.number, pr: url });
  const ok = await driveCi(issue, branch, url);
  if (ok) return mergeGreen(issue, url, branch);
  return ciState(url) === "pending" ? "pending" : "red";
}

// ---------- Claude limit: pause, then retry the same issue ----------

function saveLimit(resumeAt: Date, reason: string) {
  writeFileSync(LIMIT_FILE, JSON.stringify({ resume_at: resumeAt.toISOString(), seen_at: new Date().toISOString(), reason: redact(reason, SECRETS).slice(0, 300) }, null, 2));
}

function storedResume(): Date | undefined {
  try {
    const at = new Date(JSON.parse(readFileSync(LIMIT_FILE, "utf8")).resume_at);
    return at.getTime() > Date.now() ? at : undefined;
  } catch { return undefined; }
}

async function pauseUntil(resumeAt: Date, reason: string) {
  setState("limit_wait", { resume_at: resumeAt.toISOString(), resume_at_warsaw: formatWarsaw(resumeAt), reason: reason.slice(0, 200) });
  console.log(`Claude limit. Planned resume: ${formatWarsaw(resumeAt)}. The same issue is retried then.`);
  while (Date.now() < resumeAt.getTime()) await sleep(Math.min(MIN, resumeAt.getTime() - Date.now()));
  try { unlinkSync(LIMIT_FILE); } catch { /* none */ }
}

async function handleLimit(e: LimitError) {
  // giveUp stores the planned resume time (the known Claude reset) in the error text.
  const stored = e.message.match(/resume_at=(\S+)/)?.[1];
  const reset = parseResetTime(e.message);
  const resumeAt = stored ? new Date(stored) : reset ? new Date(reset.getTime() + LIMIT_MARGIN_MS) : new Date(Date.now() + LIMIT_FALLBACK_MS);
  saveLimit(resumeAt, e.message);
  await pauseUntil(resumeAt, e.message);
}

// ---------- guards and main ----------

function guards() {
  if ((process.env.LOOP_WORKERS ?? "1") !== "1") throw new Error(`LOOP_WORKERS must be 1 (got ${process.env.LOOP_WORKERS}).`);
  if (REVIEW_CLAUDE_MODEL === CLAUDE_MODEL) throw new Error("The reviewer model must differ from the author model.");
  mkdirSync(STATE_DIR, { recursive: true });
  mkdirSync(LOG_DIR, { recursive: true });
}

function lowDisk(): boolean {
  const s = statfsSync(".");
  return s.bavail * s.bsize < MIN_FREE_BYTES;
}

// One watchdog tick: progress from agent logs, log redaction, stall detection, status file.
function tick() {
  syncLogProgress();
  if (PHASE_IS_WAITING.has(state)) markProgress();
  const since = lastRedactMs;
  lastRedactMs = Date.now();
  try { redactFolder(LOG_DIR, SECRETS, since - 1_000); } catch { /* logs may rotate */ }
  writeStatus(stateExtra);
  if (watch.stalled(state)) {
    console.error(`Stall: no progress for ${Math.round(watch.idleMs() / MIN)} min in state ${state}. Stop the process tree.`);
    void post("loop_crashed", current).finally(() => shutdown("stalled", 1));
  }
}
const PHASE_IS_WAITING = new Set(["waiting", "limit_wait", "done"]);

async function runIssues(open: Issue[], skip: Set<number>, ready: Issue[]): Promise<boolean> {
  for (const issue of ready) {
    let result: string;
    try {
      result = await work(issue);
    } catch (e) {
      if (e instanceof LimitError) { await handleLimit(e); return true; }
      throw e;
    }
    console.log(`Issue #${issue.number}: ${result}.`);
    if (result === "stuck" || result === "red") { skip.add(issue.number); markLoopFailed(issue.number); }
    // Pending waits for CI: look at the next ready issue. After a merge, start again from main.
    if (result !== "pending") return true;
  }
  return false;
}

async function main() {
  guards();
  setState("starting");
  setInterval(tick, 30_000).unref();
  const resume = storedResume();
  if (resume) await pauseUntil(resume, "stored Claude limit");
  const skip = new Set<number>();
  let idlePosted = false;
  let worked = 0;

  while (true) {
    try {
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
      if (shouldStopForCap(worked, MAX_ITERATIONS, ready.length)) { setState("done", { reason: "MAX_ITERATIONS" }); return; }
      if (ready.length && lowDisk()) {
        setState("waiting", { reason: `less than ${MIN_FREE_BYTES / 1024 ** 3} GB free on the disk` });
      } else if (await runIssues(open, skip, ready)) {
        worked++;
        idlePosted = false;
        continue;
      } else {
        current = {};
        setState("waiting", { reason: "no issue to work on: blocked by an open issue, waiting for CI, or skipped", open: open.length });
      }
      if (!idlePosted) { await post("loop_idle"); idlePosted = true; }
      await sleep(IDLE_POLL_MS);
    } catch (e) {
      if (!(e instanceof TransientCommandError)) throw e;
      // Do not crash: wait one idle poll, then try the same pass again.
      console.log(`Transient command failure: ${e.message}. Wait ${IDLE_POLL_MS / MIN} min and try again.`);
      setState("waiting", { reason: `transient command failure: ${e.message}`.slice(0, 300) });
      await sleep(IDLE_POLL_MS);
    }
  }
}

process.on("SIGTERM", () => shutdown("stopped", 143));
process.on("SIGINT", () => shutdown("stopped", 130));

try {
  await main();
} catch (e) {
  console.error(`Loop crashed: ${e instanceof Error ? e.stack ?? e.message : e}`);
  setState("crashed", { error: `${e}`.slice(0, 300) });
  await post("loop_crashed", current);
  process.exitCode = 1;
}
