import { useCallback, useEffect, useState } from "react";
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
  const [searchHits, setSearchHits] = useState<BrainSearchHit[]>([]);

  const refreshIndexStatus = useCallback(async () => {
    if (!inTauri) return;
    try {
      setIndexStatus(await getBrainIndexStatus());
    } catch {
      // Non-fatal in browser preview or transient startup.
    }
  }, [inTauri]);

  useEffect(() => {
    void refreshIndexStatus();
    if (!inTauri) return;
    return subscribe("brain:index_updated", (report) => {
      setIndexStatus(report.status);
      void onRefreshMemories();
    });
  }, [inTauri, onRefreshMemories, refreshIndexStatus]);

  useEffect(() => {
    const q = search.trim();
    if (!q || !inTauri) {
      setSearchHits([]);
      setSearching(false);
      return;
    }

    let cancelled = false;
    setSearching(true);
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
    }, 220);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [inTauri, onError, search, tab]);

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
