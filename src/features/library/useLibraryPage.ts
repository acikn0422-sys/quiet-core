import { useEffect, useRef, useState } from "react";
import { isTauri } from "@tauri-apps/api/core";
import { fileOpenMessage } from "../../fileOpen";
import type { Page } from "./queryApi";
import { PageGuard, retryRead } from "./pageState";
export function useLibraryPage<T>(queryKey: string, revision: number, read: (offset: number) => Promise<Page<T>>) {
  const [offset, setOffset] = useState(0);
  const [retry, setRetry] = useState(0);
  const [notice, setNotice] = useState("");
  const [result, setResult] = useState<{ key: string; queryKey: string; offset: number; page?: Page<T>; error?: string } | null>(null);
  const guard = useRef(new PageGuard());
  const lastQuery = useRef(queryKey);
  const lastContext = useRef("");
  const reader = useRef(read); reader.current = read;
  const context = `${queryKey}/${revision}/${retry}`;
  const key = `${context}/${offset}`;
  useEffect(() => {
    let active = true;
    if (lastQuery.current !== queryKey) {
      lastQuery.current = queryKey; guard.current.reset();
      if (offset !== 0) { setOffset(0); return; }
    }
    if (lastContext.current !== context) { lastContext.current = context; guard.current.reset(revision); }
    const token = guard.current.begin();
    if (!isTauri()) { setResult({ key, queryKey, offset, error: "Open Quiet Core in the desktop app to browse your local library." }); return; }
    void retryRead(() => reader.current(offset), () => active).then(page => {
      if (!active) return;
      const decision = guard.current.accept(token, page);
      if (decision === "restart") { setNotice("Library changed. Showing the refreshed first page."); guard.current.reset(); setOffset(0); return; }
      if (decision === "accept") {
        if (offset > 0 && offset >= page.total) { setOffset(Math.max(0, Math.floor((page.total - 1) / 100) * 100)); return; }
        setResult({ key, queryKey, offset, page });
      }
    }).catch(cause => { if (active) setResult({ key, queryKey, offset, error: fileOpenMessage(cause) }); });
    return () => { active = false; guard.current.begin(); };
  }, [context, key, offset, queryKey, revision]);
  const current = result?.key === key ? result : null;
  const retainedPage = !current && result?.queryKey === queryKey && result.offset === offset ? result.page : undefined;
  return { page: current?.page ?? retainedPage, error: current?.error, loading: !current, offset, setOffset, notice, retry: () => setRetry(v => v + 1) };
}
