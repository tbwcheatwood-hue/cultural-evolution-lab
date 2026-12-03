import { useEffect, useState } from "react";
import {
  llmApi,
  simApi,
  type ChronicleEntry,
  type DiscoveryResult,
  type LaneConfig,
  type LlmConfig,
  type LlmLane,
  type Provider,
} from "../lib/ipc";

const LANES: { key: LlmLane; label: string; hint: string }[] = [
  { key: "chronicler", label: "1. Chronicler", hint: "SSE Markdown prose (8B–32B)" },
  { key: "mutator", label: "2. Trait Mutator", hint: "Strict JSON trait/word drift (3B–8B)" },
  { key: "elder", label: "3. Elder Engine", hint: "Strict JSON crisis decisions (7B–14B)" },
];

export function LlmPanel() {
  const [cfg, setCfg] = useState<LlmConfig | null>(null);
  const [disc, setDisc] = useState<DiscoveryResult | null>(null);
  const [output, setOutput] = useState<string>("");
  const [busyLane, setBusyLane] = useState<string | null>(null);
  const [chronicles, setChronicles] = useState<ChronicleEntry[]>([]);

  const refresh = async () => {
    const [res, ch] = await Promise.all([llmApi.discover(), simApi.listChronicles()]);
    setDisc(res);
    setChronicles(ch);
  };

  useEffect(() => {
    llmApi.getConfig().then(setCfg);
    refresh();
    const unlisten = llmApi.onStream((ev) => {
      if (ev.error) setOutput((prev) => `${prev}\n[ERROR] ${ev.error}`);
      else if (ev.chunk) setOutput((prev) => prev + ev.chunk);
      if (ev.done) simApi.listChronicles().then(setChronicles);
    });
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  if (!cfg) return null;

  const save = async (next: LlmConfig) => {
    setCfg(next);
    await llmApi.updateConfig(next);
  };

  const updateLane = (lane: LlmLane, patch: Partial<LaneConfig>) => {
    save({ ...cfg, [lane]: { ...cfg[lane], ...patch } });
  };

  const runTest = async (lane: LlmLane) => {
    setBusyLane(lane);
    setOutput(lane === "chronicler" ? "" : `Running ${lane} JSON test...`);
    try {
      const res = await llmApi.testLane(lane);
      if (lane !== "chronicler") setOutput(res);
    } catch (e) {
      setOutput(`[ERROR] ${String(e)}`);
    } finally {
      setBusyLane(null);
    }
  };

  const runLiveChronicle = async () => {
    setBusyLane("live_chronicle");
    setOutput("");
    try {
      await simApi.generateChronicle();
    } catch (e) {
      setOutput(`[ERROR] ${String(e)}`);
    } finally {
      setBusyLane(null);
    }
  };

  return (
    <div className="rounded-lg bg-zinc-900 border border-zinc-800 p-4 space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-3">
          <h2 className="text-sm font-bold text-amber-400 uppercase tracking-wider">
            Local LLM Modular Task Router
          </h2>
          <span
            className={`text-xs px-2 py-0.5 rounded ${
              disc?.lm_studio_online
                ? "bg-emerald-950 text-emerald-400"
                : "bg-zinc-800 text-zinc-500"
            }`}
          >
            LM Studio {disc?.lm_studio_online ? "ON" : "OFF"}
          </span>
          <span
            className={`text-xs px-2 py-0.5 rounded ${
              disc?.ollama_online
                ? "bg-emerald-950 text-emerald-400"
                : "bg-zinc-800 text-zinc-500"
            }`}
          >
            Ollama {disc?.ollama_online ? "ON" : "OFF"}
          </span>
        </div>

        <div className="flex items-center gap-3">
          <label className="flex items-center gap-1.5 text-xs text-zinc-300 cursor-pointer">
            <input
              type="checkbox"
              checked={cfg.serialize_requests}
              onChange={(e) => save({ ...cfg, serialize_requests: e.target.checked })}
            />
            VRAM-Safe Queue
          </label>
          <button
            disabled={busyLane !== null}
            onClick={runLiveChronicle}
            className="px-2.5 py-1 text-xs rounded bg-amber-600 hover:bg-amber-500 text-zinc-950 font-bold disabled:opacity-40"
          >
            {busyLane === "live_chronicle" ? "Writing..." : "Chronicle Current State"}
          </button>
          <button
            onClick={refresh}
            className="px-2.5 py-1 text-xs rounded bg-zinc-800 hover:bg-zinc-700 text-zinc-200"
          >
            Refresh Models
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs">
        <input
          value={cfg.lm_studio_url}
          onChange={(e) => save({ ...cfg, lm_studio_url: e.target.value })}
          placeholder="LM Studio URL"
          className="bg-zinc-950 border border-zinc-800 rounded px-2.5 py-1.5 text-zinc-200"
        />
        <input
          value={cfg.ollama_url}
          onChange={(e) => save({ ...cfg, ollama_url: e.target.value })}
          placeholder="Ollama URL"
          className="bg-zinc-950 border border-zinc-800 rounded px-2.5 py-1.5 text-zinc-200"
        />
      </div>

      <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
        {LANES.map(({ key, label, hint }) => {
          const lane = cfg[key];
          const models = (disc?.models ?? []).filter((m) => m.provider === lane.provider);
          return (
            <div key={key} className="p-3 rounded bg-zinc-950 border border-zinc-800 space-y-2">
              <div className="flex items-center justify-between">
                <label className="flex items-center gap-2 text-xs font-semibold text-zinc-100">
                  <input
                    type="checkbox"
                    checked={lane.enabled}
                    onChange={(e) => updateLane(key, { enabled: e.target.checked })}
                  />
                  {label}
                </label>
                <button
                  disabled={!lane.enabled || !lane.model || busyLane !== null}
                  onClick={() => runTest(key)}
                  className="px-2 py-0.5 text-xs rounded bg-amber-600/20 text-amber-400 hover:bg-amber-600/30 disabled:opacity-40"
                >
                  {busyLane === key ? "..." : "Test"}
                </button>
              </div>
              <div className="text-[11px] text-zinc-500">{hint}</div>

              <select
                value={lane.provider}
                onChange={(e) =>
                  updateLane(key, { provider: e.target.value as Provider, model: "" })
                }
                className="w-full bg-zinc-900 border border-zinc-800 rounded px-2 py-1 text-xs"
              >
                <option value="lm_studio">LM Studio</option>
                <option value="ollama">Ollama</option>
              </select>

              <select
                value={lane.model}
                onChange={(e) => updateLane(key, { model: e.target.value })}
                className="w-full bg-zinc-900 border border-zinc-800 rounded px-2 py-1 text-xs"
              >
                <option value="">-- Select model --</option>
                {models.map((m) => (
                  <option key={m.id} value={m.id}>
                    {m.id}
                  </option>
                ))}
              </select>
            </div>
          );
        })}
      </div>

      {output && (
        <pre className="p-3 rounded bg-black border border-zinc-800 text-xs text-zinc-200 whitespace-pre-wrap max-h-48 overflow-y-auto">
          {output}
        </pre>
      )}

      {chronicles.length > 0 && (
        <div className="space-y-2 pt-2 border-t border-zinc-800">
          <div className="text-xs font-bold text-amber-400 uppercase tracking-wider">
            Saved Chronicles (SQLite)
          </div>
          <div className="space-y-2 max-h-48 overflow-y-auto">
            {chronicles.map((c) => (
              <div key={c.id} className="p-2.5 rounded bg-zinc-950 border border-zinc-800 text-xs">
                <div className="text-[11px] text-zinc-500 mb-1">
                  Seed {c.seed} · Tick {c.tick} · {c.created_at}
                </div>
                <div className="text-zinc-300 leading-relaxed">{c.body}</div>
              </div>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}
