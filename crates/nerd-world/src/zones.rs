//! Island geography. Coordinates are metres; the Archive is below the Observatory.
use nerd_math::DVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ZoneId {
    LandingCove,
    BasecampBernoulli,
    PendulumHall,
    TuringAnnex,
    EulerObservatory,
    KeplerReserve,
    FourierGreenhouses,
    CarnotSprings,
    TheArchive,
    TheFloeSea,
}
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    pub id: ZoneId,
    pub name: &'static str,
    pub center: (f64, f64),
    pub radius: f64,
}
pub const ZONES: [Zone; 10] = [
    Zone {
        id: ZoneId::LandingCove,
        name: "Landing Cove",
        center: (0.0, -260.0),
        radius: 80.0,
    },
    Zone {
        id: ZoneId::BasecampBernoulli,
        name: "Basecamp Bernoulli",
        center: (0.0, -130.0),
        radius: 85.0,
    },
    Zone {
        id: ZoneId::PendulumHall,
        name: "Pendulum Hall",
        center: (-130.0, -40.0),
        radius: 70.0,
    },
    Zone {
        id: ZoneId::TuringAnnex,
        name: "Turing Annex",
        center: (-150.0, 100.0),
        radius: 65.0,
    },
    Zone {
        id: ZoneId::EulerObservatory,
        name: "Euler Observatory",
        center: (0.0, 85.0),
        radius: 80.0,
    },
    Zone {
        id: ZoneId::KeplerReserve,
        name: "Kepler Reserve",
        center: (150.0, 80.0),
        radius: 85.0,
    },
    Zone {
        id: ZoneId::FourierGreenhouses,
        name: "Fourier Greenhouses",
        center: (145.0, -100.0),
        radius: 65.0,
    },
    Zone {
        id: ZoneId::CarnotSprings,
        name: "Carnot Springs",
        center: (70.0, 220.0),
        radius: 65.0,
    },
    Zone {
        id: ZoneId::TheArchive,
        name: "The Archive",
        center: (0.0, 85.0),
        radius: 80.0,
    },
    Zone {
        id: ZoneId::TheFloeSea,
        name: "The Floe Sea",
        center: (0.0, 400.0),
        radius: f64::INFINITY,
    },
];
pub const SPAWN: DVec3 = DVec3::new(0.0, 1.0, -275.0);
pub const ARCHIVE_ENTRANCE: DVec3 = DVec3::new(0.0, 0.0, 40.0);
/// World-space origin of underground hall (0, 0).
pub const ARCHIVE_ORIGIN: DVec3 = DVec3::new(0.0, -30.0, 85.0);
pub fn at_archive_entrance(pos: DVec3) -> bool {
    pos.is_finite() && (pos.x - ARCHIVE_ENTRANCE.x).hypot(pos.z - ARCHIVE_ENTRANCE.z) <= 3.0
}
#[derive(Clone, Copy, Debug)]
pub struct MarginSite {
    pub zone: ZoneId,
    pub x: f64,
    pub z: f64,
}
pub const MARGIN_SITES: [MarginSite; 8] = [
    MarginSite {
        zone: ZoneId::LandingCove,
        x: 12.0,
        z: -260.0,
    },
    MarginSite {
        zone: ZoneId::BasecampBernoulli,
        x: 12.0,
        z: -130.0,
    },
    MarginSite {
        zone: ZoneId::PendulumHall,
        x: -118.0,
        z: -40.0,
    },
    MarginSite {
        zone: ZoneId::TuringAnnex,
        x: -138.0,
        z: 100.0,
    },
    MarginSite {
        zone: ZoneId::EulerObservatory,
        x: 12.0,
        z: 85.0,
    },
    MarginSite {
        zone: ZoneId::KeplerReserve,
        x: 162.0,
        z: 80.0,
    },
    MarginSite {
        zone: ZoneId::FourierGreenhouses,
        x: 157.0,
        z: -100.0,
    },
    MarginSite {
        zone: ZoneId::CarnotSprings,
        x: 82.0,
        z: 220.0,
    },
];
pub fn zone_at(x: f64, z: f64, in_archive: bool) -> ZoneId {
    if in_archive {
        return ZoneId::TheArchive;
    }
    if x.hypot(z) > 340.0 {
        return ZoneId::TheFloeSea;
    }
    ZONES[..8]
        .iter()
        .min_by(|a, b| {
            ((x - a.center.0).hypot(z - a.center.1) / a.radius)
                .total_cmp(&((x - b.center.0).hypot(z - b.center.1) / b.radius))
        })
        .map_or(ZoneId::LandingCove, |v| v.id)
}
