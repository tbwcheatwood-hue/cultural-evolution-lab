import type { TickSnapshot } from "../lib/ipc";

function Sparkline({
  values,
  color,
  min,
  max,
}: {
  values: number[];
  color: string;
  min?: number;
  max?: number;
}) {
  if (values.length < 2) return <div className="h-8 text-[10px] text-zinc-600">Collecting...</div>;
  const lo = min ?? Math.min(...values);
  const hi = max ?? Math.max(...values, lo + 1);
  const W = 180;
  const H = 32;
  const pts = values
    .map((v, i) => {
      const x = (i / (values.length - 1)) * W;
      const y = H - ((v - lo) / (hi - lo || 1)) * (H - 4) - 2;
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");

  return (
    <svg width={W} height={H} className="overflow-visible">
      <polyline fill="none" stroke={color} strokeWidth="2" points={pts} />
    </svg>
  );
}

export function TelemetryBar({ snap }: { snap: TickSnapshot }) {
  const pops = snap.history.map((h) => h.total_population);
  const droughts = snap.history.map((h) => h.drought_index);

  return (
    <div className="grid grid-cols-2 lg:grid-cols-4 gap-3">
      <div className="p-3 rounded-lg bg-zinc-900 border border-zinc-800 flex items-center justify-between">
        <div>
          <div className="text-[11px] text-zinc-400 uppercase">Tick / Seed</div>
          <div className="text-xl font-bold text-zinc-100">
            T{snap.tick} <span className="text-xs text-zinc-500 font-normal">#{snap.seed}</span>
          </div>
        </div>
        <div className="text-right text-[11px] text-zinc-400">
          <div>{snap.active_traits} dominant</div>
          <div>{snap.cognitive.traits.length} total traits</div>
        </div>
      </div>

      <div className="p-3 rounded-lg bg-zinc-900 border border-zinc-800 flex items-center justify-between">
        <div>
          <div className="text-[11px] text-zinc-400 uppercase">Total Population</div>
          <div className="text-xl font-bold text-emerald-400">
            {snap.total_population.toLocaleString()}
          </div>
        </div>
        <Sparkline values={pops} color="#34d399" />
      </div>

      <div className="p-3 rounded-lg bg-zinc-900 border border-zinc-800 flex items-center justify-between">
        <div>
          <div className="text-[11px] text-zinc-400 uppercase">Drought Index</div>
          <div className="text-xl font-bold text-amber-400">
            {(snap.drought_index * 100).toFixed(0)}%
          </div>
        </div>
        <Sparkline values={droughts} color="#f59e0b" min={0} max={1} />
      </div>

      <div className="p-3 rounded-lg bg-zinc-900 border border-zinc-800 text-xs overflow-hidden">
        <div className="text-[11px] text-zinc-400 uppercase mb-1">Latest Event</div>
        <div className="text-zinc-200 truncate">
          {snap.recent_events[snap.recent_events.length - 1] ?? "Ready."}
        </div>
      </div>
    </div>
  );
}
