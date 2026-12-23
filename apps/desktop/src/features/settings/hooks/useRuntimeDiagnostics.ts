import { useCallback, useEffect, useRef, useState } from "react";
import { useToast } from "../../../app/ToastProvider";
import type {
  AdapterDetectionResult,
  DoctorReport,
  EmergencyStopReport,
  ExternalAdapterKind,
  RemoteRuntimeSummary,
  RemoteRuntimeTestResult,
  RuntimeConfig,
  RuntimeLogEntry,
  RuntimeStatus,
  SandboxConfig,
  SandboxStatusResponse,
  SaveRemoteRuntimeInput,
} from "../../../types";
import {
  deleteRemoteRuntime,
  emergencyStopAll,
  getRuntimeLogs,
  getRuntimeStatus,
  getSandboxStatus,
  isTauriRuntime,
  listRemoteRuntimes,
  openOsSettings,
  restartBridge,
  runAdapterPreflight,
  runSystemDoctor,
  saveRemoteRuntime,
  subscribe,
  testRemoteRuntime,
  updateExternalAdapterConfig,
  updateRuntimeSettings,
  updateSandboxSettings,
} from "../api";

export function useRuntimeDiagnostics() {
  const toast = useToast();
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
  const [sandboxStatus, setSandboxStatus] = useState<SandboxStatusResponse | null>(null);
  const [checkingSandbox, setCheckingSandbox] = useState(false);
  const [remoteServers, setRemoteServers] = useState<RemoteRuntimeSummary[]>([]);
  const [remoteTestResults, setRemoteTestResults] = useState<
    Record<string, RemoteRuntimeTestResult>
  >({});
  const [testingRemoteId, setTestingRemoteId] = useState<string | null>(null);
  const [confirmStop, setConfirmStop] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [stopReport, setStopReport] = useState<EmergencyStopReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const statusRef = useRef<RuntimeStatus | null>(null);
  const sandboxRef = useRef<SandboxStatusResponse | null>(null);
  const runtimeRevRef = useRef(0);
  const runtimeQueueRef = useRef<Promise<void>>(Promise.resolve());
  const sandboxRevRef = useRef(0);
  const sandboxQueueRef = useRef<Promise<void>>(Promise.resolve());

  const refreshStatusAndLogs = useCallback(
    async (filterValue?: string) => {
      if (!inTauri) return;
      try {
        const [st, logList] = await Promise.all([
          getRuntimeStatus(),
          getRuntimeLogs(filterValue ?? logFilter),
        ]);
        if (runtimeRevRef.current === 0) {
          statusRef.current = st;
          setStatus(st);
        } else {
          setStatus((prev) =>
            prev ? { ...st, config: prev.config } : st,
          );
        }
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

  const refreshSandboxAndRemotes = useCallback(async () => {
    if (!inTauri) return;
    setCheckingSandbox(true);
    try {
      const [sb, remotes] = await Promise.all([
        getSandboxStatus(),
        listRemoteRuntimes(),
      ]);
      if (sandboxRevRef.current === 0) {
        sandboxRef.current = sb;
        setSandboxStatus(sb);
      } else {
        setSandboxStatus((prev) =>
          prev ? { ...sb, config: prev.config } : sb,
        );
      }
      setRemoteServers(remotes);
    } catch (e) {
      setError(String(e));
    } finally {
      setCheckingSandbox(false);
    }
  }, [inTauri]);

  useEffect(() => {
    void refreshStatusAndLogs("");
    void checkAdapters();
    void runDoctor();
    void refreshSandboxAndRemotes();
  }, [refreshStatusAndLogs, checkAdapters, runDoctor, refreshSandboxAndRemotes]);

  useEffect(() => {
    if (!inTauri) return;
    return subscribe("runtime:emergency_stopped", (report) => {
      setStopReport(report);
    });
  }, [inTauri]);

  async function handleEmergencyStop() {
    if (!inTauri) return;
    setStopping(true);
    setError(null);
    try {
      const report = await emergencyStopAll();
      setStopReport(report);
      setConfirmStop(false);
      await refreshStatusAndLogs();
    } catch (e) {
      setError(String(e));
    } finally {
      setStopping(false);
    }
  }

  function saveSandboxConfig(next: SandboxConfig) {
    if (!inTauri) return;
    const prev = sandboxRef.current;
    if (prev) {
      const optimistic: SandboxStatusResponse = { ...prev, config: next };
      sandboxRef.current = optimistic;
      setSandboxStatus(optimistic);
    }

    const rev = ++sandboxRevRef.current;
    sandboxQueueRef.current = sandboxQueueRef.current.then(async () => {
      try {
        await updateSandboxSettings(next);
        if (rev === sandboxRevRef.current) {
          toast.success("Sandbox settings saved");
        }
      } catch (e) {
        if (rev === sandboxRevRef.current && prev) {
          sandboxRef.current = prev;
          setSandboxStatus(prev);
        }
        toast.error(String(e));
      }
    });
  }

  async function handleSaveRemoteServer(
    input: SaveRemoteRuntimeInput,
  ): Promise<boolean> {
    if (!inTauri) return false;
    setSaving(true);
    setError(null);
    try {
      await saveRemoteRuntime(input);
      await refreshSandboxAndRemotes();
      return true;
    } catch (e) {
      setError(String(e));
      return false;
    } finally {
      setSaving(false);
    }
  }

  async function handleDeleteRemoteServer(id: string) {
    if (!inTauri) return;
    setError(null);
    try {
      await deleteRemoteRuntime(id);
      setRemoteTestResults((prev) => {
        const next = { ...prev };
        delete next[id];
        return next;
      });
      await refreshSandboxAndRemotes();
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleTestRemoteServer(id: string) {
    if (!inTauri) return;
    setTestingRemoteId(id);
    setError(null);
    try {
      const res = await testRemoteRuntime(id);
      setRemoteTestResults((prev) => ({ ...prev, [id]: res }));
    } catch (e) {
      setError(String(e));
    } finally {
      setTestingRemoteId(null);
    }
  }

  function saveRuntimeConfig(next: RuntimeConfig) {
    if (!inTauri) return;
    const prev = statusRef.current;
    if (prev) {
      const optimistic: RuntimeStatus = { ...prev, config: next };
      statusRef.current = optimistic;
      setStatus(optimistic);
    }

    const rev = ++runtimeRevRef.current;
    runtimeQueueRef.current = runtimeQueueRef.current.then(async () => {
      try {
        await updateRuntimeSettings(next);
        if (rev === runtimeRevRef.current) {
          toast.success("Runtime settings saved");
        }
      } catch (e) {
        if (rev === runtimeRevRef.current && prev) {
          statusRef.current = prev;
          setStatus(prev);
        }
        toast.error(String(e));
      }
    });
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
    toast.success("Copied bridge token to clipboard");
    window.setTimeout(() => setCopiedToken(false), 1800);
  }

  async function handleCopyLogs() {
    const text = logs
      .map((l) => `[${l.level}] ${l.target}: ${l.message}`)
      .join("\n");
    await navigator.clipboard?.writeText(text);
    setCopiedLogs(true);
    toast.success("Copied redacted logs to clipboard");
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
    sandboxStatus,
    checkingSandbox,
    remoteServers,
    remoteTestResults,
    testingRemoteId,
    confirmStop,
    setConfirmStop,
    stopping,
    stopReport,
    error,
    refreshStatusAndLogs,
    refreshSandboxAndRemotes,
    saveSandboxConfig,
    handleSaveRemoteServer,
    handleDeleteRemoteServer,
    handleTestRemoteServer,
    checkAdapters,
    runDoctor,
    handleOpenOsSettings,
    saveAdapterOverride,
    saveRuntimeConfig,
    handleRestartBridge,
    handleCopyToken,
    handleCopyLogs,
    handleEmergencyStop,
  };
}
