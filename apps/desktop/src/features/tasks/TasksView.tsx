import { MasterDetailLayout } from "../../components/ui";
import { GoalModal } from "./components/GoalModal";
import { TaskBoard } from "./components/TaskBoard";
import { TaskInspector } from "./components/TaskInspector";
import { useTasks } from "./hooks/useTasks";
import type { TasksViewProps } from "./tasks";

export function TasksView(props: TasksViewProps) {
  const model = useTasks(props);

  return (
    <MasterDetailLayout>
      <TaskBoard model={model} />
      <TaskInspector model={model} />
      <GoalModal model={model} />
    </MasterDetailLayout>
  );
}
