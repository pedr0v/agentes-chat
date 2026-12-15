import type { IconName } from "@agenteschat/ui";
import type { i18n as I18n } from "i18next";
import { fileSaver } from "@/components/artifacts/fileSaver";
import { desktopPlatform, thisMac } from "./desktop";
import type { ToastAction, ToastText } from "./toast";

/**
 * Saying a download (ADR 0036's desktop bridge): in a browser, a toast that it started, with the file's name (the
 * browser alone knows where it goes). In the desktop app, once the file is saved, "Saved in Downloads" with its name,
 * Open (the file in its app) and Show in Finder (Explorer, the folder on Linux), as the app tells the page
 * (`window.__agentesDownloaded`, apps/desktop downloads.rs). The page gets a number for each file, never its path.
 * Apps from before keep their system notification and the page says nothing.
 */

/**
 * A file the desktop app saved: its number there, its name, its folder's name ("Downloads") and whether Open may
 * launch it (never a program, a script or an installer: apps/desktop download_kinds.rs).
 */
export interface DesktopDownload {
  id: number;
  name: string;
  folder: string;
  open: boolean;
}

interface Toasts {
  show: (
    text: ToastText,
    tone?: "success" | "info" | "warning" | "error" | "neutral",
    action?: ToastAction | ToastAction[],
    detail?: string,
    icon?: IconName,
  ) => void;
}

/** What the app says, checked: anything else is no download. */
export function downloadOf(value: unknown): DesktopDownload | null {
  if (!value || typeof value !== "object") return null;
  const { id, name, folder, open } = value as Record<string, unknown>;
  if (typeof id !== "number" || !Number.isSafeInteger(id) || id <= 0) return null;
  if (typeof name !== "string" || !name) return null;
  return { id, name, folder: typeof folder === "string" ? folder : "", open: open === true };
}

/** Starts saying downloads here, in the page's language at the time of each. */
export function sayDownloads(i18n: Pick<I18n, "t">, toasts: Toasts) {
  const platform = desktopPlatform();
  if (!platform) {
    fileSaver.started = (name) => toasts.show(i18n.t("downloads.started"), "success", undefined, name, "download");
    return;
  }
  const act = (asked: Promise<unknown>) => {
    asked.catch(() => toasts.show(i18n.t("downloads.gone"), "error"));
  };
  (window as { __agentesDownloaded?: (value: unknown) => void }).__agentesDownloaded = (value) => {
    const d = downloadOf(value);
    if (!d) return;
    toasts.show(
      d.folder ? i18n.t("downloads.savedIn", { folder: d.folder }) : i18n.t("downloads.saved"),
      "success",
      [
        // A program, a script or an installer only shows in its folder: the person opens it there.
        ...(d.open ? [{ label: i18n.t("downloads.open"), run: () => act(thisMac.openDownload(d.id)) }] : []),
        { label: i18n.t(`downloads.reveal.${platform}`), run: () => act(thisMac.revealDownload(d.id)) },
      ],
      d.name,
      "download",
    );
  };
  // The app shows the toast only once the page says it does: until then, and in apps from before, its notification.
  void thisMac.showDownloads().catch(() => {});
}
