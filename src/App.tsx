import { useEffect, useState } from "react";
import { CognitiveGraphCanvas } from "./components/CognitiveGraphCanvas";
import { HexWorldCanvas } from "./components/HexWorldCanvas";
import { LlmPanel } from "./components/LlmPanel";
import { TelemetryBar } from "./components/TelemetryBar";
import { simApi, type TickSnapshot } from "./lib/ipc";

type ViewMode = "unified" | "macro" | "cognitive" | "llm";

export default function App() {
  const [snap, setSnap] = useState<TickSnapshot | null>(null);
  const [view, setView] = useState<ViewMode>("unified");
  const [savedNotice, setSavedNotice] = useState<string>("");

  useEffect(() => {
    simApi.getSnapshot().then(setSnap);
    const unlistenPromise = simApi.onTick(setSnap);
    return () => {
      unlistenPromise.then((fn) => fn());
    };
  }, []);

  if (!snap) {
    return (
      <div className="min-h-screen bg-zinc-950 text-zinc-400 flex items-center justify-center font-mono text-sm">
        Connecting to Rust simulation core...
      </div>
    );
  }

  const handleSave = async () => {
    const label = `Seed-${snap.seed}-T${snap.tick}`;
    await simApi.saveRun(label);
    setSavedNotice(`Saved ${label}`);
    setTimeout(() => setSavedNotice(""), 2500);
  };

  return (
    <div className="min-h-screen bg-zinc-950 text-zinc-100 p-4 font-mono space-y-4">
      <header className="flex flex-wrap items-center justify-between gap-3 border-b border-zinc-800 pb-3">
        <div className="flex items-center gap-4">
          <h1 className="text-base font-bold text-amber-400 tracking-wide">
            CULTURAL EVOLUTION SIM // COGNITIVE LAB
          </h1>

          <div className="flex rounded bg-zinc-900 border border-zinc-800 p-0.5 text-xs">
            {(
              [
                ["unified", "Unified Lab"],
                ["macro", "Macro-Society"],
                ["cognitive", "Cognitive Lab"],
                ["llm", "Local LLM Router"],
              ] as const
            ).map(([id, label]) => (
              <button
                key={id}
                onClick={() => setView(id)}
                className={`px-2.5 py-1 rounded ${
                  view === id
                    ? "bg-amber-600 text-zinc-950 font-bold"
                    : "text-zinc-400 hover:text-zinc-100"
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2 text-xs">
          <label className="flex items-center gap-1.5 text-zinc-400 mr-2">
            Speed
            <input
              type="range"
              min={50}
              max={1000}
              step={50}
              value={snap.tick_ms}
              onChange={(e) => simApi.setSpeed(Number(e.target.value))}
              className="w-20 accent-amber-500"
            />
            <span>{snap.tick_ms}ms</span>
          </label>

          <button
            onClick={() => simApi.setRunning(!snap.running)}
            className="px-3 py-1.5 rounded bg-amber-600 hover:bg-amber-500 text-zinc-950 font-bold"
          >
            {snap.running ? "Pause" : "Run"}
          </button>
          <button
            onClick={() => simApi.stepOnce()}
            className="px-2.5 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700"
          >
            Step +1
          </button>
          <button
            onClick={() => simApi.reset(Math.floor(Math.random() * 100_000))}
            className="px-2.5 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700"
          >
            New Seed
          </button>
          <button
            onClick={handleSave}
            className="px-2.5 py-1.5 rounded bg-zinc-800 hover:bg-zinc-700 text-amber-300"
          >
            {savedNotice || "Save Snapshot"}
          </button>
        </div>
      </header>

      <TelemetryBar snap={snap} />

      {view === "unified" && (
        <div className="grid grid-cols-1 xl:grid-cols-2 gap-4">
          <HexWorldCanvas snap={snap} />
          <CognitiveGraphCanvas snap={snap} />
        </div>
      )}

      {view === "macro" && <HexWorldCanvas snap={snap} />}
      {view === "cognitive" && <CognitiveGraphCanvas snap={snap} />}
      {view === "llm" && <LlmPanel />}

      <section className="rounded-lg bg-zinc-900 border border-zinc-800 p-3">
        <div className="text-xs font-bold text-amber-400 uppercase tracking-wider mb-1.5">
          Simulation Event Feed
        </div>
        <div className="text-xs text-zinc-300 space-y-1 max-h-32 overflow-y-auto">
          {[...snap.recent_events].reverse().map((ev, i) => (
            <div key={i} className="border-b border-zinc-800/60 pb-0.5">
              {ev}
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
