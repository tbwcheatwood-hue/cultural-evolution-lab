import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Biome = "water" | "coast" | "river_valley" | "arid_steppe" | "highland";
export type Provider = "lm_studio" | "ollama";
export type LlmLane = "chronicler" | "mutator" | "elder";

export interface HexTile {
  id: number;
  q: number;
  r: number;
  elevation: number;
  moisture: number;
  fertility: number;
  biome: Biome;
}

export interface StaticMapPayload {
  seed: number;
  cols: number;
  rows: number;
  tiles: HexTile[];
}

export interface Polity {
  id: number;
  name: string;
  hex_id: number;
  q: number;
  r: number;
  biome: Biome;
  population: number;
  food_surplus: number;
  tech_level: number;
  dominant_trait: string;
  color: string;
}

export interface TradeRoute {
  from_id: number;
  to_id: number;
  volume: number;
}

export interface MigrationVector {
  from_id: number;
  to_id: number;
  migrants: number;
}

export interface WorldParams {
  drought_severity: number;
  climate_volatility: number;
  tech_diffusion: number;
}

export interface CulturalTrait {
  id: number;
  name: string;
  domain: string;
  color: string;
  utility_bonus: number;
  proto_word: string;
  description: string;
}

export interface CognitiveParams {
  prestige_bias: number;
  conformity_bias: number;
  utility_bias: number;
  memory_decay: number;
  mutation_rate: number;
}

export interface AgentNode {
  id: number;
  x: number;
  y: number;
  prestige: number;
  is_elder: boolean;
  trait_id: number;
  memory_strength: number;
}

export interface TransmissionPulse {
  from: number;
  to: number;
  trait_id: number;
}

export interface CognitiveSnapshot {
  polity_id: number;
  nodes: AgentNode[];
  edges: [number, number][];
  pulses: TransmissionPulse[];
  traits: CulturalTrait[];
  params: CognitiveParams;
}

export interface TelemetryPoint {
  tick: number;
  total_population: number;
  drought_index: number;
  active_traits: number;
}

export interface TickSnapshot {
  tick: number;
  seed: number;
  running: boolean;
  tick_ms: number;
  total_population: number;
  active_traits: number;
  drought_index: number;
  params: WorldParams;
  polities: Polity[];
  trade_routes: TradeRoute[];
  migrations: MigrationVector[];
  cognitive: CognitiveSnapshot;
  recent_events: string[];
  history: TelemetryPoint[];
}

export interface LaneConfig {
  enabled: boolean;
  provider: Provider;
  model: string;
  temperature: number;
}

export interface LlmConfig {
  lm_studio_url: string;
  ollama_url: string;
  serialize_requests: boolean;
  auto_chronicle: boolean;
  chronicler: LaneConfig;
  mutator: LaneConfig;
  elder: LaneConfig;
}

export interface DiscoveredModel {
  id: string;
  provider: Provider;
}

export interface DiscoveryResult {
  lm_studio_online: boolean;
  ollama_online: boolean;
  models: DiscoveredModel[];
}

export interface StreamChunkEvent {
  lane: LlmLane;
  chunk: string;
  done: boolean;
  error?: string | null;
}

export interface SavedRunSummary {
  id: number;
  label: string;
  seed: number;
  tick: number;
  total_population: number;
  created_at: string;
}

export interface ChronicleEntry {
  id: number;
  seed: number;
  tick: number;
  body: string;
  created_at: string;
}

export const simApi = {
  getSnapshot: () => invoke<TickSnapshot>("get_snapshot"),
  getWorldMap: () => invoke<StaticMapPayload>("get_world_map"),
  setRunning: (running: boolean) => invoke<TickSnapshot>("set_running", { running }),
  setSpeed: (tickMs: number) => invoke<TickSnapshot>("set_speed", { tickMs }),
  stepOnce: () => invoke<TickSnapshot>("step_once"),
  reset: (seed: number) => invoke<TickSnapshot>("reset_sim", { seed }),
  selectPolity: (polityId: number) => invoke<TickSnapshot>("select_polity", { polityId }),
  setWorldParams: (params: WorldParams) => invoke<TickSnapshot>("set_world_params", { params }),
  setCognitiveParams: (params: CognitiveParams) =>
    invoke<TickSnapshot>("set_cognitive_params", { params }),
  triggerMutation: () => invoke<CulturalTrait>("trigger_mutation"),
  generateChronicle: () => invoke<string>("generate_chronicle"),
  saveRun: (label: string) => invoke<number>("save_current_run", { label }),
  listRuns: () => invoke<SavedRunSummary[]>("list_saved_runs"),
  listChronicles: () => invoke<ChronicleEntry[]>("list_chronicles"),
  onTick: (cb: (snap: TickSnapshot) => void): Promise<UnlistenFn> =>
    listen<TickSnapshot>("sim:tick", (e) => cb(e.payload)),
};

export const llmApi = {
  getConfig: () => invoke<LlmConfig>("get_llm_config"),
  updateConfig: (config: LlmConfig) => invoke<LlmConfig>("update_llm_config", { config }),
  discover: () => invoke<DiscoveryResult>("discover_llm_models"),
  testLane: (lane: LlmLane) => invoke<string>("test_llm_lane", { lane }),
  onStream: (cb: (ev: StreamChunkEvent) => void): Promise<UnlistenFn> =>
    listen<StreamChunkEvent>("llm:stream", (e) => cb(e.payload)),
};
