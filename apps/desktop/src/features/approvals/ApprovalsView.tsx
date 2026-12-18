import { MasterDetailLayout } from "../../components/ui";
import { type ApprovalsViewProps } from "./approvals";
import { ApprovalInspector } from "./components/ApprovalInspector";
import { ApprovalList } from "./components/ApprovalList";
import { useApprovals } from "./hooks/useApprovals";

export function ApprovalsView(props: ApprovalsViewProps) {
  const model = useApprovals(props);

  return (
    <MasterDetailLayout>
      {/* Center List */}
      <ApprovalList model={model} />

      {/* Right Inspector */}
      <ApprovalInspector model={model} />
    </MasterDetailLayout>
  );
}
