import { useCallback, useEffect, useState } from "react";
import type {
  AdapterDetectionResult,
  DoctorReport,
  ExternalAdapterKind,
  RuntimeConfig,
  RuntimeLogEntry,
  RuntimeStatus,
} from "../../../types";
import {
  getRuntimeLogs,
  getRuntimeStatus,
  isTauriRuntime,
  openOsSettings,
  restartBridge,
  runAdapterPreflight,
  runSystemDoctor,
  updateExternalAdapterConfig,
  updateRuntimeSettings,
} from "../api";

export function useRuntimeDiagnostics() {
  const inTauri = isTauriRuntime();
  const [status, setStatus] = useState<RuntimeStatus | null>(null);
  const [logs, setLogs] = useState<RuntimeLogEntry[]>([]);
  const [logFilter, setLogFilter] = useState("");
  const [adapterHealth, setAdapterHealth] = useState<AdapterDetectionResult[]>(
    [],
  );
  const [checkingAdapters, setCheckingAdapters] = useState(false);
  const [doctorReport, setDoctorReport] = useState<DoctorReport | null>(null);
  const [runningDoctor, setRunningDoctor] = useState(false);
  const [savingAdapter, setSavingAdapter] =
    useState<ExternalAdapterKind | null>(null);
  const [saving, setSaving] = useState(false);
  const [restarting, setRestarting] = useState(false);
  const [copiedToken, setCopiedToken] = useState(false);
  const [copiedLogs, setCopiedLogs] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refreshStatusAndLogs = useCallback(
    async (filterValue?: string) => {
      if (!inTauri) return;
      try {
        const [st, logList] = await Promise.all([
          getRuntimeStatus(),
          getRuntimeLogs(filterValue ?? logFilter),
        ]);
        setStatus(st);
        setLogs(logList);
      } catch (e) {
        setError(String(e));
      }
    },
    [inTauri, logFilter],
  );

  const checkAdapters = useCallback(async () => {
    if (!inTauri) return;
    setCheckingAdapters(true);
    try {
      const results = await runAdapterPreflight();
      setAdapterHealth(results);
    } catch (e) {
      setError(String(e));
    } finally {
      setCheckingAdapters(false);
    }
  }, [inTauri]);

  async function saveAdapterOverride(params: {
    adapter: ExternalAdapterKind;
    executablePath: string;
    extraArgsText: string;
    gracefulShutdownSecs?: number;
  }) {
    if (!inTauri) return;
    setSavingAdapter(params.adapter);
    setError(null);
    try {
      const extraArgs = params.extraArgsText
        .split(/\s+/)
        .map((s) => s.trim())
        .filter(Boolean);
      await updateExternalAdapterConfig({
        adapter: params.adapter,
        executablePath: params.executablePath.trim() || null,
        extraArgs,
        gracefulShutdownSecs: params.gracefulShutdownSecs ?? null,
      });
      await checkAdapters();
    } catch (e) {
      setError(String(e));
    } finally {
      setSavingAdapter(null);
    }
  }

  const runDoctor = useCallback(async () => {
    if (!inTauri) return;
    setRunningDoctor(true);
    try {
      setDoctorReport(await runSystemDoctor());
    } catch (e) {
      setError(String(e));
    } finally {
      setRunningDoctor(false);
    }
  }, [inTauri]);

  async function handleOpenOsSettings(target: string) {
    if (!inTauri) return;
    try {
      await openOsSettings(target);
    } catch (e) {
      setError(String(e));
    }
  }

  useEffect(() => {
    void refreshStatusAndLogs("");
    void checkAdapters();
    void runDoctor();
  }, [refreshStatusAndLogs, checkAdapters, runDoctor]);

  async function saveRuntimeConfig(next: RuntimeConfig) {
    if (!inTauri) return;
    setSaving(true);
    setError(null);
    try {
      await updateRuntimeSettings(next);
      await refreshStatusAndLogs();
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  }

  async function handleRestartBridge() {
    if (!inTauri) return;
    setRestarting(true);
    setError(null);
    try {
      const next = await restartBridge();
      setStatus(next);
      await refreshStatusAndLogs();
    } catch (e) {
      setError(String(e));
    } finally {
      setRestarting(false);
    }
  }

  async function handleCopyToken() {
    if (!status?.bridgeToken) return;
    await navigator.clipboard?.writeText(status.bridgeToken);
    setCopiedToken(true);
    window.setTimeout(() => setCopiedToken(false), 1800);
  }

  async function handleCopyLogs() {
    const text = logs
      .map((l) => `[${l.level}] ${l.target}: ${l.message}`)
      .join("\n");
    await navigator.clipboard?.writeText(text);
    setCopiedLogs(true);
    window.setTimeout(() => setCopiedLogs(false), 1800);
  }

  return {
    inTauri,
    status,
    logs,
    logFilter,
    setLogFilter,
    adapterHealth,
    checkingAdapters,
    doctorReport,
    runningDoctor,
    savingAdapter,
    saving,
    restarting,
    copiedToken,
    copiedLogs,
    error,
    refreshStatusAndLogs,
    checkAdapters,
    runDoctor,
    handleOpenOsSettings,
    saveAdapterOverride,
    saveRuntimeConfig,
    handleRestartBridge,
    handleCopyToken,
    handleCopyLogs,
  };
}
