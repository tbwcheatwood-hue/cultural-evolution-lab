use crate::sim::world::{Biome, Polity, BASE_TRAITS};
use petgraph::graph::{NodeIndex, UnGraph};
use rand::Rng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f32::consts::PI;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CulturalTrait {
    pub id: usize,
    pub name: String,
    pub domain: String,
    pub color: String,
    pub utility_bonus: f32,
    pub proto_word: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CognitiveParams {
    pub prestige_bias: f32,   // 0.0 to 1.0
    pub conformity_bias: f32, // 0.0 to 1.0
    pub utility_bias: f32,    // 0.0 to 1.0
    pub memory_decay: f32,    // 0.0 to 0.5
    pub mutation_rate: f32,   // 0.0 to 0.25
}

impl Default for CognitiveParams {
    fn default() -> Self {
        Self {
            prestige_bias: 0.60,
            conformity_bias: 0.45,
            utility_bias: 0.55,
            memory_decay: 0.08,
            mutation_rate: 0.04,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentNode {
    pub id: usize,
    pub x: f32,
    pub y: f32,
    pub prestige: f32,
    pub is_elder: bool,
    pub trait_id: usize,
    pub memory_strength: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransmissionPulse {
    pub from: usize,
    pub to: usize,
    pub trait_id: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CognitiveSnapshot {
    pub polity_id: usize,
    pub nodes: Vec<AgentNode>,
    pub edges: Vec<(usize, usize)>,
    pub pulses: Vec<TransmissionPulse>,
    pub traits: Vec<CulturalTrait>,
    pub params: CognitiveParams,
}

pub struct PolityNetwork {
    pub graph: UnGraph<AgentNode, ()>,
    pub pulses: Vec<TransmissionPulse>,
}

pub struct CognitiveLab {
    pub networks: Vec<PolityNetwork>,
    pub traits: Vec<CulturalTrait>,
    pub params: CognitiveParams,
}

const EXTRA_COLORS: [&str; 6] = [
    "#e879f9", "#f97316", "#22d3ee", "#a3e635", "#facc15", "#f43f5e",
];

const PROTO_SYLLABLES: [&str; 10] = [
    "ka", "ur", "vel", "tor", "ash", "mir", "sol", "zen", "oth", "nar",
];

impl CognitiveLab {
    pub fn new(polities: &[Polity], rng: &mut ChaCha8Rng) -> Self {
        let traits: Vec<CulturalTrait> = BASE_TRAITS
            .iter()
            .enumerate()
            .map(|(i, (name, color))| CulturalTrait {
                id: i,
                name: (*name).to_string(),
                domain: match i {
                    0 => "Agriculture",
                    1 => "Pastoral",
                    2 => "Maritime",
                    3 => "Ritual",
                    4 => "Metallurgy",
                    _ => "Social",
                }
                .to_string(),
                color: (*color).to_string(),
                utility_bonus: 0.12,
                proto_word: format!("{}-{}", PROTO_SYLLABLES[i], PROTO_SYLLABLES[(i + 3) % 10]),
                description: format!("Foundational cultural complex: {name}."),
            })
            .collect();

        let networks = polities
            .iter()
            .map(|p| {
                let base_trait = traits
                    .iter()
                    .position(|t| t.name == p.dominant_trait)
                    .unwrap_or(0);
                Self::build_small_world(28, base_trait, traits.len(), rng)
            })
            .collect();

        Self {
            networks,
            traits,
            params: CognitiveParams::default(),
        }
    }

    /// Watts-Strogatz small-world social graph arranged in concentric layout.
    fn build_small_world(
        count: usize,
        dominant_trait: usize,
        num_traits: usize,
        rng: &mut ChaCha8Rng,
    ) -> PolityNetwork {
        let mut graph = UnGraph::<AgentNode, ()>::new_undirected();
        let mut indices = Vec::with_capacity(count);

        for i in 0..count {
            let is_elder = i < 4;
            let angle = (i as f32 / count as f32) * 2.0 * PI;
            let radius = if is_elder {
                0.22 + rng.gen_range(-0.04..0.04)
            } else {
                0.55 + rng.gen_range(-0.18..0.24)
            };
            let x = 0.5 + radius * 0.44 * angle.cos();
            let y = 0.5 + radius * 0.44 * angle.sin();

            let trait_id = if rng.gen::<f32>() < 0.72 {
                dominant_trait
            } else {
                rng.gen_range(0..num_traits)
            };

            let idx = graph.add_node(AgentNode {
                id: i,
                x,
                y,
                prestige: if is_elder {
                    rng.gen_range(0.75..1.0)
                } else {
                    rng.gen_range(0.15..0.65)
                },
                is_elder,
                trait_id,
                memory_strength: rng.gen_range(0.65..1.0),
            });
            indices.push(idx);
        }

        // Ring lattice (k=4) + small-world rewiring (p=0.18)
        for i in 0..count {
            for offset in [1usize, 2usize] {
                let mut target = (i + offset) % count;
                if rng.gen::<f32>() < 0.18 {
                    target = rng.gen_range(0..count);
                }
                if target != i && !graph.contains_edge(indices[i], indices[target]) {
                    graph.add_edge(indices[i], indices[target], ());
                }
            }
        }

        PolityNetwork {
            graph,
            pulses: Vec::new(),
        }
    }

    pub fn step(
        &mut self,
        polities: &mut [Polity],
        drought_index: f32,
        rng: &mut ChaCha8Rng,
    ) -> (Vec<f32>, Vec<String>) {
        let mut bonuses = Vec::with_capacity(polities.len());
        let mut events = Vec::new();
        let num_traits = self.traits.len();

        for (p_idx, net) in self.networks.iter_mut().enumerate() {
            net.pulses.clear();
            let biome = polities[p_idx].biome;

            // Snapshot current nodes for synchronous update
            let snapshot: Vec<AgentNode> = net
                .graph
                .node_indices()
                .map(|ni| net.graph[ni].clone())
                .collect();

            let mut updates: Vec<(NodeIndex, usize, f32, Option<usize>)> = Vec::new();

            for ni in net.graph.node_indices() {
                let me = &snapshot[ni.index()];
                let neighbors: Vec<&AgentNode> = net
                    .graph
                    .neighbors(ni)
                    .map(|nb| &snapshot[nb.index()])
                    .collect();

                if neighbors.is_empty() {
                    continue;
                }

                // 1. Memory decay
                let mut mem = (me.memory_strength - self.params.memory_decay * 0.25).max(0.1);
                let mut next_trait = me.trait_id;
                let mut source_agent: Option<usize> = None;

                // 2. Social learning score per neighbor trait
                let mut trait_counts: HashMap<usize, usize> = HashMap::new();
                for nb in &neighbors {
                    *trait_counts.entry(nb.trait_id).or_insert(0) += 1;
                }

                let mut best_score = 0.0f32;
                let mut best_trait = me.trait_id;
                let mut best_from = None;

                for nb in &neighbors {
                    let freq = *trait_counts.get(&nb.trait_id).unwrap_or(&1) as f32
                        / neighbors.len() as f32;
                    let util = Self::trait_utility(&self.traits[nb.trait_id], biome, drought_index);

                    let score = nb.prestige * self.params.prestige_bias
                        + freq * self.params.conformity_bias
                        + util * self.params.utility_bias
                        + rng.gen_range(0.0..0.15);

                    if score > best_score {
                        best_score = score;
                        best_trait = nb.trait_id;
                        best_from = Some(nb.id);
                    }
                }

                // Adopt if transmission pressure overcomes current memory
                if best_trait != me.trait_id && best_score > mem * 1.15 {
                    next_trait = best_trait;
                    mem = 0.85;
                    source_agent = best_from;
                } else if best_trait == me.trait_id {
                    // Social reinforcement restores memory
                    mem = (mem + 0.12).min(1.0);
                }

                // 3. Spontaneous cognitive mutation (rare)
                if rng.gen::<f32>() < self.params.mutation_rate * 0.08 {
                    next_trait = rng.gen_range(0..num_traits);
                    mem = 0.9;
                    source_agent = None;
                }

                updates.push((ni, next_trait, mem, source_agent));
            }

            for (ni, next_trait, mem, from_id) in updates {
                let node = &mut net.graph[ni];
                if let Some(src) = from_id {
                    if next_trait != node.trait_id {
                        net.pulses.push(TransmissionPulse {
                            from: src,
                            to: node.id,
                            trait_id: next_trait,
                        });
                    }
                }
                node.trait_id = next_trait;
                node.memory_strength = mem;
            }

            // Recompute dominant trait for macro polity feedback
            let mut counts: HashMap<usize, usize> = HashMap::new();
            for ni in net.graph.node_indices() {
                *counts.entry(net.graph[ni].trait_id).or_insert(0) += 1;
            }
            if let Some((&dom_id, _)) = counts.iter().max_by_key(|(_, &c)| c) {
                let dom_trait = &self.traits[dom_id];
                if polities[p_idx].dominant_trait != dom_trait.name {
                    events.push(format!(
                        "Cultural shift in {}: '{}' became dominant",
                        polities[p_idx].name, dom_trait.name
                    ));
                    polities[p_idx].dominant_trait = dom_trait.name.clone();
                    polities[p_idx].color = dom_trait.color.clone();
                }
                bonuses.push(Self::trait_utility(dom_trait, biome, drought_index) * 0.25);
            } else {
                bonuses.push(0.0);
            }
        }

        (bonuses, events)
    }

    fn trait_utility(t: &CulturalTrait, biome: Biome, drought: f32) -> f32 {
        let base = t.utility_bonus;
        let env_fit = match (t.id, biome) {
            (0, Biome::RiverValley) => 0.45 - drought * 0.15,
            (1, Biome::AridSteppe) => 0.40 + drought * 0.30,
            (2, Biome::Coast) => 0.45,
            (3, Biome::Highland) => 0.35,
            (4, _) => 0.25 + drought * 0.10,
            (5, _) => 0.22 + drought * 0.15,
            _ => 0.20 + base,
        };
        (base + env_fit).clamp(-0.2, 1.0)
    }

    /// Injects a new trait (from LLM Mutator or procedural fallback) into a polity elder.
    pub fn inject_trait(
        &mut self,
        polity_id: usize,
        name: String,
        domain: String,
        utility_bonus: f32,
        proto_word: String,
        description: String,
        rng: &mut ChaCha8Rng,
    ) -> CulturalTrait {
        let id = self.traits.len();
        let color = EXTRA_COLORS[id % EXTRA_COLORS.len()].to_string();
        let trait_obj = CulturalTrait {
            id,
            name,
            domain,
            color,
            utility_bonus: utility_bonus.clamp(-0.5, 0.5),
            proto_word,
            description,
        };
        self.traits.push(trait_obj.clone());

        if let Some(net) = self.networks.get_mut(polity_id) {
            let elder_idx = NodeIndex::new(rng.gen_range(0..4.min(net.graph.node_count())));
            net.graph[elder_idx].trait_id = id;
            net.graph[elder_idx].memory_strength = 1.0;

            let neighbors: Vec<NodeIndex> = net.graph.neighbors(elder_idx).collect();
            for nb in neighbors {
                net.graph[nb].trait_id = id;
                net.pulses.push(TransmissionPulse {
                    from: elder_idx.index(),
                    to: nb.index(),
                    trait_id: id,
                });
            }
        }

        trait_obj
    }

    pub fn procedural_mutate(&mut self, polity_id: usize, rng: &mut ChaCha8Rng) -> CulturalTrait {
        let prefixes = ["Terraced", "Solar", "Guild", "Nomad", "Salt", "Iron", "Covenant"];
        let suffixes = ["Granary", "Pact", "Navigation", "Veneration", "Irrigation", "Commons"];
        let p = prefixes[rng.gen_range(0..prefixes.len())];
        let s = suffixes[rng.gen_range(0..suffixes.len())];
        let w1 = PROTO_SYLLABLES[rng.gen_range(0..PROTO_SYLLABLES.len())];
        let w2 = PROTO_SYLLABLES[rng.gen_range(0..PROTO_SYLLABLES.len())];
        self.inject_trait(
            polity_id,
            format!("{p} {s}"),
            "Emergent".to_string(),
            rng.gen_range(0.10..0.38),
            format!("{w1}-{w2}"),
            format!("Emergent cultural mutation combining {p} adaptation with {s} organization."),
            rng,
        )
    }

    pub fn snapshot(&self, polity_id: usize) -> CognitiveSnapshot {
        let safe_id = polity_id.min(self.networks.len().saturating_sub(1));
        let net = &self.networks[safe_id];
        let nodes = net.graph.node_indices().map(|ni| net.graph[ni].clone()).collect();
        let edges = net
            .graph
            .edge_indices()
            .filter_map(|ei| net.graph.edge_endpoints(ei))
            .map(|(a, b)| (a.index(), b.index()))
            .collect();

        CognitiveSnapshot {
            polity_id: safe_id,
            nodes,
            edges,
            pulses: net.pulses.clone(),
            traits: self.traits.clone(),
            params: self.params.clone(),
        }
    }
}
