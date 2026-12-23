export interface ParsedPayload {
  rows: string[][];
  excludedSecrets: string[];
  rawArguments: Record<string, unknown> | null;
}

export function parsePayload(raw: string): ParsedPayload {
  try {
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    const rawPreview = parsed.previewRows;
    const rows: string[][] = Array.isArray(rawPreview)
      ? rawPreview.map((item) =>
          Array.isArray(item)
            ? item.map((cell) => String(cell ?? ""))
            : [String(item ?? "")],
        )
      : [];
    const excludedSecrets = Array.isArray(parsed.excludedSecrets)
      ? parsed.excludedSecrets.map((s) => String(s))
      : ["API keys", "OAuth tokens", "auth.json"];
    const rawArguments =
      parsed.arguments && typeof parsed.arguments === "object"
        ? (parsed.arguments as Record<string, unknown>)
        : null;

    if (rows.length === 0 && rawArguments) {
      for (const [k, v] of Object.entries(rawArguments)) {
        rows.push([
          k,
          typeof v === "string" ? v : JSON.stringify(v),
        ]);
      }
    }

    return { rows, excludedSecrets, rawArguments };
  } catch {
    return {
      rows: [],
      excludedSecrets: ["API keys", "OAuth tokens", "auth.json"],
      rawArguments: null,
    };
  }
}
