import { Children, createContext, isValidElement, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, Copy, FileSpreadsheet } from "lucide-react";
import { useToast } from "../../../app/ToastProvider";
import "./agentOutput.css";
import {
  collapseHomePathsInNode, computeTableMeta, extractNodeText,
  serializeTableCsv, serializeTableMarkdown, type ColumnAlign, type TableMeta,
} from "./tableUtils";

interface RowMeta {
  inBody: boolean;
  isSummary: boolean;
  isBeforeSummary: boolean;
}

const DEFAULT_META: TableMeta = { headers: [], rows: [], columns: [], hasSummaryRow: false };
const TableMetaContext = createContext<TableMeta>(DEFAULT_META);
const RowMetaContext = createContext<RowMeta>({ inBody: false, isSummary: false, isBeforeSummary: false });
const CellIndexContext = createContext<number>(0);

const ALIGN_CLASS: Record<ColumnAlign, string> = {
  left: "text-left",
  center: "text-center",
  right: "text-right",
};

const ACTION_BTN =
  "inline-flex h-6 items-center gap-1 rounded-md px-1.5 font-mono text-[0.625rem] transition-colors hover:bg-[var(--surface-recessed)] focus-visible:outline-2 focus-visible:outline-[var(--focus-ring)]";

type MarkdownTableProps = {
  meta: TableMeta;
  caption?: string;
  children: ReactNode;
  headers?: never;
  rows?: never;
};

type StructuredTableProps = {
  headers: string[];
  rows: Array<Array<ReactNode>>;
  rawRows?: string[][];
  alignments?: Array<ColumnAlign | undefined>;
  caption?: string;
  meta?: never;
  children?: never;
};

export type ChatDataTableProps = MarkdownTableProps | StructuredTableProps;

export function ChatTableHead({ children }: { children?: ReactNode }) {
  const rows = Children.toArray(children).filter(isValidElement);
  return (
    <RowMetaContext.Provider value={{ inBody: false, isSummary: false, isBeforeSummary: false }}>
      <thead>{rows}</thead>
    </RowMetaContext.Provider>
  );
}

export function ChatTableBody({ children }: { children?: ReactNode }) {
  const meta = useContext(TableMetaContext);
  const rows = Children.toArray(children).filter(isValidElement);
  return (
    <tbody>
      {rows.map((row, idx) => (
        <RowMetaContext.Provider
          key={row.key ?? idx}
          value={{
            inBody: true,
            isSummary: meta.hasSummaryRow && idx === rows.length - 1,
            isBeforeSummary: meta.hasSummaryRow && idx === rows.length - 2,
          }}
        >
          {row}
        </RowMetaContext.Provider>
      ))}
    </tbody>
  );
}

export function ChatTableRow({ children }: { children?: ReactNode }) {
  const { inBody, isSummary, isBeforeSummary } = useContext(RowMetaContext);
  const cells = Children.toArray(children).filter(isValidElement);
  const rowClass = !inBody
    ? "border-b border-[var(--border-strong)]"
    : isSummary
      ? "border-t border-[var(--border-strong)] font-semibold text-[var(--text-primary)] transition-colors hover:bg-[var(--bg-surface)]/55"
      : `${isBeforeSummary ? "" : "border-b border-[var(--border-subtle)] last:border-b-0"} transition-colors hover:bg-[var(--bg-surface)]/55`;

  return (
    <tr className={rowClass}>
      {cells.map((cell, colIdx) => (
        <CellIndexContext.Provider key={cell.key ?? colIdx} value={colIdx}>
          {cell}
        </CellIndexContext.Provider>
      ))}
    </tr>
  );
}

export function ChatTableHeaderCell({ children }: { children?: ReactNode }) {
  const meta = useContext(TableMetaContext);
  const colIdx = useContext(CellIndexContext);
  const col = meta.columns[colIdx];
  const align = col?.align ?? "left";
  return (
    <th
      scope="col"
      className={`max-w-[24rem] wrap-anywhere px-2.5 py-2 text-[0.6875rem] font-medium uppercase tracking-[0.06em] text-[var(--text-muted)] first:pl-0 last:pr-0 ${ALIGN_CLASS[align]}`}
    >
      {collapseHomePathsInNode(children)}
    </th>
  );
}

export function ChatTableCell({ children }: { children?: ReactNode }) {
  const meta = useContext(TableMetaContext);
  const colIdx = useContext(CellIndexContext);
  const col = meta.columns[colIdx];
  const align = col?.align ?? "left";
  const numericClass = col?.numeric ? "font-mono tabular-nums" : "";
  const widthClass = col?.wide ? "min-w-[140px] max-w-[320px]" : "";

  return (
    <td
      className={`max-w-[24rem] wrap-anywhere px-2.5 py-2.5 align-top text-[var(--text-primary)] first:pl-0 last:pr-0 [&_code]:py-0 [&_code]:text-[0.75rem] ${ALIGN_CLASS[align]} ${numericClass} ${widthClass}`}
    >
      {collapseHomePathsInNode(children)}
    </td>
  );
}

function TableCopyButton({
  active, label, title, text, icon: Icon, onClick,
}: {
  active: boolean; label: string; title: string; text: string; icon: typeof Copy; onClick: () => void;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      title={title}
      onClick={onClick}
      className={`${ACTION_BTN} ${active ? "text-[var(--accent-mint)]" : "text-[var(--text-muted)] hover:text-[var(--text-primary)]"}`}
    >
      {active ? <Check aria-hidden="true" size={12} strokeWidth={1.75} /> : <Icon aria-hidden="true" size={12} strokeWidth={1.75} />}
      <span>{text}</span>
    </button>
  );
}

export function ChatDataTable(props: ChatDataTableProps) {
  const toast = useToast();
  const [copiedKind, setCopiedKind] = useState<"md" | "csv" | null>(null);
  const timerRef = useRef<number | undefined>(undefined);

  const meta = useMemo<TableMeta>(() => {
    if ("meta" in props && props.meta) return props.meta;
    const textRows = props.rawRows ?? props.rows.map((row) => row.map(extractNodeText));
    return computeTableMeta(props.headers, textRows, props.alignments);
  }, [props]);

  useEffect(() => {
    return () => {
      if (timerRef.current !== undefined) window.clearTimeout(timerRef.current);
    };
  }, []);

  async function handleCopy(kind: "md" | "csv") {
    try {
      const payload =
        kind === "md"
          ? serializeTableMarkdown(
              meta.headers,
              meta.rows,
              meta.columns.map((c) => c.align),
            )
          : serializeTableCsv(meta.headers, meta.rows);
      await navigator.clipboard.writeText(payload);
      setCopiedKind(kind);
      if (timerRef.current !== undefined) window.clearTimeout(timerRef.current);
      timerRef.current = window.setTimeout(() => {
        setCopiedKind(null);
        timerRef.current = undefined;
      }, 1500);
      toast.success(kind === "md" ? "Copied table as Markdown" : "Copied table as CSV");
    } catch {
      toast.error(kind === "md" ? "Could not copy Markdown" : "Could not copy CSV");
    }
  }

  return (
    <TableMetaContext.Provider value={meta}>
      <div className="group relative my-4 min-w-0 max-w-full">
        <div
          role="group"
          aria-label="Table copy actions"
          className="absolute -top-2 right-0 z-10 flex items-center gap-0.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-surface)]/90 p-0.5 opacity-0 backdrop-blur-sm transition-opacity group-focus-within:opacity-100 group-hover:opacity-100"
        >
          <TableCopyButton
            active={copiedKind === "md"}
            label={copiedKind === "md" ? "Copied Markdown" : "Copy table as Markdown"}
            title="Copy Markdown"
            text="MD"
            icon={Copy}
            onClick={() => void handleCopy("md")}
          />
          <TableCopyButton
            active={copiedKind === "csv"}
            label={copiedKind === "csv" ? "Copied CSV" : "Copy table as CSV"}
            title="Copy CSV"
            text="CSV"
            icon={FileSpreadsheet}
            onClick={() => void handleCopy("csv")}
          />
          <span role="status" className="sr-only">
            {copiedKind === "md" ? "Copied table as Markdown" : copiedKind === "csv" ? "Copied table as CSV" : ""}
          </span>
        </div>

        <div className="-mx-1 min-w-0 overflow-x-auto px-1">
          <table className="chat-data-table w-full border-collapse text-left text-[0.8125rem] leading-[1.55]">
            {props.caption && <caption className="sr-only">{props.caption}</caption>}
            {"meta" in props && props.meta ? (
              props.children
            ) : (
              <>
                <ChatTableHead>
                  <ChatTableRow>
                    {props.headers.map((header, idx) => (
                      <ChatTableHeaderCell key={idx}>{header}</ChatTableHeaderCell>
                    ))}
                  </ChatTableRow>
                </ChatTableHead>
                <ChatTableBody>
                  {props.rows.map((row, rowIdx) => (
                    <ChatTableRow key={rowIdx}>
                      {props.headers.map((_, colIdx) => (
                        <ChatTableCell key={colIdx}>{row[colIdx] ?? ""}</ChatTableCell>
                      ))}
                    </ChatTableRow>
                  ))}
                </ChatTableBody>
              </>
            )}
          </table>
        </div>
      </div>
    </TableMetaContext.Provider>
  );
}
