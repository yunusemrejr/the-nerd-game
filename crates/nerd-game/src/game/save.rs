//! The save blob: what a game writes, and how it comes back.
//!
//! Version 2 keeps the whole learner next to the player's place: mastery,
//! forgetting, unlocked Eureka cards, the onboarding step and the offer that
//! stands in the world. Everything that points into content is stored by id,
//! so adding or removing a concept never invalidates a save. Version 1 blobs
//! (place, clock and two settings) still load, with a fresh learner.
//!
//! Loading reads and checks the whole document before it touches the running
//! game: a bad save is refused, never half applied.

use super::*;

/// The version written by [`Game::save_bytes`].
const SAVE_VERSION: i64 = 2;
/// Farthest coordinate a save may hold, in metres.
const MAX_COORDINATE: f64 = 1.0e7;

/// The learner half of a version 2 blob, checked and ready to install.
struct SavedLearner {
    director: Director,
    cards: Vec<String>,
    offer: Option<SavedOffer>,
}

/// The offer that was standing, or open, when the game was saved.
struct SavedOffer {
    concept: usize,
    encounter: Encounter,
    title: String,
    seed: u64,
    pos: (f64, f64),
}

impl Game {
    pub(super) fn build_save(&mut self) {
        let mut w = JsonWriter::with_capacity(4096);
        w.begin_object().key("v").i64(SAVE_VERSION);
        w.key("seed_lo")
            .u64(self.seed & 0xFFFF_FFFF)
            .key("seed_hi")
            .u64(self.seed >> 32);
        w.key("time").f64(self.sky.time());
        w.key("x")
            .f64(self.player.pos.x)
            .key("z")
            .f64(self.player.pos.z);
        w.key("heading").f32(self.player.heading);
        w.key("quality").i64(self.settings.quality as i64);
        w.key("invert_y").bool(self.settings.invert_y);
        // The page shows the zone and the number of notes in the slot list.
        let zone = self.world.zone_at(self.player.pos.x, self.player.pos.z);
        w.key("zone").str(ZONES[usize::from(zone) % ZONES.len()]);
        if let Some(cur) = &self.curriculum {
            w.key("cards").begin_array();
            for card in cur.notebook.unlocked_cards() {
                w.str(&card.id);
            }
            w.end_array();
            w.key("learner");
            cur.director.model().write_save(&cur.content.graph, &mut w);
            w.key("director");
            cur.director.write_save(&mut w);
            // An open encounter is saved as its offer: loading puts the player
            // back in front of it instead of silently skipping it.
            let standing = self
                .offer
                .as_ref()
                .zip(self.poi.as_ref())
                .map(|(o, poi)| (o.concept, &o.encounter, &o.title, o.seed, poi.pos))
                .or_else(|| {
                    self.active
                        .as_ref()
                        .map(|a| (a.concept, &a.encounter, &a.title, a.seed, a.poi_pos))
                });
            if let Some((concept, encounter, title, seed, pos)) = standing {
                if let Some(concept) = cur.content.graph.concept(concept) {
                    w.key("offer").begin_object();
                    w.key("concept").str(&concept.id);
                    w.key("encounter").str(&encounter.id);
                    w.key("title").str(title);
                    w.key("seed_lo").u64(seed & 0xFFFF_FFFF);
                    w.key("seed_hi").u64(seed >> 32);
                    w.key("x").f64(pos.x).key("z").f64(pos.z);
                    w.end_object();
                }
            }
        }
        w.end_object();
        self.save_blob = w.into_string().into_bytes();
    }

    /// Restore a save blob: 0 ok, 1 not JSON, 2 wrong shape or out-of-range values.
    pub fn load_blob(&mut self, bytes: &[u8]) -> u32 {
        let Ok(text) = std::str::from_utf8(bytes) else {
            return 1;
        };
        let Ok(v) = parse(text) else { return 1 };
        let num = |k: &str| v.get(k).and_then(Value::as_f64).filter(|n| n.is_finite());
        let (Some(seed), Some(time), Some(x), Some(z)) =
            (read_seed(&v), num("time"), num("x"), num("z"))
        else {
            return 2;
        };
        if time < 0.0 || x.abs() > MAX_COORDINATE || z.abs() > MAX_COORDINATE {
            return 2;
        }
        let learner = match v.get("v").and_then(Value::as_i64) {
            Some(1) => None,
            Some(SAVE_VERSION) => match self.read_learner(seed, &v) {
                Ok(learner) => learner,
                Err(()) => return 2,
            },
            _ => return 2,
        };

        self.new_game(seed);
        self.sky.set_time(time);
        self.player = Player::new(x, z, num("heading").unwrap_or(0.0) as f32, &self.world);
        self.camera.snap(self.player.pos, &self.world);
        self.map_anchor = self.player.pos;
        if let Some(i) = v.get("invert_y").and_then(Value::as_bool) {
            self.settings.invert_y = i;
        }
        if let Some(learner) = learner {
            self.install_learner(learner);
        }
        0
    }

    /// Reads the learner of a version 2 blob without changing the game.
    fn read_learner(&self, seed: u64, v: &Value) -> Result<Option<SavedLearner>, ()> {
        let Some(cur) = &self.curriculum else {
            return Ok(None);
        };
        let content = &cur.content;
        let model =
            PlayerModel::from_save(v.get("learner").ok_or(())?, &content.graph).map_err(|_| ())?;
        let director = v
            .get("director")
            .and_then(|saved| Director::from_save(content, seed, model, saved))
            .ok_or(())?;
        let mut cards = Vec::new();
        for id in v.get("cards").and_then(Value::as_array).ok_or(())? {
            let id = id.as_str().ok_or(())?;
            // A card this build no longer has is dropped, like its concept.
            if cur.notebook.knows(id) {
                cards.push(id.to_owned());
            }
        }
        let offer = match v.get("offer") {
            None | Some(Value::Null) => None,
            Some(saved) => read_offer(content, saved)?,
        };
        Ok(Some(SavedLearner {
            director,
            cards,
            offer,
        }))
    }

    fn install_learner(&mut self, learner: SavedLearner) {
        let Some(cur) = self.curriculum.as_mut() else {
            return;
        };
        cur.director = learner.director;
        // Every id was checked against this notebook in `read_learner`.
        let _ = cur.notebook.restore(&learner.cards);
        bridge::send_notebook(
            &mut self.ui,
            &cur.notebook,
            &cur.content.graph,
            cur.director.model(),
            cur.director.day(),
        );
        if let Some(offer) = learner.offer {
            let (x, z) = offer.pos;
            self.place_offer(
                offer.concept,
                offer.encounter,
                offer.title,
                offer.seed,
                DVec2::new(x, z),
            );
        }
    }
}

fn read_seed(v: &Value) -> Option<u64> {
    let part = |key: &str| {
        v.get(key)
            .and_then(Value::as_f64)
            .filter(|n| (0.0..=f64::from(u32::MAX)).contains(n) && n.fract() == 0.0)
    };
    Some(part("seed_lo")? as u64 | (part("seed_hi")? as u64) << 32)
}

/// The saved offer; `Ok(None)` when its concept left the content.
fn read_offer(content: &Content, saved: &Value) -> Result<Option<SavedOffer>, ()> {
    let text = |key: &str| saved.get(key).and_then(Value::as_str).ok_or(());
    let coordinate = |key: &str| {
        saved
            .get(key)
            .and_then(Value::as_f64)
            .filter(|n| n.abs() <= MAX_COORDINATE)
            .ok_or(())
    };
    let concept_id = text("concept")?;
    let encounter_id = text("encounter")?;
    let title = text("title")?.to_owned();
    let seed = read_seed(saved).ok_or(())?;
    let pos = (coordinate("x")?, coordinate("z")?);
    let Some(concept) = content.graph.index_of(concept_id) else {
        return Ok(None);
    };
    let encounter = content
        .encounters
        .iter()
        .find(|encounter| encounter.id == encounter_id)
        .cloned()
        .unwrap_or_else(|| content.encounter_for_concept(concept_id));
    Ok(Some(SavedOffer {
        concept,
        encounter,
        title,
        seed,
        pos,
    }))
}
