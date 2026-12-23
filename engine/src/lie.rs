//! Lets soft things that lie on the ground, such as cushions of moss, fit the
//! ground they lie on. Only their middle was looked at once, and then a large
//! cushion stuck out over the edge of a ledge like a plate.

use bevy::prelude::*;

/// How many ways out from the middle are looked at.
const WAYS: usize = 20;
/// The rings that are looked at, as parts of the way to the rim. The last is a
/// little outside of it, because a drawn edge is rounder than the real one.
const RINGS: [f32; 4] = [0.35, 0.65, 0.9, 1.06];
/// A rim this far above the ground is hidden by its own leaves.
const SLACK: f32 = 0.02;
/// The part of its height that a cushion may sink, to follow round ground.
const SINK: f32 = 0.3;
/// The steepest ground that holds a cushion: about 55 degrees. On a rock face
/// it would look like a ball that was thrown there.
const STEEPEST: f32 = 0.57;
/// It gets no smaller than this part of the size it should have.
const SMALLEST: f32 = 0.35;

/// The underside of something: how far it reaches in each direction.
struct Underside {
    reach: [f32; WAYS],
    height: f32,
}

impl Underside {
    fn of(points: &[Vec3]) -> Option<Self> {
        let height = points.iter().map(|at| at.y).fold(0.0, f32::max);
        let mut reach = [0.0_f32; WAYS];
        for at in points {
            let around = at.z.atan2(at.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
            let way = (around * WAYS as f32).round() as usize % WAYS;
            reach[way] = reach[way].max(at.xz().length());
        }
        (height > 0.0 && reach.iter().any(|&far| far > 0.0)).then_some(Self { reach, height })
    }

    /// The middle, and then ring after ring.
    fn spots(&self) -> impl Iterator<Item = Vec3> + '_ {
        let rings = RINGS.iter().flat_map(move |ring| {
            self.reach.iter().enumerate().map(move |(way, far)| {
                let around = way as f32 / WAYS as f32 * std::f32::consts::TAU;
                Vec3::new(around.cos(), 0.0, around.sin()) * far * ring
            })
        });
        std::iter::once(Vec3::ZERO).chain(rings)
    }
}

/// The plane that is nearest to some points: its height at `middle`, and the
/// way up from it.
fn plane(points: impl Iterator<Item = Vec3>, middle: Vec3) -> Option<(f32, Vec3)> {
    let (mut square, mut side) = (Mat3::ZERO, Vec3::ZERO);
    for at in points {
        let row = Vec3::new(at.x - middle.x, at.z - middle.z, 1.0);
        square += Mat3::from_cols(row * row.x, row * row.y, row * row.z);
        side += row * at.y;
    }
    if square.determinant().abs() < 1e-12 {
        return None;
    }
    let found = square.inverse() * side;
    Some((found.z, Vec3::new(-found.x, 1.0, -found.y).normalize()))
}

/// How far the rim is above the ground where that is worst.
pub fn gap(points: &[Vec3], at: Transform, ground: impl Fn(f32, f32) -> Option<f32>) -> f32 {
    let Some(underside) = Underside::of(points) else { return 0.0 };
    let over = |spot: Vec3| ground(spot.x, spot.z).map_or(0.0, |height| spot.y - height);
    underside.spots().map(|spot| over(at.transform_point(spot))).fold(0.0, f32::max)
}

/// Lays something on the ground so that no part of its rim hangs in the air. It
/// leans with the ground, moves away from an edge, and gets smaller if there is
/// still no room. `raise` is how far above the ground its underside belongs.
/// `ground` has no height where nothing should lie, such as in a stream.
pub fn lie(
    points: &[Vec3],
    start: Transform,
    raise: f32,
    ground: impl Fn(f32, f32) -> Option<f32>,
) -> Option<Transform> {
    let underside = Underside::of(points)?;
    let mut at = start;
    let level_it = |at: &mut Transform, up: Vec3| {
        at.rotation = Quat::from_rotation_arc(at.rotation * Vec3::Y, up) * at.rotation;
    };
    level_it(&mut at, Vec3::Y);
    let wide = |at: &Transform| underside.reach.iter().fold(0.0_f32, |a, &b| a.max(b)) * at.scale.x;
    let mut climbs = 0;
    for turn in 0..18 {
        let middle = at.translation;
        ground(middle.x, middle.z)?;
        let below: Vec<(Vec3, Option<f32>)> = underside
            .spots()
            .map(|spot| at.transform_point(spot))
            .map(|spot| (spot, ground(spot.x, spot.z)))
            .collect();
        // From the ground near the middle outwards, as far as that goes on.
        let known = || below.iter().filter_map(|&(spot, height)| Some(spot.with_y(height?)));
        let near = below.iter().take(1 + WAYS).filter_map(|&(spot, height)| Some(spot.with_y(height?)));
        let (mut level, mut up) = plane(near, middle)?;
        let deep = underside.height * at.scale.y * SINK;
        for _ in 0..3 {
            let flat = |spot: Vec3| level - (up.x * (spot.x - middle.x) + up.z * (spot.z - middle.z)) / up.y;
            let goes_on: Vec<_> =
                known().filter(|&spot| (flat(spot) - spot.y).abs() < deep + SLACK).collect();
            let Some(better) = plane(goes_on.into_iter(), middle) else { break };
            (level, up) = better;
        }
        if up.y < STEEPEST {
            // It is on an edge, or on a rock face. There may be room above.
            climbs += 1;
            if climbs > 5 {
                return None;
            }
            level_it(&mut at, Vec3::Y);
            at.translation -= up.with_y(0.0).normalize_or_zero() * wide(&at) * 0.2;
            continue;
        }
        level_it(&mut at, up);
        at.translation.y = level + raise;

        let gaps: Vec<(Vec3, f32)> = underside
            .spots()
            .zip(&below)
            .map(|(spot, _)| at.transform_point(spot))
            .map(|spot| (spot, ground(spot.x, spot.z).map_or(f32::MAX, |height| (spot.y - height) * up.y)))
            .collect();
        let allowed = deep + SLACK;
        let sink = gaps.iter().map(|gap| gap.1).filter(|&gap| gap < allowed).fold(SLACK, f32::max) - SLACK;
        at.translation -= up * sink;
        let mut aside = Vec3::ZERO;
        let mut hanging = 0;
        for (spot, _) in gaps.iter().filter(|gap| gap.1 >= allowed) {
            aside -= (*spot - at.translation).with_y(0.0).normalize_or_zero();
            hanging += 1;
        }
        if hanging == 0 {
            return Some(at);
        }
        let reach = wide(&at);
        at.translation += aside / hanging as f32 * reach * 0.2;
        // First it only moves.
        if turn > 3 {
            at.scale *= 0.9;
        }
        if at.scale.x < start.scale.x * SMALLEST {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A round cushion, half a unit wide.
    fn cushion() -> Vec<Vec3> {
        let rim = (0..40).map(|i| Quat::from_rotation_y(i as f32 * 0.157) * Vec3::X * 0.25);
        rim.chain([Vec3::Y * 0.16]).collect()
    }

    /// The largest gap under the rim.
    fn rim(at: Transform, ground: impl Fn(f32, f32) -> Option<f32>) -> f32 {
        let gaps = cushion().into_iter().filter(|point| point.y == 0.0).map(|point| {
            let point = at.transform_point(point);
            ground(point.x, point.z).map_or(f32::MAX, |height| point.y - height)
        });
        gaps.fold(f32::MIN, f32::max)
    }

    #[test]
    fn nothing_hangs_over_the_edge_of_a_ledge() {
        let ledge = |x: f32, _: f32| Some(if x < 0.0 { 1.0 } else { 0.0 });
        for x in [-0.3, -0.2, -0.1, -0.02] {
            let start = Transform::from_xyz(x, 1.0, 0.0).with_scale(Vec3::splat(1.4));
            assert!(rim(start, ledge) > 0.9);
            let at = lie(&cushion(), start, -0.02, ledge).expect("there is room on the ledge");
            assert!(rim(at, ledge) < 0.03, "{at:?}");
            assert!(at.scale.x > 1.0, "it only had to move: {at:?}");
            assert!((at.rotation * Vec3::Y).y > 0.99, "the ledge is flat: {at:?}");
        }
    }

    #[test]
    fn a_narrow_ledge_gets_a_small_cushion() {
        let beam = |x: f32, _: f32| Some(if x.abs() < 0.2 { 1.0 } else { 0.0 });
        let start = Transform::from_xyz(0.05, 1.0, 0.0).with_scale(Vec3::splat(1.4));
        let at = lie(&cushion(), start, -0.02, beam).expect("a small one fits");
        assert!(rim(at, beam) < 0.03 && at.scale.x < 0.85, "{at:?}");
        let thread = |x: f32, _: f32| Some(if x.abs() < 0.04 { 1.0 } else { 0.0 });
        let start = Transform::from_xyz(0.0, 1.0, 0.0).with_scale(Vec3::splat(1.4));
        assert!(lie(&cushion(), start, -0.02, thread).is_none());
    }

    #[test]
    fn it_leans_with_a_slope_and_sinks_into_a_hilltop() {
        let slope = |x: f32, _: f32| Some(1.0 + x * 0.6);
        let start = Transform::from_xyz(0.3, 1.0, 0.2);
        let at = lie(&cushion(), start, 0.0, slope).expect("a slope is no edge");
        let up = at.rotation * Vec3::Y;
        assert!(up.distance(Vec3::new(-0.6, 1.0, 0.0).normalize()) < 0.01, "{up}");
        assert!(rim(at, slope) < 0.03 && at.scale == start.scale);
        let hill = |x: f32, z: f32| Some(1.0 - (x * x + z * z) * 0.8);
        let at = lie(&cushion(), Transform::from_xyz(0.0, 1.0, 0.0), 0.0, hill).expect("it sinks");
        assert!(rim(at, hill) < 0.04 && at.scale.x == 1.0, "{at:?}");
    }

    #[test]
    fn a_rock_face_stays_bare() {
        let face = |x: f32, _: f32| Some(1.0 + x * 4.0);
        assert!(lie(&cushion(), Transform::from_xyz(0.0, 1.0, 0.0), 0.0, face).is_none());
    }

    #[test]
    fn it_stays_out_of_a_stream() {
        let bank = |x: f32, _: f32| (x < 0.0).then_some(1.0);
        let at = lie(&cushion(), Transform::from_xyz(-0.1, 1.0, 0.0), 0.0, bank).expect("the bank is wide");
        assert!(rim(at, bank) < 0.03);
    }

    #[test]
    fn moss_fits_the_ground_of_a_real_scene() {
        use crate::{
            scene::{Scene, Shape},
            shapes::Random,
            soil::Soil,
        };
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("scenes/forest-pool.json");
        let scene = Scene::load(&file).expect("the scene is valid");
        let land = scene.objects.iter().find_map(|object| match &object.shape {
            Shape::Terrain(terrain) => Some((terrain, object.position)),
            _ => None,
        });
        let (terrain, middle) = land.expect("it has ground");
        let soil = Soil::new("bank", terrain, middle);
        let ground = |x: f32, z: f32| (!soil.is_bed(x, z)).then(|| soil.height(x, z));
        let mut random = Random::new(7);
        let mut laid = 0;
        for _ in 0..1000 {
            let half = Vec2::from(terrain.size) * 0.45;
            let (x, z) = (random.between(-half.x, half.x), random.between(-half.y, half.y));
            let start = Transform::from_xyz(middle.x + x, 0.0, middle.z + z);
            let start = start.with_scale(Vec3::splat(random.between(0.6, 1.6)));
            let Some(at) = lie(&cushion(), start, -0.02, ground) else { continue };
            laid += 1;
            let over = gap(&cushion(), at, ground);
            assert!(over < 0.08, "{over} at {at:?}");
        }
        assert!(laid > 700, "only {laid} of 1000 found a place");
    }
}
