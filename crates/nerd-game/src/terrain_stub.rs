//! Stand-in world: a seeded island in an endless frozen floe sea, streamed as a quadtree of 32 x 32 cell tiles.
//!
//! Level `k` tiles use `2^k` metre cells (1, 2, 4, 8 m), so every tile costs the same to build. A tile splits
//! into four finer ones only once all four are on the GPU, so the ground never has holes or overlaps.

use crate::world::{FrameCtx, Surface, WorldSource, WorldStats};
use nerd_gfx::{
    material, DrawFlags, Instance, MeshBuilder, MeshData, MeshKey, PassMask, RenderSink,
};
use nerd_math::{
    hash2, hash_unit, hex_rgb, rgb_to_u8, simplex2, smoothstep, value2, worley2, Aabb, DVec2, Fbm,
    Mat4, Vec2, Vec3,
};
use std::collections::BTreeMap;

const CELLS: usize = 32;
const ISLAND_R: f64 = 520.0;
/// Chebyshev distance below which a tile of the given level is replaced by four finer ones.
const SPLIT: [f64; 4] = [0.0, 96.0, 256.0, 512.0];
const TOP_LEVEL: u8 = 3;
const ROOT_RANGE: f64 = 1100.0;
const PROP_CELL: f64 = 7.0;
const KINDS: usize = 4;
const PROTO_KEY: u32 = 1;
const TILE_KEY: u32 = 1000;
const TILE_BYTES_ESTIMATE: usize = 180_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TileId {
    level: u8,
    tx: i32,
    tz: i32,
}

impl TileId {
    fn size(self) -> f64 {
        (CELLS << self.level) as f64
    }
    fn origin(self) -> (f64, f64) {
        (self.tx as f64 * self.size(), self.tz as f64 * self.size())
    }
    /// Chebyshev distance from `(x, z)` to the tile square.
    fn distance(self, x: f64, z: f64) -> f64 {
        let (ox, oz) = self.origin();
        let s = self.size();
        let dx = (ox - x).max(x - (ox + s)).max(0.0);
        let dz = (oz - z).max(z - (oz + s)).max(0.0);
        dx.max(dz)
    }
    fn children(self) -> [TileId; 4] {
        let l = self.level - 1;
        let (x, z) = (self.tx * 2, self.tz * 2);
        [
            TileId {
                level: l,
                tx: x,
                tz: z,
            },
            TileId {
                level: l,
                tx: x + 1,
                tz: z,
            },
            TileId {
                level: l,
                tx: x,
                tz: z + 1,
            },
            TileId {
                level: l,
                tx: x + 1,
                tz: z + 1,
            },
        ]
    }
}

#[derive(Clone, Copy)]
struct Prop {
    pos: [f32; 3],
    cos: f32,
    sin: f32,
    scale: f32,
    tint: u8,
}

struct Tile {
    key: u32,
    props: [Vec<Prop>; KINDS],
    min_y: f32,
    max_y: f32,
    last_used: u32,
}

/// The seeded island used until the real world crate exists.
pub struct StubWorld {
    seed: u32,
    tiles: BTreeMap<TileId, Tile>,
    next_key: u32,
    protos_uploaded: bool,
    frame: u32,
    requests: Vec<(f64, TileId)>,
    plan: Vec<TileId>,
    inst: Vec<Instance>,
    grid: Vec<f32>,
    stats: WorldStats,
    loaded_once: bool,
}

impl StubWorld {
    /// World for a 64-bit seed.
    pub fn new(seed: u64) -> StubWorld {
        StubWorld {
            seed: (seed ^ (seed >> 32)) as u32,
            tiles: BTreeMap::new(),
            next_key: TILE_KEY,
            protos_uploaded: false,
            frame: 0,
            requests: Vec::with_capacity(64),
            plan: Vec::with_capacity(512),
            inst: Vec::with_capacity(4096),
            grid: Vec::with_capacity((CELLS + 1) * (CELLS + 1)),
            stats: WorldStats::default(),
            loaded_once: false,
        }
    }

    fn mask(&self, x: f64, z: f64) -> f32 {
        let n = simplex2((x * 0.0035) as f32, (z * 0.0035) as f32, self.seed);
        let r = (x.hypot(z) / ISLAND_R) as f32;
        let r_eff = r / (1.0 + 0.28 * n);
        1.0 - smoothstep(0.45, 1.0, r_eff)
    }

    fn land(&self, x: f64, z: f64, mask: f32) -> f32 {
        if mask <= 0.0 {
            return 0.0;
        }
        let (fx, fz) = (x as f32, z as f32);
        let base = 24.0 * mask * mask.sqrt();
        let hills = Fbm::new(4).sample2(fx * 0.012, fz * 0.012, self.seed ^ 1);
        let ridge = Fbm::new(3).ridged2(fx * 0.0045 + 7.0, fz * 0.0045 - 3.0, self.seed ^ 2);
        let m3 = mask * mask * mask;
        (base + ridge * ridge * 70.0 * m3 + hills * 6.0 * mask).max(0.0)
    }

    fn floe(&self, x: f64, z: f64) -> f32 {
        let (fx, fz) = ((x / 14.0) as f32, (z / 14.0) as f32);
        let (f1, f2) = worley2(fx, fz, self.seed ^ 3);
        if f2 - f1 < 0.09 {
            -0.3
        } else {
            0.12 + 0.08 * value2(fx * 0.5, fz * 0.5, self.seed ^ 4)
        }
    }

    fn terrain(&self, x: f64, z: f64) -> f32 {
        let m = self.mask(x, z);
        let l = self.land(x, z, m);
        if m > 0.35 {
            l
        } else {
            l.max(self.floe(x, z) * (1.0 - smoothstep(0.0, 0.35, l)))
        }
    }

    /// Mesh bytes plus props of one tile; `grid` is reused scratch.
    fn build(&mut self, id: TileId) -> (MeshData, [Vec<Prop>; KINDS], f32, f32) {
        let cell = (1u32 << id.level) as f64;
        let (ox, oz) = id.origin();
        let n = CELLS + 1;
        let mut grid = std::mem::take(&mut self.grid);
        grid.clear();
        let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
        for j in 0..n {
            for i in 0..n {
                let h = self.terrain(ox + i as f64 * cell, oz + j as f64 * cell);
                min_y = min_y.min(h);
                max_y = max_y.max(h);
                grid.push(h);
            }
        }
        let h = |i: usize, j: usize| grid[j * n + i];
        let c = cell as f32;
        let snow = hex_rgb(0xE9EEF5);
        let shadow = hex_rgb(0x9FAFD8);
        let rock = hex_rgb(0x7C8296);
        let moss = hex_rgb(0x6F8F3A);
        let ice = hex_rgb(0xCFE3F4);
        let water = hex_rgb(0x2B4170);
        let mut b = MeshBuilder::with_seed(hash2(id.tx, id.tz, self.seed ^ id.level as u32) as u64);
        b.jitter(0.025);
        // Concavity: how far a vertex sits below the mean of its neighbours (cheap baked occlusion).
        let cav = |i: usize, j: usize| {
            if i == 0 || j == 0 || i == CELLS || j == CELLS {
                return 0.0;
            }
            ((h(i - 1, j) + h(i + 1, j) + h(i, j - 1) + h(i, j + 1)) * 0.25 - h(i, j)).max(0.0)
        };
        for j in 0..CELLS {
            for i in 0..CELLS {
                let p = |di: usize, dj: usize| {
                    Vec3::new(
                        ((i + di) as f32) * c,
                        h(i + di, j + dj),
                        ((j + dj) as f32) * c,
                    )
                };
                let (p00, p10, p01, p11) = (p(0, 0), p(1, 0), p(0, 1), p(1, 1));
                // Cut along the diagonal with the smaller height difference: truer silhouettes.
                let diag_a = (p00.y - p11.y).abs() <= (p10.y - p01.y).abs();
                let tris = if diag_a {
                    [[p00, p01, p11], [p00, p11, p10]]
                } else {
                    [[p00, p01, p10], [p10, p01, p11]]
                };
                let cv = (cav(i, j) + cav(i + 1, j) + cav(i, j + 1) + cav(i + 1, j + 1)) * 0.25;
                for t in tris {
                    let nrm = (t[1] - t[0]).cross(t[2] - t[0]).normalized();
                    let cy = (t[0].y + t[1].y + t[2].y) / 3.0;
                    let cx = ox as f32 + (t[0].x + t[1].x + t[2].x) / 3.0;
                    let cz = oz as f32 + (t[0].z + t[1].z + t[2].z) / 3.0;
                    let (col, mat) = if cy < 0.45 && max_y < 1.0 {
                        if cy < -0.15 {
                            (water, material::WATER)
                        } else {
                            (
                                snow.lerp(ice, 0.5 + 0.5 * value2(cx * 0.2, cz * 0.2, self.seed)),
                                material::ICE,
                            )
                        }
                    } else {
                        let steep = smoothstep(0.80, 0.52, nrm.y);
                        let tundra =
                            smoothstep(0.35, 0.8, value2(cx * 0.03, cz * 0.03, self.seed ^ 5))
                                * smoothstep(26.0, 6.0, cy)
                                * smoothstep(0.6, 0.9, nrm.y)
                                * 0.45;
                        let lit = snow.lerp(shadow, (cv / (c * 0.5)).min(1.0) * 0.4);
                        (
                            lit.lerp(moss, tundra).lerp(rock, steep),
                            if steep > 0.5 {
                                material::STONE
                            } else {
                                material::SNOW
                            },
                        )
                    };
                    b.rgb(rgb_to_u8(col)).material(mat);
                    b.add_triangle(t[0], t[1], t[2]);
                }
            }
        }
        // Skirts hide the cracks between tiles of different level.
        let depth = c * 1.2 + 0.5;
        b.rgb([190, 198, 212]).material(material::SNOW).jitter(0.0);
        for k in 0..CELLS {
            let edges = [
                (
                    Vec3::new(k as f32 * c, h(k, 0), 0.0),
                    Vec3::new((k + 1) as f32 * c, h(k + 1, 0), 0.0),
                    -Vec3::Z,
                ),
                (
                    Vec3::new(k as f32 * c, h(k, CELLS), CELLS as f32 * c),
                    Vec3::new((k + 1) as f32 * c, h(k + 1, CELLS), CELLS as f32 * c),
                    Vec3::Z,
                ),
                (
                    Vec3::new(0.0, h(0, k), k as f32 * c),
                    Vec3::new(0.0, h(0, k + 1), (k + 1) as f32 * c),
                    -Vec3::X,
                ),
                (
                    Vec3::new(CELLS as f32 * c, h(CELLS, k), k as f32 * c),
                    Vec3::new(CELLS as f32 * c, h(CELLS, k + 1), (k + 1) as f32 * c),
                    Vec3::X,
                ),
            ];
            for (a, bb, out) in edges {
                let (a2, b2) = (a - Vec3::Y * depth, bb - Vec3::Y * depth);
                let wound = (bb - a).cross(a2 - a).dot(out);
                if wound >= 0.0 {
                    b.add_quad(a, bb, b2, a2);
                } else {
                    b.add_quad(a, a2, b2, bb);
                }
            }
        }
        let mesh = b.finish();

        let mut props: [Vec<Prop>; KINDS] = Default::default();
        if id.level <= 1 {
            let s = id.size();
            let (gi0, gi1) = (
                (ox / PROP_CELL).floor() as i32,
                ((ox + s) / PROP_CELL).floor() as i32,
            );
            let (gj0, gj1) = (
                (oz / PROP_CELL).floor() as i32,
                ((oz + s) / PROP_CELL).floor() as i32,
            );
            for gj in gj0..=gj1 {
                for gi in gi0..=gi1 {
                    let hh = hash2(gi, gj, self.seed ^ 0x77);
                    let x = (gi as f64 + hash_unit(hh) as f64) * PROP_CELL;
                    let z = (gj as f64 + hash_unit(hh.rotate_left(13)) as f64) * PROP_CELL;
                    if x < ox || x >= ox + s || z < oz || z >= oz + s {
                        continue;
                    }
                    let (u, v) = (((x - ox) / cell) as f32, ((z - oz) / cell) as f32);
                    let (iu, iv) = ((u as usize).min(CELLS - 1), (v as usize).min(CELLS - 1));
                    let (fu, fv) = (u - iu as f32, v - iv as f32);
                    let y = (h(iu, iv) * (1.0 - fu) + h(iu + 1, iv) * fu) * (1.0 - fv)
                        + (h(iu, iv + 1) * (1.0 - fu) + h(iu + 1, iv + 1) * fu) * fv;
                    let slope =
                        ((h(iu + 1, iv) - h(iu, iv)).abs() + (h(iu, iv + 1) - h(iu, iv)).abs()) / c;
                    if !(1.5..=52.0).contains(&y) || slope > 0.9 {
                        continue;
                    }
                    let dens = smoothstep(
                        -0.25,
                        0.5,
                        Fbm::new(2).sample2(x as f32 * 0.01, z as f32 * 0.01, self.seed ^ 9),
                    ) * (1.0 - smoothstep(26.0, 50.0, y))
                        * (1.0 - smoothstep(0.35, 0.8, slope));
                    let roll = hash_unit(hh.rotate_left(7));
                    let kind = if roll < dens * 0.8 {
                        (hh >> 3) as usize & 1
                    } else if hash_unit(hh.rotate_left(21))
                        < 0.05 + 0.3 * smoothstep(0.3, 0.8, slope)
                    {
                        2 + ((hh >> 5) as usize & 1)
                    } else {
                        continue;
                    };
                    let yaw = hash_unit(hh.rotate_left(3)) * std::f32::consts::TAU;
                    let sc = if kind < 2 {
                        0.8 + 0.6 * hash_unit(hh.rotate_left(17))
                    } else {
                        0.6 + 1.0 * hash_unit(hh.rotate_left(17))
                    };
                    props[kind].push(Prop {
                        pos: [(x - ox) as f32, y - 0.15, (z - oz) as f32],
                        cos: yaw.cos(),
                        sin: yaw.sin(),
                        scale: sc,
                        tint: 215 + (hash_unit(hh.rotate_left(11)) * 40.0) as u8,
                    });
                }
            }
        }
        self.grid = grid;
        (mesh, props, min_y, max_y)
    }

    /// Fingerprint of one tile (mesh and props), for determinism tests.
    pub fn tile_hash(&mut self, level: u8, tx: i32, tz: i32) -> u64 {
        let (mesh, props, _, _) = self.build(TileId { level, tx, tz });
        let mut h = mesh.content_hash();
        for kind in &props {
            for p in kind {
                for v in [p.pos[0], p.pos[1], p.pos[2], p.scale] {
                    h = (h ^ v.to_bits() as u64).wrapping_mul(0x0000_0100_0000_01B3);
                }
            }
        }
        h
    }

    fn prototypes() -> [MeshData; KINDS] {
        let spruce = |tall: f32, seed: u64| {
            let mut b = MeshBuilder::with_seed(seed);
            b.color(0x5A4632).jitter(0.06);
            b.add_cylinder(Vec3::ZERO, 1.2 * tall, 0.2, 0.15, 6, true);
            b.color(0x1E4A47).material(material::FOLIAGE).jitter(0.1);
            for (i, (y, r)) in [(0.9, 1.5), (1.9, 1.15), (2.8, 0.8)]
                .into_iter()
                .enumerate()
            {
                b.with_transform(&Mat4::rotation_y(i as f32 * 0.5), |b| {
                    b.add_cone(
                        Vec3::new(0.0, y * tall, 0.0),
                        1.6 * tall,
                        r * (0.8 + 0.2 * tall),
                        7,
                        true,
                    )
                });
            }
            // Snow caught on the top tier.
            b.color(0xE9EEF5).material(material::SNOW).jitter(0.02);
            b.add_cone(Vec3::new(0.0, 3.5 * tall, 0.0), 0.7 * tall, 0.35, 7, false);
            b.finish()
        };
        let rock = |sx: f32, sz: f32, seed: u64| {
            let mut b = MeshBuilder::with_seed(seed);
            b.color(0x7C8296).material(material::STONE).jitter(0.07);
            b.with_transform(&Mat4::scale(Vec3::new(sx, 0.7, sz)), |b| {
                b.add_icosphere(Vec3::new(0.0, 0.3, 0.0), 0.9, 1)
            });
            b.with_transform(&Mat4::rotation_y(1.0), |b| {
                b.with_transform(&Mat4::scale(Vec3::new(0.6, 0.5, 0.7)), |b| {
                    b.add_icosphere(Vec3::new(0.7, 0.15, 0.3), 0.8, 0)
                })
            });
            b.finish()
        };
        [
            spruce(1.0, 11),
            spruce(0.65, 12),
            rock(1.2, 1.0, 13),
            rock(0.9, 1.3, 14),
        ]
    }

    fn plan_tile(
        &mut self,
        id: TileId,
        cam: (f64, f64),
        scale: f64,
        sink: &dyn RenderSink,
        out: &mut Vec<TileId>,
    ) -> bool {
        let mark = out.len();
        if id.level > 0 && id.distance(cam.0, cam.1) < SPLIT[id.level as usize] * scale {
            let mut all = true;
            for c in id.children() {
                all &= self.plan_tile(c, cam, scale, sink, out);
            }
            if all {
                return true;
            }
            out.truncate(mark);
        }
        match self.tiles.get(&id) {
            Some(t) if sink.is_resident(MeshKey(t.key)) => {
                out.push(id);
                true
            }
            Some(_) => false,
            None => {
                // Coarser tiles first at equal distance, so a view exists before the detail does.
                self.requests
                    .push((id.distance(cam.0, cam.1) - 150.0 * id.level as f64, id));
                false
            }
        }
    }
}

impl WorldSource for StubWorld {
    fn height_at(&self, x: f64, z: f64) -> f32 {
        self.terrain(x, z)
    }

    fn surface_at(&self, x: f64, z: f64) -> Surface {
        let h = self.terrain(x, z);
        if h < 0.5 && self.mask(x, z) < 0.2 {
            Surface::Ice
        } else if h > 60.0 {
            Surface::Rock
        } else {
            Surface::Snow
        }
    }

    fn zone_at(&self, x: f64, z: f64) -> u8 {
        let m = self.mask(x, z);
        if m < 0.02 {
            return 9;
        }
        let h = self.terrain(x, z);
        if h > 55.0 {
            return 4;
        }
        let a = (z.atan2(x) + std::f64::consts::PI) / std::f64::consts::TAU;
        if m < 0.35 && a > 0.2 && a < 0.45 {
            return 0;
        }
        [1, 2, 3, 5, 6, 7][((a * 6.0) as usize).min(5)]
    }

    fn spawn_point(&self) -> DVec2 {
        let mut d = ISLAND_R * 1.2;
        while d > 0.0 {
            if self.terrain(0.0, d) > 2.0 {
                return DVec2::new(0.0, d - 25.0);
            }
            d -= 5.0;
        }
        DVec2::new(0.0, 0.0)
    }

    fn reset(&mut self, seed: u64, sink: &mut dyn RenderSink) {
        for t in self.tiles.values() {
            sink.drop_mesh(MeshKey(t.key));
        }
        if self.protos_uploaded {
            for k in 0..KINDS as u32 {
                sink.drop_mesh(MeshKey(PROTO_KEY + k));
            }
        }
        *self = StubWorld::new(seed);
    }

    fn update(&mut self, ctx: &FrameCtx, sink: &mut dyn RenderSink) {
        self.frame += 1;
        if !self.protos_uploaded {
            for (k, m) in Self::prototypes().into_iter().enumerate() {
                sink.upload_mesh(MeshKey(PROTO_KEY + k as u32), m);
            }
            self.protos_uploaded = true;
        }
        let scale: f64 = [0.0, 0.6, 0.85, 1.0][ctx.quality.clamp(1, 3) as usize];
        let cam = (ctx.cam.x, ctx.cam.z);

        // Plan: which resident tiles cover the ground, and which missing ones to ask for.
        self.requests.clear();
        let mut plan = std::mem::take(&mut self.plan);
        plan.clear();
        let rs = TileId {
            level: TOP_LEVEL,
            tx: 0,
            tz: 0,
        }
        .size();
        let range = ROOT_RANGE * scale.max(0.6);
        let (tx0, tx1) = (
            ((cam.0 - range) / rs).floor() as i32,
            ((cam.0 + range) / rs).floor() as i32,
        );
        let (tz0, tz1) = (
            ((cam.1 - range) / rs).floor() as i32,
            ((cam.1 + range) / rs).floor() as i32,
        );
        let (mut roots, mut covered) = (0u32, 0u32);
        for tz in tz0..=tz1 {
            for tx in tx0..=tx1 {
                let id = TileId {
                    level: TOP_LEVEL,
                    tx,
                    tz,
                };
                if id.distance(cam.0, cam.1) > range {
                    continue;
                }
                roots += 1;
                covered += self.plan_tile(id, cam, scale, sink, &mut plan) as u32;
            }
        }
        let near_ok = plan
            .iter()
            .all(|t| t.level == 0 || t.distance(cam.0, cam.1) > 70.0);
        if covered == roots && near_ok {
            self.loaded_once = true;
        }
        self.stats.coverage = if roots == 0 {
            1.0
        } else {
            covered as f32 / roots as f32 * if near_ok { 1.0 } else { 0.9 }
        };

        // Build the most useful missing tiles within the work and upload budgets.
        self.requests.sort_by(|a, b| a.0.total_cmp(&b.0));
        let per_frame = if self.loaded_once { 1 } else { 3 };
        let reqs = std::mem::take(&mut self.requests);
        for (built, &(_, id)) in reqs.iter().enumerate() {
            if built >= per_frame || sink.upload_budget_left() < TILE_BYTES_ESTIMATE {
                break;
            }
            let (mesh, props, min_y, max_y) = self.build(id);
            let key = self.next_key;
            self.next_key += 1;
            sink.upload_mesh(MeshKey(key), mesh);
            self.tiles.insert(
                id,
                Tile {
                    key,
                    props,
                    min_y,
                    max_y,
                    last_used: self.frame,
                },
            );
        }
        self.requests = reqs;

        for id in &plan {
            if let Some(t) = self.tiles.get_mut(id) {
                t.last_used = self.frame;
            }
        }
        if self.frame & 31 == 0 {
            let frame = self.frame;
            let stale: Vec<TileId> = self
                .tiles
                .iter()
                .filter(|(_, t)| frame - t.last_used > 600)
                .map(|(&k, _)| k)
                .collect();
            for id in stale {
                if let Some(t) = self.tiles.remove(&id) {
                    sink.drop_mesh(MeshKey(t.key));
                }
            }
        }
        self.stats.loaded = self.tiles.len() as u32;

        // Draw terrain tiles.
        let identity = Instance::IDENTITY;
        for id in &plan {
            let Some(t) = self.tiles.get(id) else {
                continue;
            };
            let (ox, oz) = id.origin();
            let rel = Vec3::new(
                (ox - ctx.cam.x) as f32,
                -(ctx.cam.y as f32),
                (oz - ctx.cam.z) as f32,
            );
            let bounds = Aabb::new(
                rel + Vec3::new(0.0, t.min_y - 2.0, 0.0),
                rel + Vec3::new(id.size() as f32, t.max_y + 1.0, id.size() as f32),
            );
            let visible = ctx.frustum.intersects_aabb(&bounds);
            let shadow = id.level == 0 && id.distance(ctx.cam.x, ctx.cam.z) < 130.0;
            let mut pass = 0;
            if visible {
                pass |= PassMask::MAIN.0;
            }
            if shadow {
                pass |= PassMask::SHADOW.0;
            }
            if pass != 0 {
                let mut inst = identity;
                inst.m[9] = rel.x;
                inst.m[10] = rel.y;
                inst.m[11] = rel.z;
                sink.draw_ex(
                    MeshKey(t.key),
                    PassMask(pass),
                    DrawFlags::default(),
                    0.0,
                    &[inst],
                );
            }
        }

        // Draw props: one instanced draw per kind across all near tiles.
        let range2 = [
            230.0f64 * 230.0,
            230.0 * 230.0,
            170.0 * 170.0,
            170.0 * 170.0,
        ];
        for (kind, &reach) in range2.iter().enumerate() {
            self.inst.clear();
            for id in &plan {
                if id.level > 1 {
                    continue;
                }
                let Some(t) = self.tiles.get(id) else {
                    continue;
                };
                let (ox, oz) = id.origin();
                let rel = Vec3::new(
                    (ox - ctx.cam.x) as f32,
                    -(ctx.cam.y as f32),
                    (oz - ctx.cam.z) as f32,
                );
                for p in &t.props[kind] {
                    let w = rel + Vec3::new(p.pos[0], p.pos[1], p.pos[2]);
                    if (w.x as f64).powi(2) + (w.z as f64).powi(2) > reach
                        || !ctx
                            .frustum
                            .intersects_sphere(w + Vec3::Y * 2.0, 4.0 * p.scale)
                    {
                        continue;
                    }
                    let s = p.scale;
                    self.inst.push(Instance {
                        m: [
                            p.cos * s,
                            0.0,
                            -p.sin * s,
                            0.0,
                            s,
                            0.0,
                            p.sin * s,
                            0.0,
                            p.cos * s,
                            w.x,
                            w.y,
                            w.z,
                        ],
                        tint: [p.tint, p.tint, p.tint, 255],
                        params: [0.0; 3],
                    });
                }
            }
            sink.draw(
                MeshKey(PROTO_KEY + kind as u32),
                PassMask::SHADOW_MAIN,
                &self.inst,
            );
        }
        self.plan = plan;
    }

    fn stats(&self) -> WorldStats {
        let _ = Vec2::ZERO;
        WorldStats {
            loaded: self.stats.loaded,
            coverage: if self.loaded_once {
                1.0
            } else {
                self.stats.coverage.min(0.99)
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_tile_different_seed_differs() {
        let (mut a, mut b, mut c) = (StubWorld::new(5), StubWorld::new(5), StubWorld::new(6));
        let ha = a.tile_hash(0, 3, -2);
        assert_eq!(ha, b.tile_hash(0, 3, -2));
        assert_ne!(ha, c.tile_hash(0, 3, -2));
        assert_eq!(a.height_at(10.5, -20.25), b.height_at(10.5, -20.25));
    }

    #[test]
    fn island_has_land_a_coast_and_a_sea() {
        let w = StubWorld::new(1);
        let s = w.spawn_point();
        let h = w.height_at(s.x, s.y);
        assert!(h > 1.0 && h < 30.0, "spawn height {h}");
        assert!(w.height_at(0.0, 0.0) > 5.0);
        assert!(w.height_at(4000.0, 4000.0).abs() < 0.5);
        assert_eq!(w.zone_at(4000.0, 4000.0), 9);
        assert_eq!(w.surface_at(4000.0, 4000.0), Surface::Ice);
        let peak = (0..60)
            .map(|i| w.height_at((i as f64 - 30.0) * 12.0, -60.0))
            .fold(0.0f32, f32::max);
        assert!(peak > 15.0, "peak {peak}");
    }

    #[test]
    fn tile_is_in_the_upload_budget_and_has_expected_size() {
        let mut w = StubWorld::new(2);
        let (mesh, props, lo, hi) = w.build(TileId {
            level: 0,
            tx: 0,
            tz: 0,
        });
        assert!(
            mesh.byte_size() <= TILE_BYTES_ESTIMATE,
            "{}",
            mesh.byte_size()
        );
        assert_eq!(mesh.triangle_count(), CELLS * CELLS * 2 + CELLS * 8);
        assert!(lo <= hi && mesh.verts.iter().all(|v| v.position().is_finite()));
        assert!(props.iter().map(Vec::len).sum::<usize>() < 400);
    }

    #[test]
    fn skirt_faces_outwards_and_ground_faces_up() {
        let mut w = StubWorld::new(2);
        let (mesh, _, _, _) = w.build(TileId {
            level: 0,
            tx: 0,
            tz: 0,
        });
        let ground = CELLS * CELLS * 2;
        for (n, t) in mesh.indices.as_chunks::<3>().0.iter().enumerate() {
            let (a, b, c) = (
                mesh.verts[t[0] as usize].position(),
                mesh.verts[t[1] as usize].position(),
                mesh.verts[t[2] as usize].position(),
            );
            let nrm = (b - a).cross(c - a).normalized();
            if n < ground {
                assert!(nrm.y > 0.0, "ground face {n} points down");
            } else {
                assert!(nrm.y.abs() < 1e-3, "skirt face is vertical");
                let ctr = (a + b + c) * (1.0 / 3.0) - Vec3::new(16.0, 0.0, 16.0);
                assert!(
                    nrm.x * ctr.x + nrm.z * ctr.z > 0.0,
                    "skirt face {n} points inwards"
                );
            }
        }
    }
}
