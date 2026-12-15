/**
 * Saves a URL as a file (an `<a download>` click). Swappable for tests. `started` is told each save's name: in a
 * browser it says the download started (lib/downloads.ts); the desktop app says it once the file is saved, and where.
 */
export const fileSaver = {
  started: null as ((name: string) => void) | null,
  save(url: string, name: string) {
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.rel = "noopener";
    document.body.append(a);
    a.click();
    a.remove();
    fileSaver.started?.(name);
  },
};
