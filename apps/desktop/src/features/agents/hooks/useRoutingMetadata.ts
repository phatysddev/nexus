import { useState } from "react";
import type { AgentSummary } from "../../../types";

export function useRoutingMetadata(agent: AgentSummary | null | undefined) {
  const [routingTags, setRoutingTags] = useState(agent?.routingTags ?? []);
  const [tagInput, setTagInput] = useState("");
  const [negativeExamples, setNegativeExamples] = useState(agent?.antiRoutingExamples?.join("\n") ?? "");
  const [autoRouteEnabled, setAutoRouteEnabled] = useState(agent?.autoRouteEnabled ?? true);
  const tags = [...new Set([...routingTags, ...tagInput.split(",").map((tag) => tag.trim()).filter(Boolean)])];
  const metadata = {
    routingTags: tags,
    antiRoutingExamples: negativeExamples.split("\n").map((line) => line.trim()).filter(Boolean),
    autoRouteEnabled,
  };
  const vectorReady = Boolean(agent?.routingVectorReady &&
    JSON.stringify(tags) === JSON.stringify(agent.routingTags) &&
    negativeExamples === agent.antiRoutingExamples.join("\n"));

  function addTags() {
    setRoutingTags(tags);
    setTagInput("");
  }

  return {
    metadata, routingTags, setRoutingTags, tagInput, setTagInput, addTags,
    negativeExamples, setNegativeExamples, autoRouteEnabled, setAutoRouteEnabled, vectorReady,
  };
}

export type RoutingMetadataForm = ReturnType<typeof useRoutingMetadata>;
