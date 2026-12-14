import type { Meta, StoryObj } from "@storybook/react-vite";
import { within } from "storybook/test";
import type { AppServices } from "@/app/providers";
import { fileSaver } from "@/components/artifacts/fileSaver";
import { sayDownloads } from "@/lib/downloads";
import { ENG_ID, ORG_ID, screen } from "../app";

// A download said in a toast: in the desktop app once the file is saved ("Saved in Downloads", Open, Show in Finder,
// named for each system), in a browser when it starts (the browser alone knows where it goes).
const meta = {
  title: "Desktop/Web app/Downloads",
  tags: ["fixed-size"],
  parameters: { covers: { files: ["lib/downloads.ts"] } },
} satisfies Meta;
export default meta;

const CHANNEL = `/org/${ORG_ID}/c/${ENG_ID}`;
const FILE = "q4-report.pdf";

type Loaded = { loaded: Record<string, unknown> };
const servicesOf = (context: Loaded) => (context.loaded.app as { services: AppServices }).services;

/** The app saved a file: the page says where, as `window.__agentesDownloaded` hands it over (downloads.rs). */
function saved(context: Loaded, name = FILE, open = true) {
  const { i18n, toasts } = servicesOf(context);
  sayDownloads(i18n, toasts);
  (window as { __agentesDownloaded?: (value: unknown) => void }).__agentesDownloaded?.({
    id: 1,
    name,
    folder: "Downloads",
    open,
  });
}

/** On a Mac: Open and Show in Finder. */
export const SavedOnMac: StoryObj = screen(CHANNEL, {
  desktop: {},
  play: async (context) => {
    saved(context);
    await within(document.body).findByText(FILE, {}, { timeout: 5000 });
  },
});
SavedOnMac.name = "Saved, on a Mac";

/** On Windows: Show in Explorer. */
export const SavedOnWindows: StoryObj = screen(CHANNEL, {
  desktop: { platform: "windows" },
  play: async (context) => {
    saved(context);
    await within(document.body).findByText(FILE, {}, { timeout: 5000 });
  },
});
SavedOnWindows.name = "Saved, on Windows";

/** A program, a script or an installer: Show in Finder only, never Open (apps/desktop download_kinds.rs). */
export const SavedProgram: StoryObj = screen(CHANNEL, {
  desktop: {},
  play: async (context) => {
    saved(context, "setup.command", false);
    await within(document.body).findByText("setup.command", {}, { timeout: 5000 });
  },
});
SavedProgram.name = "Saved program, Show in Finder only";

/** In a browser: that it started, with the file's name. */
export const StartedInBrowser: StoryObj = screen(CHANNEL, {
  play: async (context) => {
    const { i18n, toasts } = servicesOf(context);
    sayDownloads(i18n, toasts);
    fileSaver.started?.(FILE);
    await within(document.body).findByText(FILE, {}, { timeout: 5000 });
  },
});
StartedInBrowser.name = "Started, in a browser";
