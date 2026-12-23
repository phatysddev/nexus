import { useCallback, useEffect, useRef, useState } from "react";
import { type BrainIndexStatus, type BrainSearchHit } from "../../../types";
import {
  getBrainIndexStatus,
  reindexBrain,
  searchBrain,
  subscribe,
} from "../api";
import { type MemoryTab } from "../knowledge";

interface UseBrainSearchParams {
  inTauri: boolean;
  search: string;
  tab: MemoryTab;
  onRefreshMemories: () => Promise<void>;
  onError: (msg: string | null) => void;
}

export function useBrainSearch({
  inTauri,
  search,
  tab,
  onRefreshMemories,
  onError,
}: UseBrainSearchParams) {
  const [indexStatus, setIndexStatus] = useState<BrainIndexStatus | null>(null);
  const [reindexing, setReindexing] = useState(false);
  const [searching, setSearching] = useState(false);
  const statusRequest = useRef(0);
  const [indexRevision, setIndexRevision] = useState(0);
  const [searchHits, setSearchHits] = useState<BrainSearchHit[]>([]);

  const refreshIndexStatus = useCallback(async () => {
    if (!inTauri) return;
    const request = ++statusRequest.current;
    try {
      const status = await getBrainIndexStatus();
      if (request === statusRequest.current) setIndexStatus(status);
    } catch {
      // Non-fatal in browser preview or transient startup.
    }
  }, [inTauri]);

  useEffect(() => {
    if (!inTauri) return;
    const unsubscribe = subscribe("brain:index_updated", (report) => {
      statusRequest.current++;
      setIndexStatus(report.status);
      if (report.filesUpdated || report.filesRemoved) setIndexRevision((revision) => revision + 1);
      void onRefreshMemories();
    });
    void onRefreshMemories();
    void refreshIndexStatus();
    return () => {
      statusRequest.current++;
      unsubscribe();
    };
  }, [inTauri, onRefreshMemories, refreshIndexStatus]);

  const previousSearch = useRef<{ query: string; tab: MemoryTab } | undefined>(undefined);
  useEffect(() => {
    const q = search.trim();
    const changed = previousSearch.current?.query !== q || previousSearch.current?.tab !== tab;
    previousSearch.current = { query: q, tab };
    if (!q || !inTauri) {
      setSearchHits([]);
      setSearching(false);
      return;
    }

    let cancelled = false;
    if (changed) setSearching(true);
    const timer = window.setTimeout(() => {
      const scopes = tab === "all" ? null : [tab];
      void searchBrain({ query: q, scopes })
        .then((hits) => {
          if (!cancelled) {
            setSearchHits(hits);
            onError(null);
          }
        })
        .catch((err) => {
          if (!cancelled) {
            setSearchHits([]);
            onError(String(err));
          }
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, changed ? 220 : 0);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [inTauri, indexRevision, onError, search, tab]);

  async function handleReindex() {
    if (!inTauri) {
      onError("Re-indexing requires the Tauri desktop runtime.");
      return;
    }
    onError(null);
    setReindexing(true);
    try {
      const report = await reindexBrain();
      setIndexStatus(report.status);
      await onRefreshMemories();
    } catch (e) {
      onError(String(e));
    } finally {
      setReindexing(false);
    }
  }

  return {
    indexStatus,
    reindexing,
    searching,
    searchHits,
    refreshIndexStatus,
    handleReindex,
  };
}
