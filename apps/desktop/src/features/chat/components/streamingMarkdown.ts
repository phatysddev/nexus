const fenceMarker = /^ {0,3}(`{3,}|~{3,})(.*)$/;
const containerMarker = /^\s*(?:>|[-+*]\s|\d+[.)]\s|\[[^\]]+\]:)/;

// Only split at blank lines followed by a clear top-level block. Keep fenced
// code, loose lists, blockquotes, and indented continuations together.
export function streamingMarkdownBlocks(content: string): string[] {
  const blocks: string[] = [];
  let offset = 0;
  let start = 0;
  let blank = false;
  let container = false;
  let fence: string | undefined;
  const lines = content.split("\n");
  for (const [index, line] of lines.entries()) {
    const marker = fenceMarker.exec(line);
    const nextContainer = containerMarker.test(line);
    if (!fence && blank && index < lines.length - 1 && /^\S/.test(line) &&
        !(container && nextContainer) && !/^\[[^\]]+\]:/.test(line)) {
      blocks.push(content.slice(start, offset));
      start = offset;
      container = false;
    }
    if (marker) {
      if (!fence) fence = marker[1];
      else if (marker[1][0] === fence[0] && marker[1].length >= fence.length && !marker[2].trim()) {
        fence = undefined;
      }
    }
    if (!fence && nextContainer) container = true;
    blank = !fence && !line.trim();
    offset += line.length + 1;
  }
  blocks.push(content.slice(start));
  return blocks;
}
