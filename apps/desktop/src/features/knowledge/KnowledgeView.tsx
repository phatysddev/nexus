import { KnowledgeNavHeader } from "./components/KnowledgeNavHeader";
import { KnowledgeSubHeader } from "./components/KnowledgeSubHeader";
import { MemoryDrawer } from "./components/MemoryDrawer";
import { MemoryList } from "./components/MemoryList";
import { useKnowledge } from "./hooks/useKnowledge";
import { type KnowledgeViewProps } from "./knowledge";

export function KnowledgeView(props: KnowledgeViewProps) {
  const model = useKnowledge(props);

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-canvas">
      <KnowledgeNavHeader model={model} />
      <KnowledgeSubHeader model={model} />
      <MemoryList model={model} />
      <MemoryDrawer model={model} />
    </div>
  );
}
