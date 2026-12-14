import type { Page } from "./queryApi";
// A page belongs to exactly one query generation and one SQLite revision.
export class PageGuard {
  private generation = 0;
  private revision: number | null = null;
  reset(revision: number | null = null) { this.revision = revision; return ++this.generation; }
  begin() { return ++this.generation; }
  accept<T>(token: number, page: Page<T>): "stale" | "restart" | "accept" {
    if (token !== this.generation) return "stale";
    if (page.apiVersion !== 1) throw new Error("Unsupported Library API version. Restart the app.");
    if (page.offset > 0 && this.revision !== page.libraryRevision) return "restart";
    this.revision = page.libraryRevision;
    return "accept";
  }
}
export const dateAddedLabel = (epochMs: number) => new Date(epochMs).toLocaleString();
export async function retryRead<T>(read: () => Promise<T>, active: () => boolean = () => true): Promise<T> {
  for (let attempt = 0; ; attempt++) {
    if (!active()) throw new Error("Query superseded");
    try { return await read(); }
    catch (cause) {
      if ((cause as { code?: string })?.code !== "library_query_busy" || attempt >= 3) throw cause;
      await new Promise(resolve => setTimeout(resolve, 80 * (attempt + 1)));
    }
  }
}

// Library API v1 is Unix milliseconds. Never infer seconds from magnitude.
export function validAddedDate(epochMs: number): Date | null {
  if (!Number.isFinite(epochMs)) return null;
  const date = new Date(epochMs);
  return Number.isNaN(date.getTime()) ? null : date;
}
export function recentMonth(epochMs: number, timeZone?: string) {
  const date = validAddedDate(epochMs);
  if (!date) return { key: "unknown", label: "Unknown date" };
  const parts = new Intl.DateTimeFormat("en", { year: "numeric", month: "2-digit", timeZone }).formatToParts(date);
  return { key: `${parts.find(p => p.type === "year")?.value}-${parts.find(p => p.type === "month")?.value}`, label: new Intl.DateTimeFormat(undefined, { year: "numeric", month: "long", timeZone }).format(date) };
}
