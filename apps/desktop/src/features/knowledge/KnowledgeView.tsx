import { MasterDetailLayout } from "../../components/ui";
import { MemoryInspector } from "./components/MemoryInspector";
import { MemoryList } from "./components/MemoryList";
import { useKnowledge } from "./hooks/useKnowledge";
import { type KnowledgeViewProps } from "./knowledge";

export function KnowledgeView(props: KnowledgeViewProps) {
  const model = useKnowledge(props);

  return (
    <MasterDetailLayout>
      {/* Center Master List */}
      <MemoryList model={model} />

      {/* Right Memory Inspector */}
      <MemoryInspector model={model} />
    </MasterDetailLayout>
  );
}
