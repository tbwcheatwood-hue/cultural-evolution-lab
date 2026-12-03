# Cultural Evolution Lab

**Cultural Evolution Simulator & Cognitive Anthropology Lab** — a native desktop simulation workbench built with **Tauri v2 (Rust + React 18 / TypeScript / Tailwind CSS v4)** that couples a macro-level procedural hex-world society engine with micro-level `petgraph` cognitive social networks, a **3-lane local LLM task router** for **LM Studio** and **Ollama**, and bundled **SQLite** persistence.

---

## Overview & Highlights

- **Coupled Two-Scale Simulation**: Macro environmental cycles (drought, biome fertility, carrying capacity, trade corridors, famine migrations) drive cultural selection across micro social-learning networks, while emergent dominant cultural traits feed utility bonuses back into each polity's macro carrying capacity.
- **Deterministic Seeded Core**: Built in Rust with `ChaCha8Rng` and Perlin noise (`noise`), supporting arbitrary seed resets, single-step inspection (`Step +1`), and variable-speed continuous simulation (`50 ms`–`1000 ms` per tick).
- **3-Lane Local LLM Router**: Connects to OpenAI-compatible local servers (**LM Studio** and **Ollama**) with automatic model discovery, SSE streaming chronicles, strict JSON structured outputs with automatic schema-repair retries, a VRAM-safe serialization queue, and seamless procedural fallbacks when offline.
- **Zero-Config Local Persistence**: Uses bundled SQLite (`rusqlite`) to store saved simulation snapshots and generated ethnographic chronicles locally in the OS application data directory.

---

## Architecture

```mermaid
flowchart LR
    UI["React + TypeScript UI (Canvas & SVG)"] <-->|"Tauri IPC Commands & Events"| Core["AppState (Rust / Tokio)"]
    Core --> Sim["SimWorld"]
    Sim --> Macro["WorldMap (18x12 Hex Grid, 14 Polities)"]
    Sim --> Micro["CognitiveLab (petgraph Small-World Nets)"]
    Micro -->|"Trait Utility Bonuses"| Macro
    Macro -->|"Biome & Drought Index"| Micro
    Core --> LLM["LlmRouter (VRAM-Safe Mutex Queue)"]
    LLM -->|"SSE / Chat Completions"| Servers["LM Studio (1234) / Ollama (11434)"]
    Core --> DB["Storage (rusqlite cultural_sim.db)"]
```

### Project Structure

```text
cultural-evolution-lab/
├── index.html                        # App entry HTML (dark theme)
├── package.json                      # Frontend dependencies & Tauri scripts
├── tsconfig.json                     # TypeScript configuration
├── vite.config.ts                    # Vite + Tailwind v4 config (port 1420)
├── src/
│   ├── main.tsx                      # React root mount
│   ├── index.css                     # Tailwind CSS v4 entry
│   ├── App.tsx                       # Main layout, view tabs, speed/run controls, event feed
│   ├── lib/
│   │   └── ipc.ts                    # Typed Tauri invoke/listen wrappers & interfaces
│   └── components/
│       ├── TelemetryBar.tsx          # Tick/seed, trait counts, population & drought SVG sparklines
│       ├── HexWorldCanvas.tsx        # Interactive 18x12 hex world, trade/migration overlays & sliders
│       ├── CognitiveGraphCanvas.tsx  # Small-world social network canvas, bias sliders & trait list
│       └── LlmPanel.tsx              # 3-lane LLM router config, discovery, SSE stream & chronicles
└── src-tauri/
    ├── Cargo.toml                    # Rust dependencies (tauri, petgraph, noise, reqwest, rusqlite)
    ├── build.rs                      # Tauri build script
    ├── tauri.conf.json               # Window, bundle & build configuration
    ├── capabilities/default.json     # Tauri v2 window capability permissions
    ├── icons/                        # Application icons (32x32, 128x128, 256x256)
    └── src/
        ├── main.rs                   # Binary entrypoint
        ├── lib.rs                    # AppState, async tick loop, 18 Tauri IPC commands
        ├── sim/
        │   ├── mod.rs                # SimWorld coordinator, TickSnapshot & 120-tick history
        │   ├── world.rs              # Perlin hex terrain, 14 polities, climate, trade & migrations
        │   └── cognitive.rs          # Watts-Strogatz networks, transmission biases & meme mutation
        ├── llm/
        │   └── mod.rs                # LM Studio / Ollama discovery, SSE streaming & JSON retry router
        └── storage/
            └── mod.rs                # Bundled SQLite persistence (saved_runs & chronicles)
```

---

## Simulation Mechanics

### 1. Macro-Society Engine (`src-tauri/src/sim/world.rs`)

- **Procedural Hex Terrain**: Generates an `18 × 12` axial hex grid using dual seeded `Perlin` noise layers for elevation and moisture, classifying tiles into five biomes:
  - `water` (fertility `0.00`)
  - `coast` (fertility `0.65`)
  - `river_valley` (fertility `0.92`)
  - `arid_steppe` (fertility `0.48`)
  - `highland` (fertility `0.42`)
- **14 Named Polities**: Placed across habitable tiles with minimum hex spacing (`hex_dist >= 3`), seeded populations (`650`–`1600`), initial tech tiers (`1.0`–`2.2`), and biome-matched foundational traits.
- **Climate & Drought Oscillation**: Updates `drought_index` (`0.0`–`1.0`) each tick from a sinusoidal climate cycle (`tick * 0.14`) combined with `drought_severity` and stochastic `climate_volatility`.
- **Carrying Capacity, Surplus & Growth**: Computes biome-specific drought penalties, technology + cultural trait bonuses, carrying capacity, and `food_surplus` (`-1.0` to `+1.0`). Surplus drives population growth/decline (`clamp(80, 12_000)`), emits famine events when surplus crosses below `-25%`, and advances `tech_level` during prosperous ticks (`food_surplus > 0.1`).
- **Trade Corridors & Tech Diffusion**: Recomputes trade routes between polity pairs within axial hex distance `<= 6` when both maintain `food_surplus > -0.05`. Higher-tech polities diffuse technology along active corridors scaled by `tech_diffusion`.
- **Distress Migrations**: Polities experiencing famine (`food_surplus < -0.15` and `population > 220`) send `7%` of their population (minimum `15`) toward the nearest polity with `food_surplus > 0.05`, rendered as dashed crimson migration vectors on the hex map.

### 2. Cognitive Anthropology Lab (`src-tauri/src/sim/cognitive.rs`)

- **Watts-Strogatz Small-World Networks**: Each polity maintains a 28-agent undirected `petgraph::UnGraph`:
  - **4 Elders** positioned in the inner concentric ring with high prestige (`0.75`–`1.0`).
  - **24 Common Agents** positioned in the outer ring (`0.15`–`0.65` prestige).
  - Ring lattice (`k = 4`) with `p = 0.18` small-world rewiring.
- **Cultural Transmission Model**: Every tick, agents experience `memory_decay`, evaluate neighboring agents' traits via weighted social learning biases, and adopt a neighbor's trait if transmission pressure exceeds `memory_strength * 1.15` (emitting a visual `TransmissionPulse`):
  - `prestige_bias` (default `0.60`)
  - `conformity_bias` (default `0.45`, neighbor trait frequency)
  - `utility_bias` (default `0.55`, biome + drought environmental fitness)
  - `memory_decay` (default `0.08`)
  - `mutation_rate` (default `0.04`)
- **6 Foundational Cultural Complexes** (each with domain, color, `utility_bonus`, and `proto_word`):
  - *Hydraulic Irrigation* (`Agriculture`)
  - *Nomadic Pastoralism* (`Pastoral`)
  - *Maritime Navigation* (`Maritime`)
  - *Ancestor Veneration* (`Ritual`)
  - *Bronze & Granary* (`Metallurgy`)
  - *Commons Reciprocity* (`Social`)
- **Meme Mutation (`+ Mutate Meme`)**: Injects a novel cultural trait into a random elder and its immediate neighbors in the selected polity. Uses the **LLM Mutator** lane when enabled and configured, or falls back seamlessly to procedural trait/proto-word synthesis.

---

## 3-Lane Local LLM Router (`src-tauri/src/llm/mod.rs`)

Discovers models in parallel from OpenAI-compatible local endpoints:
- **LM Studio**: `http://127.0.0.1:1234/v1` (default)
- **Ollama**: `http://127.0.0.1:11434/v1` (default)

| Lane | Purpose | Mode & Schema |
| :--- | :--- | :--- |
| **1. Chronicler** | Writes concise 3-sentence ethnographic chronicles from live simulation telemetry and saves them to SQLite | SSE streaming (`llm:stream` events) |
| **2. Mutator** | Generates novel cultural traits (`name`, `domain`, `utility_bonus`, `proto_word`, `description`) | `response_format: json_object` + fence stripping + 1-shot schema repair retry |
| **3. Elder** | Evaluates crisis decisions (`action` in `migrate \| trade \| fortify \| schism \| adapt`, `target_trait`, `rationale`) | `response_format: json_object` + fence stripping + 1-shot schema repair retry |

- **VRAM-Safe Queue (`serialize_requests`)**: Acquires an async `tokio::sync::Mutex` around LLM requests so multiple lanes do not thrash local GPU memory concurrently.

---

## Persistence (`src-tauri/src/storage/mod.rs`)

Stores data in `cultural_sim.db` inside the OS Tauri app data directory (e.g. `~/.local/share/com.tim.culturalevolutionlab/cultural_sim.db` on Linux) using bundled SQLite (`rusqlite`):
- `saved_runs`: `id`, `label`, `seed`, `tick`, `total_population`, `created_at`
- `chronicles`: `id`, `seed`, `tick`, `body`, `created_at`

---

## UI Views & Controls

- **Header Controls**: View switcher (`Unified Lab`, `Macro-Society`, `Cognitive Lab`, `Local LLM Router`), `Speed` slider (`50`–`1000 ms`), `Run` / `Pause`, `Step +1`, `New Seed`, and `Save Snapshot`.
- **Telemetry Bar**: Displays current tick/seed, dominant vs. total trait counts, 120-tick rolling SVG sparklines for global population and drought index, and the latest event.
- **Macro-Society Canvas**: Click any polity node to inspect its stats (`biome`, `population`, `food_surplus`, `tech_level`, `dominant_trait`) and load its social graph in the Cognitive Lab; adjust `Drought Severity`, `Climate Volatility`, and `Tech Diffusion` live.
- **Cognitive Lab Canvas**: Renders agent prestige sizes, memory opacity, elder rings, active transmission pulses, transmission bias sliders, and the full cultural trait catalog.
- **Simulation Event Feed**: Live scrolling log of the most recent 40 famine, migration, cultural shift, and mutation events.

---

## Tauri IPC Reference

### Commands (`invoke`)
| Command | Description |
| :--- | :--- |
| `get_snapshot` | Returns current `TickSnapshot` |
| `get_world_map` | Returns `StaticMapPayload` (`cols`, `rows`, `tiles`) |
| `set_running` | Starts or pauses the background simulation loop |
| `set_speed` | Clamps and updates tick interval (`16`–`2000 ms`) |
| `step_once` | Advances the simulation by 1 tick |
| `reset_sim` | Resets `SimWorld` with a new `u64` seed |
| `select_polity` | Selects focus polity for inspector and cognitive view |
| `set_world_params` | Updates `drought_severity`, `climate_volatility`, `tech_diffusion` |
| `set_cognitive_params` | Updates `prestige_bias`, `conformity_bias`, `utility_bias`, `memory_decay`, `mutation_rate` |
| `trigger_mutation` | Injects a new trait via LLM Mutator (or procedural fallback) |
| `generate_chronicle` | Streams an ethnographic chronicle via LLM Chronicler and saves to SQLite |
| `get_llm_config` / `update_llm_config` | Reads or updates `LlmConfig` |
| `discover_llm_models` | Queries `/models` on LM Studio and Ollama endpoints |
| `test_llm_lane` | Runs a built-in diagnostic prompt for `chronicler`, `mutator`, or `elder` |
| `save_current_run` / `list_saved_runs` | Saves or lists recent snapshots in SQLite |
| `list_chronicles` | Lists recent saved chronicles from SQLite |

### Events (`listen`)
- `sim:tick` — Emits `TickSnapshot` on each background step or state mutation.
- `llm:stream` — Emits `StreamChunkEvent` (`lane`, `chunk`, `done`, `error`) during Chronicler SSE streaming.

---

## Getting Started

### Prerequisites

- **Node.js** 18+ and **npm**
- **Rust** toolchain (`rustc` / `cargo` via `rustup`)
- **Linux (Ubuntu / Debian) Tauri v2 system dependencies**:
  ```bash
  sudo apt update && sudo apt install -y \
    libwebkit2gtk-4.1-dev build-essential curl wget file \
    libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
  ```

### Development

```bash
npm install
npm run tauri dev
```

Frontend-only typecheck & bundle:

```bash
npm run build
```

### Production Build

Build the release binary and Debian package (`.deb`):

```bash
npm run tauri build -- --bundles deb
```

Outputs:
- Native binary: `src-tauri/target/release/cultural-evolution-lab`
- Debian package: `src-tauri/target/release/bundle/deb/Cultural Evolution Lab_0.1.0_amd64.deb`

> Note: On Linux systems without `rpmbuild`, pass `--bundles deb` (or `--bundles deb,appimage`) instead of building all targets.
