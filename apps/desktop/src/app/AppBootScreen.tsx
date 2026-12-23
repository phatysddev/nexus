import { RefreshCw } from "lucide-react";
import { useEffect, useRef } from "react";
import { Button, NexusLogo } from "../components/ui";
import { collapseEmbeddedHomePaths } from "../lib/format";
import { redactSecrets } from "../lib/redact";

export type BootPhase =
  | "preferences"
  | "runtime"
  | "preparing"
  | "ready"
  | "error";

const STATUS_LABELS: Record<Exclude<BootPhase, "error">, string> = {
  preferences: "Loading preferences…",
  runtime: "Starting local runtime…",
  preparing: "Preparing workspace…",
  ready: "Ready",
};

function prefersReducedMotion(): boolean {
  if (typeof document !== "undefined" && document.documentElement.dataset.reduceMotion === "true") {
    return true;
  }
  if (typeof window !== "undefined" && window.matchMedia) {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  }
  return false;
}

interface AppBootScreenProps {
  phase: BootPhase;
  errorDetail: string | null;
  onRetry: () => void;
  onContinue: () => void;
  onExited: () => void;
}

export function AppBootScreen({
  phase,
  errorDetail,
  onRetry,
  onContinue,
  onExited,
}: AppBootScreenProps) {
  const exiting = phase === "ready";
  const exitedRef = useRef(false);

  function finishExit() {
    if (exitedRef.current) return;
    exitedRef.current = true;
    onExited();
  }

  useEffect(() => {
    if (!exiting) {
      exitedRef.current = false;
      return;
    }
    if (prefersReducedMotion()) {
      finishExit();
      return;
    }
    const timer = window.setTimeout(() => finishExit(), 210);
    return () => window.clearTimeout(timer);
  }, [exiting]);

  const safeDetail = errorDetail
    ? collapseEmbeddedHomePaths(redactSecrets(errorDetail.trim()))
    : null;

  return (
    <div
      className={`nexus-boot-screen ${exiting ? "nexus-boot-screen--exiting" : ""}`}
      aria-busy={phase !== "ready" && phase !== "error"}
      onTransitionEnd={(event) => {
        if (exiting && event.target === event.currentTarget && event.propertyName === "opacity") {
          finishExit();
        }
      }}
    >
      <div className="nexus-boot-drag-region" data-tauri-drag-region />

      <NexusLogo size={52} variant="orb" />
      <div className="nexus-boot-wordmark">NEXUS</div>

      {phase === "error" ? (
        <div className="mt-3 flex max-w-sm flex-col items-center text-center">
          <p role="alert" className="text-[13px] font-medium text-primary">
            Could not connect to the local NEXUS runtime.
          </p>
          {safeDetail && (
            <p className="mt-1.5 break-words font-mono text-[11.5px] leading-relaxed text-muted">
              {safeDetail}
            </p>
          )}
          <div className="mt-5 flex items-center gap-2.5">
            <Button variant="primarySmall" onClick={onRetry}>
              <span className="inline-flex items-center gap-1.5">
                <RefreshCw className="h-3.5 w-3.5" strokeWidth={1.75} />
                <span>Retry</span>
              </span>
            </Button>
            <Button variant="secondary" onClick={onContinue}>
              Continue anyway
            </Button>
          </div>
        </div>
      ) : (
        <>
          <div role="status" aria-live="polite" className="nexus-boot-status">
            {STATUS_LABELS[phase]}
          </div>
          <div className="nexus-boot-track" aria-hidden="true">
            <div className="nexus-boot-bar" />
          </div>
        </>
      )}
    </div>
  );
}
