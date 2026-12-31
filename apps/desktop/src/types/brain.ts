export type BrainScope = "personal" | "agents" | "projects";

export type BrainMatchMode = "hybrid" | "vector" | "keyword";

export type EmbeddingProvider =
  | "auto"
  | "ollama"
  | "gemini"
  | "openai"
  | "disabled";

export interface MemoryConfig {
  semanticSearchEnabled: boolean;
  embeddingProvider: EmbeddingProvider;
  embeddingModel?: string | null;
  chunkSizeChars: number;
  chunkOverlapChars: number;
  topK: number;
  minScore: number;
  maxContextTokens: number;
}

export interface MemoryEntry {
  path: string;
  title: string;
  scope: BrainScope;
  content: string;
  updatedAtUnix: number;
}

export interface SaveMemoryInput {
  path?: string;
  scope?: BrainScope;
  filename?: string;
  content: string;
}

export interface BrainSearchHit {
  filePath: string;
  scope: BrainScope;
  heading: string;
  snippet: string;
  score: number;
  matchMode: BrainMatchMode;
}

export type BrainCitation = BrainSearchHit;

export interface SearchBrainInput {
  query: string;
  scopes?: BrainScope[] | null;
  topK?: number | null;
}

export interface BrainIndexStatus {
  indexedFiles: number;
  indexedChunks: number;
  vectorChunks: number;
  semanticSearchEnabled: boolean;
  activeSource: string;
  embeddingProvider: string;
  embeddingModel: string | null;
  embeddingDim: number | null;
  lastSyncedAt: number | null;
  watcherRunning: boolean;
  fallbackReason?: string | null;
}

export interface BrainIndexSyncReport {
  filesScanned: number;
  filesUpdated: number;
  filesSkipped: number;
  filesRemoved: number;
  chunksIndexed: number;
  vectorRebuilt: boolean;
  status: BrainIndexStatus;
}

export interface UpdateMemorySearchSettingsInput {
  semanticSearchEnabled?: boolean;
  embeddingProvider?: EmbeddingProvider;
  embeddingModel?: string | null;
  clearEmbeddingModel?: boolean;
  topK?: number;
  minScore?: number;
  maxContextTokens?: number;
  chunkSizeChars?: number;
  chunkOverlapChars?: number;
}
