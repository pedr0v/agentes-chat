/**
 * The computer brains' accounts on one organization home (ADR 0041): which ones there are and the
 * "Adicionar conta" sign-in. The runner starts the CLI's own sign-in, which opens this computer's
 * browser and finishes by itself; the app only polls `account.status` until it is done.
 *
 * Pure TypeScript (no React, no DOM): the request function and the timers are injected, so tests use it.
 */
import type { AccountKind, RunnerAccountInfo } from "@agenteschat/adapters/machine-protocol";
import type { ControlReplies, ControlRequest } from "@agenteschat/adapters/runner-control";
import { type ClientErrorCode, ControlError, DEFAULT_TIMEOUT_MS, SLOW } from "./client";

export type AccountsRequest = <R extends ControlRequest>(req: R) => Promise<ControlReplies[R["type"]]>;

/** How often the app asks where a sign-in is. */
export const ACCOUNT_POLL_MS = 2_000;

/** A runner from before accounts answers `bad_request` to the new requests: the cards stay hidden. */
export const isUnsupported = (err: unknown) => err instanceof ControlError && err.code === "bad_request";

/** The accounts of one CLI, the signed-in ones first, then by email. */
export function accountsOf(list: readonly RunnerAccountInfo[], kind: AccountKind): RunnerAccountInfo[] {
  return list
    .filter((a) => a.kind === kind)
    .sort(
      (a, b) =>
        Number(b.loggedIn) - Number(a.loggedIn) ||
        (a.email ?? "￿").localeCompare(b.email ?? "￿") ||
        a.id.localeCompare(b.id),
    );
}

/** `max` → `Max`, `team` → `Team`: the plan as a short word (null when the CLI didn't say). */
export function planLabel(plan: string | undefined): string | null {
  const p = plan?.trim();
  if (!p) return null;
  return p.charAt(0).toUpperCase() + p.slice(1);
}

/** A status error that won't get better by asking again: the sign-in is gone or can't be done here. */
const GONE = new Set<ClientErrorCode>(["not_found", "bad_request", "closed"]);

/** Where "Adicionar conta" is, as the dialog shows it. */
export type LoginView =
  | { phase: "starting" }
  | { phase: "waiting"; loginId: string; url: string; userCode?: string }
  | { phase: "done"; account: RunnerAccountInfo | null }
  | { phase: "failed"; reason: "failed" | "expired" | "error" };

export interface AccountLoginOptions {
  request: AccountsRequest;
  kind: AccountKind;
  /** A signed-out account here, signed in to again: the same account (its id, its place in the order, its agents). */
  again?: string;
  onChange: (view: LoginView) => void;
  intervalMs?: number;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
}

export interface AccountLogin {
  /** Stops polling and tells the runner to stop the sign-in (when it is still waiting). */
  cancel(): void;
}

/**
 * Sign-ins again whose cancel may still be on its way, by account id. Signing in again reuses the account's
 * id as the sign-in's, so a newer attempt (React's dev double effect, "Tentar de novo", the dialog reopened)
 * waits for the older one's cancel to land: otherwise it would stop the newer sign-in of the same id.
 */
const settling = new Map<string, Promise<void>>();

/**
 * The longest a sign-in again waits for the older one's cancel (`settling`): a runner that never answers it doesn't
 * keep the account from signing in again until the app reloads. As long as the older begin may still answer plus its
 * cancel's own wait (client.ts), so a slow sign-in closed and opened again still waits for its cancel.
 */
export const SETTLE_MAX_MS = (SLOW["account.begin"] ?? DEFAULT_TIMEOUT_MS) + DEFAULT_TIMEOUT_MS;

/**
 * Starts one sign-in (`again`: to an account already here) and polls it until done, failed or expired. A status request that fails
 * (a slow answer) is asked again on the next tick; the runner expires the sign-in on its own.
 */
export function startAccountLogin(options: AccountLoginOptions): AccountLogin {
  const { request, kind, onChange } = options;
  const interval = options.intervalMs ?? ACCOUNT_POLL_MS;
  const setTimer = options.setTimer ?? ((fn, ms) => setTimeout(fn, ms));
  const clearTimer = options.clearTimer ?? ((h) => clearTimeout(h as ReturnType<typeof setTimeout>));
  let stopped = false;
  let finished = false;
  let loginId: string | null = null;
  let timer: unknown = null;

  const finish = (view: LoginView) => {
    if (stopped) return;
    finished = true;
    onChange(view);
  };

  const poll = async () => {
    timer = null;
    if (stopped || !loginId) return;
    try {
      const reply = await request({ type: "account.status", loginId });
      if (stopped) return;
      if (reply.state === "done") return finish({ phase: "done", account: reply.account ?? null });
      if (reply.state === "failed" || reply.state === "expired") {
        return finish({ phase: "failed", reason: reply.state });
      }
    } catch (err) {
      if (stopped) return;
      // The sign-in is gone (the runner restarted) or the runner can't do it: no use asking again.
      if (err instanceof ControlError && GONE.has(err.code)) return finish({ phase: "failed", reason: "error" });
    }
    timer = setTimer(() => void poll(), interval);
  };

  // Resolved once this attempt no longer holds its sign-in id on the runner (see `settling`).
  let release: () => void = () => {};
  const released = new Promise<void>((resolve) => {
    release = resolve;
  });
  const stop = (id: string) =>
    void request({ type: "account.cancel", loginId: id })
      .catch(() => {})
      .finally(release);

  onChange({ phase: "starting" });
  const begin = () => request({ type: "account.begin", kind, ...(options.again ? { again: options.again } : {}) });
  const older = options.again ? settling.get(options.again) : undefined;
  const before = older
    ? Promise.race([older, new Promise<void>((resolve) => void setTimer(resolve, SETTLE_MAX_MS))])
    : undefined;
  // Closed while it waited for the older cancel: no begin, so no late cancel of its own to stop a newer sign-in.
  const skipped = () => {
    release();
    return null;
  };
  (before ? before.then(() => (stopped ? skipped() : begin())) : begin())
    .then((reply) => {
      if (!reply) return;
      loginId = reply.loginId;
      if (stopped) {
        // Canceled while the CLI was starting: stop it too.
        stop(reply.loginId);
        return;
      }
      onChange({
        phase: "waiting",
        loginId: reply.loginId,
        url: reply.url,
        ...(reply.userCode ? { userCode: reply.userCode } : {}),
      });
      timer = setTimer(() => void poll(), interval);
    })
    .catch(() => {
      release();
      finish({ phase: "failed", reason: "error" });
    });

  return {
    cancel() {
      if (stopped) return;
      stopped = true;
      if (timer !== null) clearTimer(timer);
      timer = null;
      if (loginId && !finished) stop(loginId);
      else if (loginId || finished) release();
      const again = options.again;
      if (again) {
        settling.set(again, released);
        void released.then(() => {
          if (settling.get(again) === released) settling.delete(again);
        });
      }
    },
  };
}
