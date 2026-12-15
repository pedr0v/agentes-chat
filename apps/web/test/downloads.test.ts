import { afterEach, describe, expect, test } from "bun:test";
import { setupDom } from "@agenteschat/ui/testing/dom";

setupDom();

import { fileSaver } from "@/components/artifacts/fileSaver";
import { createI18n } from "@/i18n";
import { downloadOf, sayDownloads } from "@/lib/downloads";
import type { ToastAction } from "@/lib/toast";

/**
 * Saying a download: in a browser, that it started; in the desktop app, where it was saved, with Open and Show in
 * Finder (each system's name), asked of the app by the number it gave the page, never a path.
 */

interface Shown {
  text: unknown;
  tone?: string;
  actions: ToastAction[];
  detail?: string;
  icon?: string;
}

function toasts() {
  const shown: Shown[] = [];
  return {
    shown,
    show: (text: unknown, tone?: string, action?: ToastAction | ToastAction[], detail?: string, icon?: string) => {
      shown.push({ text, tone, actions: action ? [action].flat() : [], detail, icon });
    },
  };
}

type Win = {
  __agentesDesktop?: unknown;
  __TAURI_INTERNALS__?: unknown;
  __agentesDownloaded?: (value: unknown) => void;
};

function inApp(platform: "mac" | "windows" | "linux", refuse = false) {
  const asked: Record<string, unknown>[] = [];
  const w = window as unknown as Win;
  w.__agentesDesktop = { version: "1.0.0", platform, downloads: true };
  w.__TAURI_INTERNALS__ = {
    invoke: (_cmd: string, args: { request: Record<string, unknown> }) => {
      asked.push(args.request);
      return refuse && args.request.kind !== "downloads" ? Promise.reject(new Error("gone")) : Promise.resolve({});
    },
  };
  return asked;
}

const flush = () => new Promise((r) => setTimeout(r, 0));

afterEach(() => {
  const w = window as unknown as Win;
  delete w.__agentesDesktop;
  delete w.__TAURI_INTERNALS__;
  delete w.__agentesDownloaded;
  fileSaver.started = null;
});

describe("downloads", () => {
  test("in a browser a save says it started, with the file's name", () => {
    const t = toasts();
    sayDownloads(createI18n("en"), t);
    fileSaver.save("data:text/plain,hi", "notes.txt");
    expect(t.shown).toEqual([
      { text: "Download started", tone: "success", actions: [], detail: "notes.txt", icon: "download" },
    ]);
  });

  test("in the desktop app the page says it shows downloads, and a saved one reads where, with Open and Show", async () => {
    const asked = inApp("mac");
    const t = toasts();
    sayDownloads(createI18n("pt-BR"), t);
    expect(asked).toEqual([{ kind: "downloads" }]);
    // The browser's own toast isn't said: the app says it once the file is there.
    expect(fileSaver.started).toBeNull();
    (window as unknown as Win).__agentesDownloaded?.({ id: 3, name: "relatorio.pdf", folder: "Downloads", open: true });
    expect(t.shown).toHaveLength(1);
    expect(t.shown[0]?.text).toBe("Salvo em Downloads");
    expect(t.shown[0]?.detail).toBe("relatorio.pdf");
    expect(t.shown[0]?.actions.map((a) => a.label)).toEqual(["Abrir", "Mostrar no Finder"]);
    t.shown[0]?.actions[0]?.run();
    t.shown[0]?.actions[1]?.run();
    expect(asked.slice(1)).toEqual([
      { kind: "openDownload", id: 3 },
      { kind: "revealDownload", id: 3 },
    ]);
  });

  test("each system's name for its file manager", () => {
    for (const [platform, label] of [
      ["windows", "Show in Explorer"],
      ["linux", "Show in folder"],
      ["mac", "Show in Finder"],
    ] as const) {
      inApp(platform);
      const t = toasts();
      sayDownloads(createI18n("en"), t);
      (window as unknown as Win).__agentesDownloaded?.({ id: 1, name: "a.csv", folder: "Downloads", open: true });
      expect(t.shown[0]?.actions.map((a) => a.label)).toEqual(["Open", label]);
    }
  });

  test("a file moved or deleted since says so", async () => {
    inApp("mac", true);
    const t = toasts();
    sayDownloads(createI18n("en"), t);
    (window as unknown as Win).__agentesDownloaded?.({ id: 2, name: "a.csv", folder: "", open: true });
    expect(t.shown[0]?.text).toBe("Saved");
    t.shown[0]?.actions[1]?.run();
    await flush();
    expect(t.shown[1]).toMatchObject({ text: "That file isn't there anymore", tone: "error" });
  });

  test("a program, a script or an installer gets Show in Finder only, never Open", () => {
    const asked = inApp("mac");
    const t = toasts();
    sayDownloads(createI18n("en"), t);
    (window as unknown as Win).__agentesDownloaded?.({
      id: 5,
      name: "setup.command",
      folder: "Downloads",
      open: false,
    });
    expect(t.shown[0]?.actions.map((a) => a.label)).toEqual(["Show in Finder"]);
    t.shown[0]?.actions[0]?.run();
    expect(asked.slice(1)).toEqual([{ kind: "revealDownload", id: 5 }]);
  });

  test("only a number, a name and a folder's name make a download, and Open only when the app says so", () => {
    expect(downloadOf({ id: 4, name: "x.zip", folder: "Downloads", open: true })).toEqual({
      id: 4,
      name: "x.zip",
      folder: "Downloads",
      open: true,
    });
    expect(downloadOf({ id: 4, name: "x.zip" })).toEqual({ id: 4, name: "x.zip", folder: "", open: false });
    expect(downloadOf({ id: 4, name: "x.zip", open: "yes" })?.open).toBe(false);
    for (const bad of [null, "x", { id: "4", name: "x" }, { id: 0, name: "x" }, { id: 1.5, name: "x" }, { id: 1 }])
      expect(downloadOf(bad)).toBeNull();
  });
});
