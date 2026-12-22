export type CodeTokenType =
  | "plain"
  | "keyword"
  | "string"
  | "number"
  | "type"
  | "fn"
  | "comment"
  | "punctuation";

export interface CodeToken {
  type: CodeTokenType;
  value: string;
}

export type Family = "rust" | "js" | "json" | "sh" | "py" | "sql" | "css" | "kv" | "md";

export const FAMILY_MAP: Record<string, Family> = {
  rust: "rust", rs: "rust",
  ts: "js", tsx: "js", typescript: "js", js: "js", jsx: "js", javascript: "js", mjs: "js", cjs: "js",
  json: "json", jsonc: "json",
  bash: "sh", sh: "sh", shell: "sh", zsh: "sh",
  python: "py", py: "py",
  sql: "sql",
  css: "css",
  yaml: "kv", yml: "kv", toml: "kv",
  markdown: "md", md: "md",
};

export const KEYWORDS: Record<string, Set<string>> = {
  rust: new Set(["as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while"]),
  js: new Set(["as", "async", "await", "break", "case", "catch", "class", "const", "continue", "default", "delete", "do", "else", "enum", "export", "extends", "false", "finally", "for", "from", "function", "if", "implements", "import", "in", "instanceof", "interface", "let", "new", "null", "of", "private", "protected", "public", "readonly", "return", "static", "super", "switch", "this", "throw", "true", "try", "type", "typeof", "undefined", "var", "void", "while", "yield"]),
  json: new Set(["true", "false", "null"]),
  sh: new Set(["if", "then", "else", "elif", "fi", "for", "while", "do", "done", "case", "esac", "in", "function", "return", "export", "local", "echo", "cd", "ls", "cat", "grep", "git", "cargo", "pnpm", "npm", "node", "curl", "mkdir", "rm", "cp", "mv", "chmod", "sudo", "exit"]),
  py: new Set(["False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while", "with", "yield"]),
  sql: new Set(["select", "from", "where", "insert", "into", "values", "update", "set", "delete", "create", "table", "index", "alter", "drop", "join", "left", "right", "inner", "outer", "on", "group", "by", "order", "asc", "desc", "limit", "offset", "as", "and", "or", "not", "null", "is", "in", "like", "distinct", "having", "union", "all", "primary", "key", "foreign", "references", "default", "unique", "exists", "case", "when", "then", "else", "end", "with", "begin", "commit", "rollback", "true", "false"]),
  kv: new Set(["true", "false", "null", "yes", "no", "on", "off"]),
};

export const BUILTIN_TYPES: Record<string, Set<string>> = {
  rust: new Set(["bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64", "u128", "usize", "f32", "f64", "String", "Vec", "Option", "Result", "Box", "Arc", "Rc", "Mutex", "HashMap", "BTreeMap", "Path", "PathBuf"]),
  js: new Set(["string", "number", "boolean", "bigint", "symbol", "unknown", "never", "any", "object", "void", "Promise", "Array", "Record", "Map", "Set", "Error", "Date", "RegExp"]),
  py: new Set(["int", "float", "str", "bool", "bytes", "list", "dict", "set", "tuple", "object", "Any", "Optional", "List", "Dict", "Set", "Tuple", "Union", "Callable"]),
  sql: new Set(["integer", "int", "bigint", "smallint", "text", "varchar", "char", "boolean", "bool", "real", "numeric", "float", "double", "blob", "date", "datetime", "timestamp", "json", "jsonb", "uuid"]),
};

export const PUNCT = new Set(["{", "}", "(", ")", "[", "]", ",", ";", ":", ".", "=", "+", "-", "*", "/", "%", "<", ">", "!", "&", "|", "^", "~", "?", "@", "#"]);
