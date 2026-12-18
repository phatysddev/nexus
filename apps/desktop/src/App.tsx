import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

function App() {
  const [coreVersion, setCoreVersion] = useState<string | null>(null);

  useEffect(() => {
    invoke<string>("core_version")
      .then(setCoreVersion)
      .catch(() => setCoreVersion(null));
  }, []);

  return (
    <main className="flex min-h-screen flex-col items-center justify-center gap-2 bg-neutral-950 text-neutral-100">
      <h1 className="text-4xl font-bold tracking-tight">NEXUS</h1>
      <p className="text-sm text-neutral-400">
        nexus-core {coreVersion ? `v${coreVersion}` : "(not connected)"}
      </p>
    </main>
  );
}

export default App;
