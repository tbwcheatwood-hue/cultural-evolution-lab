import { useEffect, useRef, useState } from "react";
import {
  simApi,
  type Biome,
  type Polity,
  type StaticMapPayload,
  type TickSnapshot,
} from "../lib/ipc";

const HEX_SIZE = 22;
const SQRT3 = Math.sqrt(3);

const BIOME_COLORS: Record<Biome, string> = {
  water: "#0c192c",
  coast: "#164e63",
  river_valley: "#14532d",
  arid_steppe: "#453318",
  highland: "#27272a",
};

function axialToPixel(q: number, r: number) {
  const x = HEX_SIZE * (SQRT3 * q + (SQRT3 / 2) * r) + 44;
  const y = HEX_SIZE * (1.5 * r) + 38;
  return { x, y };
}

function drawHex(ctx: CanvasRenderingContext2D, cx: number, cy: number, size: number) {
  ctx.beginPath();
  for (let i = 0; i < 6; i++) {
    const angle = (Math.PI / 180) * (60 * i - 30);
    const px = cx + size * Math.cos(angle);
    const py = cy + size * Math.sin(angle);
    if (i === 0) ctx.moveTo(px, py);
    else ctx.lineTo(px, py);
  }
  ctx.closePath();
}

export function HexWorldCanvas({ snap }: { snap: TickSnapshot }) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const [map, setMap] = useState<StaticMapPayload | null>(null);
  const selectedId = snap.cognitive.polity_id;

  useEffect(() => {
    simApi.getWorldMap().then(setMap);
  }, [snap.seed]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas || !map) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    ctx.clearRect(0, 0, canvas.width, canvas.height);

    for (const tile of map.tiles) {
      const { x, y } = axialToPixel(tile.q, tile.r);
      drawHex(ctx, x, y, HEX_SIZE - 1);
      ctx.fillStyle = BIOME_COLORS[tile.biome];
      ctx.fill();
      ctx.strokeStyle = "rgba(255,255,255,0.06)";
      ctx.lineWidth = 1;
      ctx.stroke();

      if (tile.biome !== "water" && snap.drought_index > 0.45) {
        ctx.fillStyle = `rgba(245, 158, 11, ${(snap.drought_index - 0.45) * 0.28})`;
        ctx.fill();
      }
    }

    const polityById = new Map<number, Polity>(snap.polities.map((p) => [p.id, p]));

    for (const route of snap.trade_routes) {
      const a = polityById.get(route.from_id);
      const b = polityById.get(route.to_id);
      if (!a || !b) continue;
      const pa = axialToPixel(a.q, a.r);
      const pb = axialToPixel(b.q, b.r);
      ctx.beginPath();
      ctx.moveTo(pa.x, pa.y);
      ctx.lineTo(pb.x, pb.y);
      ctx.strokeStyle = `rgba(56, 189, 248, ${0.18 + route.volume * 0.35})`;
      ctx.lineWidth = 1.5;
      ctx.stroke();
    }

    for (const m of snap.migrations) {
      const a = polityById.get(m.from_id);
      const b = polityById.get(m.to_id);
      if (!a || !b) continue;
      const pa = axialToPixel(a.q, a.r);
      const pb = axialToPixel(b.q, b.r);
      ctx.save();
      ctx.setLineDash([5, 4]);
      ctx.beginPath();
      ctx.moveTo(pa.x, pa.y);
      ctx.lineTo(pb.x, pb.y);
      ctx.strokeStyle = "#f43f5e";
      ctx.lineWidth = 2;
      ctx.stroke();
      ctx.restore();
    }

    for (const p of snap.polities) {
      const { x, y } = axialToPixel(p.q, p.r);
      const radius = Math.min(13, Math.max(5, Math.sqrt(p.population) * 0.21));

      ctx.beginPath();
      ctx.arc(x, y, radius, 0, Math.PI * 2);
      ctx.fillStyle = p.color;
      ctx.fill();

      ctx.lineWidth = p.id === selectedId ? 2.5 : 1;
      ctx.strokeStyle = p.id === selectedId ? "#ffffff" : "#09090b";
      ctx.stroke();

      ctx.fillStyle = "#e4e4e7";
      ctx.font = "10px monospace";
      ctx.textAlign = "center";
      ctx.fillText(p.name, x, y - radius - 4);
    }
  }, [map, snap, selectedId]);

  const handleClick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const rect = canvas.getBoundingClientRect();
    const mx = ((e.clientX - rect.left) / rect.width) * canvas.width;
    const my = ((e.clientY - rect.top) / rect.height) * canvas.height;

    let closest = selectedId;
    let bestDist = 26;
    for (const p of snap.polities) {
      const { x, y } = axialToPixel(p.q, p.r);
      const d = Math.hypot(mx - x, my - y);
      if (d < bestDist) {
        bestDist = d;
        closest = p.id;
      }
    }
    simApi.selectPolity(closest);
  };

  const selected = snap.polities.find((p) => p.id === selectedId) ?? snap.polities[0];

  const updateParam = (key: keyof TickSnapshot["params"], val: number) => {
    simApi.setWorldParams({ ...snap.params, [key]: val });
  };

  return (
    <div className="rounded-lg bg-zinc-900 border border-zinc-800 p-3 space-y-3">
      <div className="flex items-center justify-between text-xs text-zinc-400">
        <span className="font-bold text-amber-400 uppercase tracking-wider">
          Macro-Society World Map
        </span>
        <span>
          Drought: <strong className="text-amber-300">{(snap.drought_index * 100).toFixed(0)}%</strong>
          {" · "}Trade: {snap.trade_routes.length}
          {" · "}Migrations: {snap.migrations.length}
        </span>
      </div>

      <canvas
        ref={canvasRef}
        width={740}
        height={420}
        onClick={handleClick}
        className="w-full h-auto rounded bg-zinc-950 border border-zinc-800/80 cursor-pointer"
      />

      <div className="grid grid-cols-1 md:grid-cols-2 gap-3 text-xs pt-1">
        <div className="space-y-2 bg-zinc-950 p-3 rounded border border-zinc-800">
          <div className="text-amber-400 font-bold uppercase tracking-wider">
            Environmental Pressures
          </div>
          {(
            [
              ["drought_severity", "Drought Severity"],
              ["climate_volatility", "Climate Volatility"],
              ["tech_diffusion", "Tech Diffusion"],
            ] as const
          ).map(([key, label]) => (
            <label key={key} className="block space-y-0.5">
              <div className="flex justify-between text-zinc-300">
                <span>{label}</span>
                <span>{(snap.params[key] * 100).toFixed(0)}%</span>
              </div>
              <input
                type="range"
                min={0}
                max={1}
                step={0.05}
                value={snap.params[key]}
                onChange={(e) => updateParam(key, parseFloat(e.target.value))}
                className="w-full accent-amber-500"
              />
            </label>
          ))}
        </div>

        {selected && (
          <div className="space-y-1 bg-zinc-950 p-3 rounded border border-zinc-800">
            <div className="text-amber-400 font-bold uppercase tracking-wider">
              Selected Polity Inspector
            </div>
            <div className="text-sm font-bold text-zinc-100">{selected.name}</div>
            <div className="text-zinc-400 capitalize">Biome: {selected.biome.replace("_", " ")}</div>
            <div className="text-zinc-300">
              Population: <strong>{selected.population.toLocaleString()}</strong>
            </div>
            <div className="text-zinc-300">
              Food Surplus:{" "}
              <strong className={selected.food_surplus >= 0 ? "text-emerald-400" : "text-rose-400"}>
                {(selected.food_surplus * 100).toFixed(1)}%
              </strong>
            </div>
            <div className="text-zinc-300">
              Tech Tier: <strong>{selected.tech_level.toFixed(2)}</strong>
            </div>
            <div className="text-zinc-300">
              Dominant Trait:{" "}
              <span className="font-semibold" style={{ color: selected.color }}>
                {selected.dominant_trait}
              </span>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
