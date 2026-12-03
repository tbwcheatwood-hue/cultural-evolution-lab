import { useEffect, useRef, useState } from "react";
import { simApi, type CognitiveParams, type TickSnapshot } from "../lib/ipc";

export function CognitiveGraphCanvas({ snap }: { snap: TickSnapshot }) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [mutating, setMutating] = useState(false);

  const cog = snap.cognitive;
  const polity = snap.polities[cog.polity_id];

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const W = canvas.width;
    const H = canvas.height;
    ctx.clearRect(0, 0, W, H);

    const traitColor = (id: number) => cog.traits[id]?.color ?? "#a1a1aa";

    // 1. Social ties
    ctx.strokeStyle = "rgba(161, 161, 170, 0.16)";
    ctx.lineWidth = 1;
    for (const [a, b] of cog.edges) {
      const na = cog.nodes[a];
      const nb = cog.nodes[b];
      if (!na || !nb) continue;
      ctx.beginPath();
      ctx.moveTo(na.x * W, na.y * H);
      ctx.lineTo(nb.x * W, nb.y * H);
      ctx.stroke();
    }

    // 2. Active transmission pulses
    for (const pulse of cog.pulses) {
      const na = cog.nodes[pulse.from];
      const nb = cog.nodes[pulse.to];
      if (!na || !nb) continue;
      ctx.beginPath();
      ctx.moveTo(na.x * W, na.y * H);
      ctx.lineTo(nb.x * W, nb.y * H);
      ctx.strokeStyle = traitColor(pulse.trait_id);
      ctx.lineWidth = 2.4;
      ctx.stroke();
    }

    // 3. Agents & Elders
    for (const n of cog.nodes) {
      const x = n.x * W;
      const y = n.y * H;
      const r = n.is_elder ? 10 : 5 + n.prestige * 4;

      ctx.beginPath();
      ctx.arc(x, y, r, 0, Math.PI * 2);
      ctx.fillStyle = traitColor(n.trait_id);
      ctx.globalAlpha = 0.35 + n.memory_strength * 0.65;
      ctx.fill();
      ctx.globalAlpha = 1;

      if (n.is_elder) {
        ctx.lineWidth = 2;
        ctx.strokeStyle = "#fbbf24";
        ctx.stroke();
      }
    }
  }, [cog]);

  const updateParam = (key: keyof CognitiveParams, val: number) => {
    simApi.setCognitiveParams({ ...cog.params, [key]: val });
  };

  const handleMutate = async () => {
    setMutating(true);
    try {
      await simApi.triggerMutation();
    } finally {
      setMutating(false);
    }
  };

  return (
    <div className="rounded-lg bg-zinc-900 border border-zinc-800 p-3 space-y-3">
      <div className="flex items-center justify-between text-xs">
        <div>
          <span className="font-bold text-amber-400 uppercase tracking-wider">
            Cognitive Anthropology Lab
          </span>
          {polity && (
            <span className="ml-2 text-zinc-400">
              // {polity.name} ({cog.nodes.length} agents · {cog.pulses.length} pulses)
            </span>
          )}
        </div>
        <button
          disabled={mutating}
          onClick={handleMutate}
          className="px-2.5 py-1 rounded bg-amber-600 hover:bg-amber-500 text-zinc-950 font-bold disabled:opacity-50"
        >
          {mutating ? "Mutating..." : "+ Mutate Meme"}
        </button>
      </div>

      <canvas
        ref={canvasRef}
        width={620}
        height={420}
        className="w-full h-auto rounded bg-zinc-950 border border-zinc-800/80"
      />

      <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs pt-1">
        <div className="space-y-2 bg-zinc-950 p-3 rounded border border-zinc-800">
          <div className="text-amber-400 font-bold uppercase tracking-wider">
            Transmission Biases
          </div>
          {(
            [
              ["prestige_bias", "Prestige Bias", 1],
              ["conformity_bias", "Conformity Bias", 1],
              ["utility_bias", "Content / Utility Bias", 1],
              ["memory_decay", "Memory Decay", 0.5],
              ["mutation_rate", "Mutation Rate", 0.25],
            ] as const
          ).map(([key, label, max]) => (
            <label key={key} className="block space-y-0.5">
              <div className="flex justify-between text-zinc-300">
                <span>{label}</span>
                <span>{(cog.params[key] * 100).toFixed(0)}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={max}
                step={0.02}
                value={cog.params[key]}
                onChange={(e) => updateParam(key, parseFloat(e.target.value))}
                className="w-full accent-amber-500"
              />
            </label>
          ))}
        </div>

        <div className="bg-zinc-950 p-3 rounded border border-zinc-800 space-y-1.5 max-h-56 overflow-y-auto">
          <div className="text-amber-400 font-bold uppercase tracking-wider">
            Cultural Traits ({cog.traits.length})
          </div>
          {cog.traits.map((t) => (
            <div key={t.id} className="flex items-start gap-2 text-[11px] border-b border-zinc-900 pb-1">
              <span
                className="w-2.5 h-2.5 rounded-full mt-0.5 shrink-0"
                style={{ backgroundColor: t.color }}
              />
              <div>
                <div className="text-zinc-100 font-semibold">
                  {t.name} <span className="text-zinc-500">[{t.proto_word}]</span>
                </div>
                <div className="text-zinc-400">{t.description}</div>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
