import type { SummaryMetric } from "../chat";
import "./agentOutput.css";
import { sanitizeDisplayText } from "./structuredOutputUtils";
import { redactSecrets } from "../../../lib/redact";

export function StructuredSummaryStrip({
  metrics,
  label = "Summary metrics",
}: {
  metrics?: SummaryMetric[] | null;
  label?: string;
}) {
  if (!metrics?.length) return null;

  const normalized = metrics.flatMap((metric) => {
    const metricLabel = sanitizeDisplayText(metric.label ?? "");
    const metricValue = sanitizeDisplayText(metric.value ?? "");
    if (!metricLabel || !metricValue) return [];
    return [{
      label: metricLabel,
      value: metricValue,
      unit: metric.unit ? sanitizeDisplayText(metric.unit) || undefined : undefined,
      title: metric.title ? redactSecrets(metric.title.trim()) || undefined : undefined,
    }];
  });

  if (normalized.length === 0) return null;

  return (
    <dl
      aria-label={label}
      className="structured-summary-strip my-3.5 flex flex-wrap items-center gap-x-5 gap-y-2.5 border-y border-[var(--border-subtle)] py-2.5 sm:gap-x-0"
    >
      {normalized.map((metric, idx) => (
        <div
          key={`${metric.label}-${idx}`}
          title={metric.title}
          className="flex min-w-0 flex-col sm:mr-5 sm:border-r sm:border-[var(--border-subtle)] sm:pr-5 sm:last:mr-0 sm:last:border-r-0 sm:last:pr-0"
        >
          <dt className="text-[0.6875rem] tracking-[0.02em] text-[var(--text-muted)]">
            {metric.label}
          </dt>
          <dd className="mt-0.5 flex items-baseline gap-1 font-mono text-[0.9375rem] font-semibold tabular-nums text-[var(--text-primary)]">
            <span>{metric.value}</span>
            {metric.unit && (
              <span className="font-sans text-[0.75rem] font-normal text-[var(--text-muted)]">
                {metric.unit}
              </span>
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}
