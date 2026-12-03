pub mod cognitive;
pub mod world;

use cognitive::{CognitiveLab, CognitiveParams, CognitiveSnapshot};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use world::{HexTile, MigrationVector, Polity, TradeRoute, WorldMap, WorldParams};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TelemetryPoint {
    pub tick: u64,
    pub total_population: u64,
    pub drought_index: f32,
    pub active_traits: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StaticMapPayload {
    pub seed: u64,
    pub cols: i32,
    pub rows: i32,
    pub tiles: Vec<HexTile>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TickSnapshot {
    pub tick: u64,
    pub seed: u64,
    pub running: bool,
    pub tick_ms: u64,
    pub total_population: u64,
    pub active_traits: usize,
    pub drought_index: f32,
    pub params: WorldParams,
    pub polities: Vec<Polity>,
    pub trade_routes: Vec<TradeRoute>,
    pub migrations: Vec<MigrationVector>,
    pub cognitive: CognitiveSnapshot,
    pub recent_events: Vec<String>,
    pub history: Vec<TelemetryPoint>,
}

pub struct SimWorld {
    pub seed: u64,
    pub tick: u64,
    pub rng: ChaCha8Rng,
    pub map: WorldMap,
    pub cognitive: CognitiveLab,
    pub selected_polity: usize,
    pub recent_events: Vec<String>,
    pub history: Vec<TelemetryPoint>,
}

impl SimWorld {
    pub fn new(seed: u64) -> Self {
        let mut rng = ChaCha8Rng::seed_from_u64(seed);
        let map = WorldMap::generate(seed, &mut rng);
        let cognitive = CognitiveLab::new(&map.polities, &mut rng);
        let mut sim = Self {
            seed,
            tick: 0,
            rng,
            map,
            cognitive,
            selected_polity: 0,
            recent_events: vec![format!("Simulation initialized with seed {seed}.")],
            history: Vec::new(),
        };
        sim.record_telemetry();
        sim
    }

    pub fn step(&mut self) -> Vec<String> {
        self.tick += 1;
        let (trait_bonuses, cog_events) =
            self.cognitive
                .step(&mut self.map.polities, self.map.drought_index, &mut self.rng);
        let world_events = self.map.step(self.tick, &mut self.rng, &trait_bonuses);

        let mut tick_events = Vec::new();
        tick_events.extend(world_events);
        tick_events.extend(cog_events);

        for ev in &tick_events {
            self.recent_events.push(format!("[T{}] {}", self.tick, ev));
        }
        if self.recent_events.len() > 40 {
            let drain = self.recent_events.len() - 40;
            self.recent_events.drain(0..drain);
        }

        self.record_telemetry();
        tick_events
    }

    fn record_telemetry(&mut self) {
        let active_traits = self.count_active_traits();
        self.history.push(TelemetryPoint {
            tick: self.tick,
            total_population: self.map.total_population(),
            drought_index: self.map.drought_index,
            active_traits,
        });
        if self.history.len() > 120 {
            self.history.remove(0);
        }
    }

    fn count_active_traits(&self) -> usize {
        let mut traits: Vec<&str> = self
            .map
            .polities
            .iter()
            .map(|p| p.dominant_trait.as_str())
            .collect();
        traits.sort_unstable();
        traits.dedup();
        traits.len()
    }

    pub fn static_map(&self) -> StaticMapPayload {
        StaticMapPayload {
            seed: self.seed,
            cols: self.map.cols,
            rows: self.map.rows,
            tiles: self.map.tiles.clone(),
        }
    }

    pub fn set_cognitive_params(&mut self, params: CognitiveParams) {
        self.cognitive.params = params;
    }

    pub fn snapshot(&self, running: bool, tick_ms: u64) -> TickSnapshot {
        TickSnapshot {
            tick: self.tick,
            seed: self.seed,
            running,
            tick_ms,
            total_population: self.map.total_population(),
            active_traits: self.count_active_traits(),
            drought_index: self.map.drought_index,
            params: self.map.params.clone(),
            polities: self.map.polities.clone(),
            trade_routes: self.map.trade_routes.clone(),
            migrations: self.map.migrations.clone(),
            cognitive: self.cognitive.snapshot(self.selected_polity),
            recent_events: self.recent_events.clone(),
            history: self.history.clone(),
        }
    }
}
