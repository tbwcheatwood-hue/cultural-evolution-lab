use noise::{NoiseFn, Perlin};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Biome {
    Water,
    Coast,
    RiverValley,
    AridSteppe,
    Highland,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HexTile {
    pub id: usize,
    pub q: i32,
    pub r: i32,
    pub elevation: f32,
    pub moisture: f32,
    pub fertility: f32,
    pub biome: Biome,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Polity {
    pub id: usize,
    pub name: String,
    pub hex_id: usize,
    pub q: i32,
    pub r: i32,
    pub biome: Biome,
    pub population: u32,
    pub food_surplus: f32,
    pub tech_level: f32,
    pub dominant_trait: String,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TradeRoute {
    pub from_id: usize,
    pub to_id: usize,
    pub volume: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationVector {
    pub from_id: usize,
    pub to_id: usize,
    pub migrants: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldParams {
    pub drought_severity: f32,
    pub climate_volatility: f32,
    pub tech_diffusion: f32,
}

impl Default for WorldParams {
    fn default() -> Self {
        Self {
            drought_severity: 0.25,
            climate_volatility: 0.30,
            tech_diffusion: 0.45,
        }
    }
}

pub struct WorldMap {
    pub cols: i32,
    pub rows: i32,
    pub tiles: Vec<HexTile>,
    pub polities: Vec<Polity>,
    pub trade_routes: Vec<TradeRoute>,
    pub migrations: Vec<MigrationVector>,
    pub drought_index: f32,
    pub params: WorldParams,
}

const POLITY_NAMES: [&str; 14] = [
    "Ur-Kesh", "Samar", "Khar-Vael", "Oros", "Tepet", "Minoa", "Bactra",
    "Lydos", "Akkad-N", "Vaelor", "Susa-K", "Hatti", "Nubia-R", "Zama",
];

pub const BASE_TRAITS: [(&str, &str); 6] = [
    ("Hydraulic Irrigation", "#38bdf8"),
    ("Nomadic Pastoralism", "#f59e0b"),
    ("Maritime Navigation", "#2dd4bf"),
    ("Ancestor Veneration", "#a78bfa"),
    ("Bronze & Granary", "#fb7185"),
    ("Commons Reciprocity", "#4ade80"),
];

impl WorldMap {
    pub fn generate(seed: u64, rng: &mut ChaCha8Rng) -> Self {
        let cols = 18;
        let rows = 12;
        let elev_noise = Perlin::new(seed as u32);
        let moist_noise = Perlin::new((seed.wrapping_add(1337)) as u32);

        let mut tiles = Vec::with_capacity((cols * rows) as usize);
        let mut habitable = Vec::new();

        for row in 0..rows {
            for col in 0..cols {
                let q = col - (row - (row & 1)) / 2;
                let r = row;

                let nx = col as f64 * 0.16;
                let ny = row as f64 * 0.16;
                let elevation = ((elev_noise.get([nx, ny]) + 1.0) * 0.5) as f32;
                let moisture = ((moist_noise.get([nx + 10.3, ny - 4.7]) + 1.0) * 0.5) as f32;

                let (biome, fertility) = if elevation < 0.30 {
                    (Biome::Water, 0.0)
                } else if elevation < 0.38 {
                    (Biome::Coast, 0.65)
                } else if elevation > 0.72 {
                    (Biome::Highland, 0.42)
                } else if moisture > 0.52 {
                    (Biome::RiverValley, 0.92)
                } else {
                    (Biome::AridSteppe, 0.48)
                };

                let id = tiles.len();
                if biome != Biome::Water {
                    habitable.push(id);
                }

                tiles.push(HexTile {
                    id,
                    q,
                    r,
                    elevation,
                    moisture,
                    fertility,
                    biome,
                });
            }
        }

        let mut polities = Vec::new();
        let mut used_tiles: Vec<(i32, i32)> = Vec::new();

        for (idx, name) in POLITY_NAMES.iter().enumerate() {
            if habitable.is_empty() {
                break;
            }
            let mut chosen_tile_id = habitable[rng.gen_range(0..habitable.len())];
            for _ in 0..25 {
                let cand = habitable[rng.gen_range(0..habitable.len())];
                let t = &tiles[cand];
                let too_close = used_tiles
                    .iter()
                    .any(|&(uq, ur)| hex_dist(t.q, t.r, uq, ur) < 3);
                if !too_close {
                    chosen_tile_id = cand;
                    break;
                }
            }
            let t = &tiles[chosen_tile_id];
            used_tiles.push((t.q, t.r));

            let (trait_name, color) = match t.biome {
                Biome::RiverValley => BASE_TRAITS[0],
                Biome::AridSteppe => BASE_TRAITS[1],
                Biome::Coast => BASE_TRAITS[2],
                Biome::Highland => BASE_TRAITS[3],
                Biome::Water => BASE_TRAITS[5],
            };

            polities.push(Polity {
                id: idx,
                name: (*name).to_string(),
                hex_id: chosen_tile_id,
                q: t.q,
                r: t.r,
                biome: t.biome,
                population: rng.gen_range(650..1600),
                food_surplus: 0.15,
                tech_level: rng.gen_range(1.0..2.2),
                dominant_trait: trait_name.to_string(),
                color: color.to_string(),
            });
        }

        let mut world = Self {
            cols,
            rows,
            tiles,
            polities,
            trade_routes: Vec::new(),
            migrations: Vec::new(),
            drought_index: 0.2,
            params: WorldParams::default(),
        };
        world.recompute_trade_routes();
        world
    }

    pub fn step(&mut self, tick: u64, rng: &mut ChaCha8Rng, trait_bonuses: &[f32]) -> Vec<String> {
        let mut events = Vec::new();

        // 1. Climate & drought oscillation
        let cycle = ((tick as f32 * 0.14).sin() + 1.0) * 0.5;
        let jitter: f32 = rng.gen_range(-0.15..0.15) * self.params.climate_volatility;
        self.drought_index = (self.params.drought_severity * 0.65
            + cycle * self.params.climate_volatility * 0.55
            + jitter)
            .clamp(0.0, 1.0);

        // 2. Resource yield, surplus, and population dynamics
        for (i, p) in self.polities.iter_mut().enumerate() {
            let tile = &self.tiles[p.hex_id];
            let drought_penalty = match tile.biome {
                Biome::AridSteppe => self.drought_index * 0.75,
                Biome::RiverValley => self.drought_index * 0.35,
                Biome::Coast => self.drought_index * 0.25,
                Biome::Highland => self.drought_index * 0.45,
                Biome::Water => 1.0,
            };

            let cultural_bonus = trait_bonuses.get(i).copied().unwrap_or(0.0);
            let tech_bonus = 1.0 + (p.tech_level - 1.0) * 0.12 + cultural_bonus;
            let capacity = (tile.fertility * 3200.0 * tech_bonus.max(0.5) * (1.0 - drought_penalty * 0.6))
                .max(250.0);
            let demand = p.population as f32 / capacity;

            let prev_surplus = p.food_surplus;
            p.food_surplus = (1.0 - demand - drought_penalty * 0.35).clamp(-1.0, 1.0);

            if prev_surplus >= -0.25 && p.food_surplus < -0.25 {
                events.push(format!(
                    "Famine struck {} (surplus {:.0}%, drought {:.0}%)",
                    p.name,
                    p.food_surplus * 100.0,
                    self.drought_index * 100.0
                ));
            }

            let growth_rate = p.food_surplus * 0.045;
            let next_pop = (p.population as f32 * (1.0 + growth_rate)).round() as i32;
            p.population = next_pop.clamp(80, 12_000) as u32;

            if p.food_surplus > 0.1 {
                p.tech_level = (p.tech_level + 0.015 * p.food_surplus).min(10.0);
            }
        }

        // 3. Recompute trade corridors & diffuse tech
        self.recompute_trade_routes();
        let diff_rate = self.params.tech_diffusion * 0.04;
        let tech_snapshot: Vec<f32> = self.polities.iter().map(|p| p.tech_level).collect();
        for route in &self.trade_routes {
            let ta = tech_snapshot[route.from_id];
            let tb = tech_snapshot[route.to_id];
            if ta > tb {
                self.polities[route.to_id].tech_level += (ta - tb) * diff_rate;
            } else if tb > ta {
                self.polities[route.from_id].tech_level += (tb - ta) * diff_rate;
            }
        }

        // 4. Distress migration when famine hits
        self.migrations.clear();
        let snap: Vec<(usize, i32, i32, f32, u32, String)> = self
            .polities
            .iter()
            .map(|p| (p.id, p.q, p.r, p.food_surplus, p.population, p.name.clone()))
            .collect();

        for (id, q, r, surplus, pop, name) in &snap {
            if *surplus < -0.15 && *pop > 220 {
                if let Some((target_id, _, _, _, _, target_name)) = snap
                    .iter()
                    .filter(|(oid, _, _, osurp, _, _)| oid != id && *osurp > 0.05)
                    .min_by_key(|(_, oq, or, _, _, _)| hex_dist(*q, *r, *oq, *or))
                {
                    let migrants = ((*pop as f32) * 0.07).round().max(15.0) as u32;
                    self.polities[*id].population =
                        self.polities[*id].population.saturating_sub(migrants);
                    self.polities[*target_id].population =
                        self.polities[*target_id].population.saturating_add(migrants);
                    self.migrations.push(MigrationVector {
                        from_id: *id,
                        to_id: *target_id,
                        migrants,
                    });
                    if migrants >= 60 {
                        events.push(format!(
                            "Migration wave: {} people fled {} toward {}",
                            migrants, name, target_name
                        ));
                    }
                }
            }
        }

        events
    }

    fn recompute_trade_routes(&mut self) {
        self.trade_routes.clear();
        let n = self.polities.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let a = &self.polities[i];
                let b = &self.polities[j];
                let dist = hex_dist(a.q, a.r, b.q, b.r);
                if dist <= 6 && a.food_surplus > -0.05 && b.food_surplus > -0.05 {
                    let volume = ((a.food_surplus + b.food_surplus + 0.4) / dist as f32).clamp(0.1, 1.0);
                    self.trade_routes.push(TradeRoute {
                        from_id: a.id,
                        to_id: b.id,
                        volume,
                    });
                }
            }
        }
    }

    pub fn total_population(&self) -> u64 {
        self.polities.iter().map(|p| p.population as u64).sum()
    }
}

pub fn hex_dist(q1: i32, r1: i32, q2: i32, r2: i32) -> i32 {
    let dq = q1 - q2;
    let dr = r1 - r2;
    (dq.abs() + (dq + dr).abs() + dr.abs()) / 2
}
