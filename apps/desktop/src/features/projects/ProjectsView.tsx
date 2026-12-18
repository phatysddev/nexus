import { MasterDetailLayout } from "../../components/ui";
import { ProjectInspector } from "./components/ProjectInspector";
import { ProjectList } from "./components/ProjectList";
import { ProjectModal } from "./components/ProjectModal";
import { useProjects } from "./hooks/useProjects";
import type { ProjectsViewProps } from "./projects";

export function ProjectsView(props: ProjectsViewProps) {
  const model = useProjects(props);

  return (
    <MasterDetailLayout>
      <ProjectList model={model} />
      <ProjectInspector model={model} />
      <ProjectModal model={model} />
    </MasterDetailLayout>
  );
}
