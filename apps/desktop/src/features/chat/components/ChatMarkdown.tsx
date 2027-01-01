import { memo } from "react";
import { Check } from "lucide-react";
import Markdown, { type Components } from "react-markdown";
import remarkGfm from "remark-gfm";
import { isTauriRuntime, openExternalUrl } from "../api";
import { ChatCodeBlock } from "./ChatCodeBlock";
import {
  ChatDataTable,
  ChatTableBody,
  ChatTableCell,
  ChatTableHead,
  ChatTableHeaderCell,
  ChatTableRow,
} from "./ChatDataTable";
import { streamingMarkdownBlocks } from "./streamingMarkdown";
import { extractTableFromHast, type HastNode } from "./tableUtils";

const REMARK_PLUGINS = [remarkGfm];

function readHastText(node: HastNode): string {
  if (node.type === "text" && typeof node.value === "string") return node.value;
  if (!Array.isArray(node.children)) return "";
  return node.children.map(readHastText).join("");
}

function extractCodeBlock(preNode?: HastNode): { code: string; language?: string } | null {
  const codeNode = preNode?.children?.find(
    (child) => child.type === "element" && child.tagName === "code",
  );
  if (!codeNode) return null;
  const rawClass = codeNode.properties?.className;
  const classList = Array.isArray(rawClass)
    ? rawClass.join(" ")
    : typeof rawClass === "string"
      ? rawClass
      : "";
  const match = /language-([^\s]+)/.exec(classList);
  return {
    code: readHastText(codeNode).replace(/\n$/, ""),
    language: match?.[1],
  };
}

const MARKDOWN_COMPONENTS: Components = {
  p({ children }) {
    return <p className="min-w-0 wrap-anywhere leading-[1.72] text-inherit">{children}</p>;
  },
  h1({ children }) {
    return (
      <h1 className="mt-5 mb-2 first:mt-0 text-[1.03125rem] font-semibold leading-[1.4] tracking-tight text-[var(--text-primary)]">
        {children}
      </h1>
    );
  },
  h2({ children }) {
    return (
      <h2 className="mt-5 mb-2 first:mt-0 text-[0.9375rem] font-semibold leading-[1.45] tracking-tight text-[var(--text-primary)]">
        {children}
      </h2>
    );
  },
  h3({ children }) {
    return (
      <h3 className="mt-5 mb-2 first:mt-0 text-[0.875rem] font-semibold leading-[1.5] tracking-tight text-[var(--text-primary)]">
        {children}
      </h3>
    );
  },
  h4({ children }) {
    return (
      <h4 className="mt-4 mb-1.5 first:mt-0 text-[0.875rem] font-semibold leading-[1.5] text-[var(--text-primary)]">
        {children}
      </h4>
    );
  },
  h5({ children }) {
    return (
      <h5 className="mt-4 mb-1.5 first:mt-0 text-[0.875rem] font-semibold leading-[1.5] text-[var(--text-primary)]">
        {children}
      </h5>
    );
  },
  h6({ children }) {
    return (
      <h6 className="mt-4 mb-1.5 first:mt-0 text-[0.875rem] font-semibold leading-[1.5] text-[var(--text-primary)]">
        {children}
      </h6>
    );
  },
  ul({ className, children }) {
    const isTaskList = Boolean(className?.includes("contains-task-list"));
    return (
      <ul
        className={
          isTaskList
            ? "list-none space-y-1.5 pl-0 [&_ol]:mt-1.5 [&_ol]:pl-5 [&_ul]:mt-1.5 [&_ul]:pl-5"
            : "list-disc space-y-1.5 pl-5 marker:text-[var(--text-muted)] [&_ol]:mt-1.5 [&_ul]:mt-1.5 [&_ul]:list-[circle]"
        }
      >
        {children}
      </ul>
    );
  },
  ol({ children }) {
    return (
      <ol className="list-decimal space-y-1.5 pl-5 marker:text-[var(--text-muted)] [&_ol]:mt-1.5 [&_ul]:mt-1.5">
        {children}
      </ol>
    );
  },
  li({ className, children }) {
    const isTaskItem = Boolean(className?.includes("task-list-item"));
    return (
      <li
        className={
          isTaskItem
            ? "relative min-w-0 wrap-anywhere pl-6 leading-[1.72] [&>p]:my-0"
            : "min-w-0 wrap-anywhere leading-[1.72] [&>p]:my-0 [&>p+p]:mt-2"
        }
      >
        {children}
      </li>
    );
  },
  input({ type, checked }) {
    if (type !== "checkbox") return null;
    const isChecked = Boolean(checked);
    return (
      <span
        role="checkbox"
        aria-checked={isChecked}
        aria-disabled="true"
        className={`absolute left-0 top-[0.34em] inline-flex h-[15px] w-[15px] items-center justify-center rounded-[4px] border ${
          isChecked
            ? "border-[var(--accent-mint)] bg-[var(--accent-mint-bg)] text-[var(--accent-mint)]"
            : "border-[var(--border-strong)] bg-[var(--surface-recessed)]"
        }`}
      >
        {isChecked && <Check aria-hidden="true" size={11} strokeWidth={1.75} />}
      </span>
    );
  },
  blockquote({ children }) {
    return (
      <blockquote className="my-3.5 space-y-2 border-l-2 border-[var(--border-strong)] py-0.5 pl-3.5 text-[var(--text-secondary)] [&>p]:my-0">
        {children}
      </blockquote>
    );
  },
  pre({ node, children }) {
    const extracted = extractCodeBlock(node as HastNode | undefined);
    if (extracted) {
      return <ChatCodeBlock code={extracted.code} language={extracted.language} />;
    }
    return (
      <pre className="my-3.5 overflow-x-auto rounded-xl border border-[var(--border-subtle)] bg-[var(--surface-recessed)] px-4 py-3.5 font-mono text-[0.78125rem] leading-[1.65] text-[var(--text-secondary)]">
        {children}
      </pre>
    );
  },
  code({ children }) {
    return (
      <code className="mx-[1px] wrap-anywhere rounded-[5px] border border-[var(--border-subtle)] bg-[var(--surface-recessed)] px-1.5 py-[1px] font-mono text-[0.78125rem] text-[var(--text-primary)]">
        {children}
      </code>
    );
  },
  strong({ children }) {
    return <strong className="font-semibold text-[var(--text-primary)]">{children}</strong>;
  },
  em({ children }) {
    return <em className="italic">{children}</em>;
  },
  del({ children }) {
    return <del className="text-[var(--text-muted)] line-through">{children}</del>;
  },
  hr() {
    return <hr className="my-4 border-0 border-t border-[var(--border-subtle)]" />;
  },
  a({ href, children }) {
    if (!href) return <span>{children}</span>;
    return (
      <a
        href={href}
        target="_blank"
        rel="noopener noreferrer"
        onClick={(e) => {
          if (isTauriRuntime() && /^(?:https?:|mailto:)/i.test(href)) {
            e.preventDefault();
            void openExternalUrl(href).catch(() => {});
          }
        }}
        className="wrap-anywhere text-[var(--accent-mint)] underline decoration-[var(--accent-mint)]/45 underline-offset-[3px] transition-colors hover:decoration-[var(--accent-mint)]"
      >
        {children}
      </a>
    );
  },
  table({ node, children }) {
    const meta = extractTableFromHast(node as HastNode | undefined);
    if (meta.headers.length > 100 || meta.headers.length * meta.rows.length > 2000) {
      return <ChatCodeBlock code={[meta.headers, ...meta.rows].map(row => row.join(" | ")).join("\n")} />;
    }
    return <ChatDataTable meta={meta}>{children}</ChatDataTable>;
  },
  thead: ChatTableHead,
  tbody: ChatTableBody,
  tr: ChatTableRow,
  th: ChatTableHeaderCell,
  td: ChatTableCell,
};

const MarkdownBlock = memo(function MarkdownBlock({
  content, plain = false,
}: { content: string; plain?: boolean }) {
  if (!plain && content.length > 8192 && !/^ {0,3}(?:`{3,}|~{3,})/m.test(content)) {
    for (const token of content.matchAll(/\S+/g)) {
      if (token[0].length > 8192) {
        plain = true;
        break;
      }
    }
  }
  if (plain) return <p className="min-w-0 whitespace-pre-wrap wrap-anywhere">{content}</p>;
  return (
    <Markdown remarkPlugins={REMARK_PLUGINS} components={MARKDOWN_COMPONENTS}>
      {content}
    </Markdown>
  );
});

export const ChatMarkdown = memo(function ChatMarkdown({
  content, streaming = false,
}: { content: string; streaming?: boolean }) {
  const blocks = streaming ? streamingMarkdownBlocks(content) : [content];
  return (
    <div className="chat-markdown min-w-0 space-y-3 text-[0.875rem] leading-[1.72] text-[var(--text-primary)] wrap-anywhere">
      {blocks.map((block, index) => (
        <MarkdownBlock key={index} content={block}
          plain={streaming && index === blocks.length - 1 && block.length > 8192} />
      ))}
    </div>
  );
});
