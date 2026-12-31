export type ParsedGoogleCredentials =
  | {
      clientId: string;
      clientSecret: string;
      warning?: string;
    }
  | {
      error: string;
    };

interface RawOAuthSection {
  client_id?: unknown;
  client_secret?: unknown;
}

/**
 * Parses a Google Cloud Console OAuth client JSON file (`client_secret_*.json`)
 * in memory without persisting or logging raw credentials.
 */
export function parseGoogleCredentialsJson(raw: string): ParsedGoogleCredentials {
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { error: "Selected file is not valid JSON." };
  }

  if (!parsed || typeof parsed !== "object") {
    return { error: "Expected a Google OAuth client JSON object." };
  }

  const record = parsed as Record<string, unknown>;
  const installed = record.installed as RawOAuthSection | undefined;
  const web = record.web as RawOAuthSection | undefined;
  const section = installed && typeof installed === "object"
    ? installed
    : web && typeof web === "object"
      ? web
      : (record as RawOAuthSection);

  const clientId = typeof section.client_id === "string" ? section.client_id.trim() : "";
  const clientSecret =
    typeof section.client_secret === "string" ? section.client_secret.trim() : "";

  if (!clientId) {
    return { error: "No `client_id` found. Download a Desktop app OAuth JSON from Google Cloud Console." };
  }

  if (!installed && web) {
    return {
      clientId,
      clientSecret,
      warning:
        "This file is a Web application client. Create a Desktop app OAuth 2.0 Client ID for loopback login to work reliably.",
    };
  }

  return { clientId, clientSecret };
}
