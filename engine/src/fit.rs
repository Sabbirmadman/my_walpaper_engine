//! How a thing sits among others: what it is inside of, how far it is above
//! the ground, and whether it lies on it. The placing of things and the checker
//! both ask here, so they agree on what is wrong.

use bevy::{math::Affine3A, prelude::*};

use crate::{
    shell::{Sheet, Shell, Spot, beyond},
    soil::Soil,
    solids::Inside,
};

/// Things this near are touching.
pub const TOUCH: f32 = 0.03;
/// Stones may lean into each other a little, as they do where they are worn.
pub const LEAN: f32 = 0.03;
/// A leaf may brush a stone, no more.
pub const BRUSH: f32 = 0.03;

/// How far a point is above the ground, below zero inside of it. None beside
/// the ground.
pub fn above(soil: &Soil, at: Vec3) -> Option<f32> {
    let part = (at - soil.low()) / soil.cell;
    let size = soil.size().as_vec3();
    if part.xz().cmplt(Vec2::ONE).any() || part.xz().cmpgt(size.xz() - 2.0).any() || part.y < 1.0 {
        return None;
    }
    let near = if part.y < size.y - 2.0 { soil.distance(at) } else { f32::MAX };
    // Further away than the grid knows, the height will do.
    if near.abs() < 2.5 * soil.cell {
        return Some(near);
    }
    let up = at.y - soil.height(at.x, at.z);
    Some(if near > 0.0 { up.max(2.5 * soil.cell) } else { up.min(-2.5 * soil.cell) })
}

/// Spots that are inside of something.
#[derive(Default)]
pub struct Deep {
    pub most: f32,
    pub area: f32,
    /// Where each of them would come out.
    pub out: Vec<Vec3>,
    /// The deepest one.
    pub at: Vec3,
}

impl Deep {
    pub fn add(&mut self, spot: &Spot, deep: f32, out: Vec3) {
        if deep > self.most {
            (self.most, self.at) = (deep, spot.at);
        }
        self.area += spot.area;
        self.out.push(out);
    }

    /// Seen from outside it is about as large as this.
    pub fn size(&self) -> f32 {
        (self.area.sqrt() * self.most).sqrt()
    }
}

/// Something with a root or a foot, in its place.
#[derive(Clone, Copy)]
pub struct Rooted {
    pub root: Vec3,
    /// The way it grows.
    pub up: Vec3,
    /// From corner to corner.
    pub size: f32,
    /// How far it reaches along `up`.
    pub tall: f32,
}

impl Rooted {
    pub fn new(place: &Affine3A, spots: &[Spot]) -> Self {
        let root = Vec3::from(place.translation);
        let up = place.transform_vector3(Vec3::Y).normalize_or(Vec3::Y);
        let (low, high) = bounds(spots);
        let tall = spots.iter().map(|spot| (spot.at - root).dot(up)).fold(0.0, f32::max);
        Self { root, up, size: low.distance(high), tall }
    }

    /// Whether this is where it grows out of something.
    pub fn is_root(&self, at: Vec3) -> bool {
        at.distance(self.root) < 0.15 * self.size
    }

    /// Whether this may be in the ground: roots and stems.
    fn is_stem(&self, at: Vec3) -> bool {
        let from = at - self.root;
        from.dot(self.up) < 0.25 * self.tall && from.length() < 0.35 * self.size
    }
}

pub fn bounds(spots: &[Spot]) -> (Vec3, Vec3) {
    let start = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    spots.iter().fold(start, |(low, high), spot| (low.min(spot.at), high.max(spot.at)))
}

pub fn area(spots: &[Spot]) -> f32 {
    spots.iter().map(|spot| spot.area).sum::<f32>().max(1e-9)
}

/// Spots of something that are inside a shell, leaving out its root.
pub fn clip<'a>(shell: &Shell, spots: impl Iterator<Item = &'a Spot>, plant: Option<&Rooted>) -> Deep {
    let mut deep = Deep::default();
    for spot in spots.filter(|spot| plant.is_none_or(|plant| !plant.is_root(spot.at))) {
        if let Some((far, out)) = shell.depth(spot.at) {
            deep.add(spot, far, out);
        }
    }
    deep
}

/// What is around something.
pub struct Near<'a> {
    pub soil: Option<&'a Soil>,
    pub inside: Option<Inside>,
    /// Solid things that are close by.
    pub shells: Vec<&'a Shell>,
}

/// Where the underside of something is in the air, away from what carries it.
pub struct Hanging {
    /// How wide it is.
    pub wide: f32,
    /// How much of that that is.
    pub part: f32,
    /// How far it is above the ground there.
    pub far: f32,
    pub places: Vec<Vec3>,
    /// Where it is held, nearest to its middle, and where that middle is.
    pub held: Option<(Vec3, Vec3)>,
    /// Whether it would fall over.
    pub topples: bool,
}

impl Hanging {
    pub fn is_wrong(&self) -> bool {
        // Pebbles lean on each other with little under them.
        let most = if self.wide < 0.5 { 0.5 } else { 0.3 };
        self.part > most || (self.topples && self.part > 0.1)
    }
}

impl Near<'_> {
    pub fn above(&self, at: Vec3) -> Option<f32> {
        above(self.soil?, at)
    }

    /// How far it is to the nearest thing that can carry something, or below
    /// zero in the ground. At most `reach`.
    pub fn gap(&self, at: Vec3, reach: f32) -> f32 {
        let mut least = self.above(at).unwrap_or(f32::MAX).min(reach);
        for shell in &self.shells {
            if !shell.near(at, at, least.max(0.0)) {
                continue;
            }
            if shell.holds(at) {
                least = least.min(0.0);
            } else if least > 0.0 {
                least = shell.nearest(at, least).map_or(least, |(far, _)| far);
            }
        }
        // The bottom of the tank.
        self.inside.filter(|inside| inside.holds(at)).map_or(least, |inside| least.min(at.y - inside.low.y))
    }

    /// How far something would fall from here.
    pub fn drop(&self, at: Vec3) -> f32 {
        let ground = match (self.above(at), self.soil) {
            (Some(_), Some(soil)) => (at.y - soil.height(at.x, at.z)).max(0.0),
            _ => f32::MAX,
        };
        let floor = self.inside.filter(|inside| inside.holds(at));
        let ground = floor.map_or(ground, |inside| ground.min((at.y - inside.low.y).max(0.0)));
        self.shells
            .iter()
            .filter(|shell| shell.near(at.with_y(at.y.min(shell.high.y)), at, 0.0))
            .filter_map(
                |shell| {
                    if shell.holds(at) { Some(0.0) } else { shell.hit(at, Vec3::NEG_Y, ground.min(9.0)) }
                },
            )
            .fold(ground, f32::min)
    }

    /// What carries a stone or a log is in the middle, or on both sides like
    /// the banks under a bridge. Beyond that its underside is in the air.
    pub fn hanging(&self, spots: &[Spot]) -> Hanging {
        let (low, high) = bounds(spots);
        let holding: Vec<_> =
            spots.iter().filter(|spot| self.gap(spot.at, TOUCH) < TOUCH).map(|spot| spot.at).collect();
        let held: Vec<_> = holding.iter().map(|at| at.xz()).collect();
        let half = (high - low).xz().min_element() / 2.0;
        let under = underside(spots, low, high);
        let open: Vec<_> = under
            .iter()
            .filter_map(|&at| {
                let far = self.drop(at);
                // With nothing below at all it is the floor of everything.
                (far > 0.12 && far < f32::MAX && beyond(&held, at.xz()) > 0.15 * half).then_some((far, at))
            })
            .collect();
        let middle = spots.iter().map(|spot| spot.at * spot.area).sum::<Vec3>() / area(spots);
        let from_middle = |at: &Vec3| at.xz().distance_squared(middle.xz());
        let nearest = holding.iter().copied().min_by(|a, b| from_middle(a).total_cmp(&from_middle(b)));
        let (low, high) = bounds(spots);
        Hanging {
            wide: (high - low).xz().max_element(),
            held: nearest.map(|at| (at, middle)),
            part: open.len() as f32 / under.len().max(1) as f32,
            far: open.iter().map(|(far, _)| far).sum::<f32>() / open.len().max(1) as f32,
            topples: !open.is_empty() && beyond(&held, middle.xz()) > 0.1 * half,
            places: open.into_iter().map(|(_, at)| at).collect(),
        }
    }

    /// Leaves that are in the ground. Roots and stems may be.
    pub fn sunk(&self, spots: &[Spot], plant: Option<&Rooted>) -> Deep {
        let mut deep = Deep::default();
        for spot in spots {
            let Some(far) = self.above(spot.at).filter(|far| *far < 0.0) else { continue };
            if plant.is_none_or(|plant| !plant.is_stem(spot.at)) {
                deep.add(spot, -far, spot.at - Vec3::Y * far);
            }
        }
        deep
    }

    /// The nearest it comes to something it can grow on, around its root. Moss
    /// lies on all of its underside.
    pub fn root_gap(&self, spots: &[Spot], plant: &Rooted, cushion: bool) -> (f32, Vec3) {
        let mut patch: Vec<_> = spots.iter().map(|spot| (spot.at.distance(plant.root), spot.at)).collect();
        patch.sort_by(|a, b| a.0.total_cmp(&b.0));
        let reach = if cushion { 1.0 } else { 0.1 };
        let count = patch.iter().take_while(|(far, _)| *far < reach * plant.size).count().max(8);
        let mut found = (f32::MAX, plant.root);
        for &(_, at) in patch.iter().take(count) {
            let far = self.gap(at, 1.0);
            if far < found.0 {
                found = (far, at);
            }
            if far <= 0.0 {
                break;
            }
        }
        found
    }

    /// The parts of a cushion's rim that don't lie down: how much of the rim,
    /// and each spot with its distance.
    pub fn loose_rim(&self, spots: &[Spot], plant: &Rooted) -> (f32, Vec<(f32, Spot)>) {
        let mut rim: Vec<_> =
            spots.iter().map(|spot| ((spot.at - plant.root).dot(plant.up), *spot)).collect();
        rim.sort_by(|a, b| a.0.total_cmp(&b.0));
        rim.truncate((rim.len() / 5).max(1));
        let count = rim.len();
        let loose: Vec<_> = rim
            .into_iter()
            .map(|(_, spot)| (self.gap(spot.at, 1.0), spot))
            .filter(|(far, _)| *far > 0.1)
            .collect();
        (loose.len() as f32 / count as f32, loose)
    }

    /// How wrong a plant is here: nothing if it stands well. A little stricter
    /// than the checker, which looks at more spots.
    pub fn plant_trouble(&self, spots: &[Spot], plant: &Rooted, cushion: bool, floats: bool) -> f32 {
        let whole = area(spots);
        let mut wrong = 0.0;
        for shell in &self.shells {
            let deep = clip(shell, spots.iter(), Some(plant));
            let part = deep.area / whole;
            if if cushion { part > 0.5 } else { deep.most > 0.5 * BRUSH && part > 0.002 } {
                wrong += part + deep.most;
            }
        }
        let sunk = self.sunk(spots, Some(plant));
        let part = sunk.area / whole;
        if cushion {
            if part > 0.7 {
                wrong += part;
            }
            wrong += (self.loose_rim(spots, plant).0 - 0.18).max(0.0);
        } else if sunk.most > 0.04 && part > 0.03 {
            wrong += part + sunk.most;
        }
        if !floats {
            wrong += (self.root_gap(spots, plant, cushion).0 - 0.6 * TOUCH).max(0.0);
        }
        wrong
    }
}

/// The lowest spot over each part of the ground that is under a thing.
fn underside(spots: &[Spot], low: Vec3, high: Vec3) -> Vec<Vec3> {
    const CELLS: usize = 8;
    let mut lowest: Vec<Option<Vec3>> = vec![None; CELLS * CELLS];
    let size = (high - low).max(Vec3::splat(1e-6));
    for spot in spots {
        let part = ((spot.at - low) / size * CELLS as f32).max(Vec3::ZERO).as_uvec3();
        let cell = &mut lowest[(part.z as usize).min(CELLS - 1) * CELLS + (part.x as usize).min(CELLS - 1)];
        if cell.is_none_or(|old| spot.at.y < old.y) {
            *cell = Some(spot.at);
        }
    }
    lowest.into_iter().flatten().collect()
}

/// Whether something soft is low and covers the ground under it, as moss does.
pub fn is_cushion(spots: &[Spot], up: Vec3) -> bool {
    let (east, south) = up.any_orthonormal_pair();
    let middle = spots.iter().map(|spot| spot.at).sum::<Vec3>() / spots.len().max(1) as f32;
    let seen = |at: Vec3| Vec3::new((at - middle).dot(east), (at - middle).dot(up), (at - middle).dot(south));
    let (mut low, mut high) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
    for spot in spots {
        let at = seen(spot.at);
        (low, high) = (low.min(at), high.max(at));
    }
    let size = high - low;
    if spots.len() < 200 || size.y > 0.45 * size.x.min(size.z) {
        return false;
    }
    const CELLS: usize = 10;
    let mut covered = [false; CELLS * CELLS];
    for spot in spots {
        let part = ((seen(spot.at) - low) / size.max(Vec3::splat(1e-6)) * CELLS as f32).as_uvec3();
        covered[(part.z as usize).min(CELLS - 1) * CELLS + (part.x as usize).min(CELLS - 1)] = true;
    }
    // A full round one covers 78% of the square around it.
    covered.iter().filter(|&&one| one).count() as f32 > 0.62 * (CELLS * CELLS) as f32
}

/// Spots of several sheets, in their place.
pub fn spots(sheets: &[Sheet], count: usize) -> Vec<Spot> {
    let whole: f32 = sheets.iter().map(Sheet::area).sum::<f32>().max(1e-9);
    sheets
        .iter()
        .flat_map(|sheet| sheet.spots((count as f32 * sheet.area() / whole).ceil() as usize))
        .collect()
}

/// Moves spots to where a thing is.
pub fn moved(spots: &[Spot], place: &Affine3A) -> Vec<Spot> {
    let grown = place.matrix3.determinant().abs().powf(2.0 / 3.0);
    spots.iter().map(|spot| Spot { at: place.transform_point3(spot.at), area: spot.area * grown }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        scene::{Hill, Terrain},
        shell::tests::cube,
    };

    fn slope() -> Soil {
        let hills = vec![Hill { at: [-2.0, 0.0], radius: 3.0, height: 1.5 }];
        let terrain = Terrain {
            size: [6.0, 4.0],
            round: false,
            height: 0.6,
            hills,
            streams: vec![],
            shelves: vec![],
            rough: 0.0,
            seed: 1,
        };
        Soil::new("ground", &terrain, Vec3::ZERO)
    }

    fn near<'a>(soil: &'a Soil, shells: Vec<&'a Shell>) -> Near<'a> {
        Near { soil: Some(soil), inside: None, shells }
    }

    #[test]
    fn the_ground_is_known_near_and_far() {
        let soil = slope();
        let top = soil.height(2.5, 1.0);
        for off in [-0.4, -0.05, 0.05, 0.9, 4.0] {
            let found = above(&soil, Vec3::new(2.5, top + off, 1.0)).unwrap();
            assert!((found - off).abs() < 0.03, "{off}: {found}");
        }
        assert!(above(&soil, Vec3::new(5.0, 1.0, 0.0)).is_none(), "beside the ground");
    }

    #[test]
    fn a_stone_over_an_edge_hangs_and_a_bridge_does_not() {
        let soil = slope();
        let flat = soil.height(2.5, 0.0);
        let shell = |at: Vec3, size| Shell::new(cube(at, size));
        let at = |x: f32, up: f32| Vec3::new(x, flat + up, 0.0);
        let left = shell(at(1.5, 0.3), 0.6);
        let right = shell(at(2.5, 0.3), 0.6);
        let mut plank = cube(Vec3::ZERO, 1.0);
        for point in &mut plank.points {
            *point = *point * Vec3::new(1.4, 0.1, 0.4) + at(2.0, 0.65);
        }
        let spots = plank.spots(2000);
        assert!(!near(&soil, vec![&left, &right]).hanging(&spots).is_wrong(), "a bridge");
        let one = near(&soil, vec![&left]).hanging(&spots);
        assert!(one.is_wrong() && one.topples && (one.far - 0.6).abs() < 0.05, "{} {}", one.part, one.far);
    }

    #[test]
    fn plants_are_only_wrong_where_leaves_meet_stone_or_soil() {
        let soil = slope();
        let foot = Vec3::new(2.5, soil.height(2.5, 0.0), 0.0);
        let place = Affine3A::from_translation(foot);
        // A stem with one wide leaf on top.
        let mut leaf = cube(Vec3::ZERO, 1.0);
        for point in &mut leaf.points {
            *point = *point * Vec3::new(0.8, 0.02, 0.2) + Vec3::Y * 0.5;
        }
        let mut stem = cube(Vec3::ZERO, 1.0);
        for point in &mut stem.points {
            *point = *point * Vec3::new(0.03, 0.55, 0.03) + Vec3::Y * 0.24;
        }
        let spots = moved(&spots(&[leaf, stem], 2000), &place);
        let plant = Rooted::new(&place, &spots);
        let trouble = |shells: Vec<&Shell>| near(&soil, shells).plant_trouble(&spots, &plant, false, false);
        assert_eq!(trouble(vec![]), 0.0);
        let beside = Shell::new(cube(foot + Vec3::new(0.8, 0.3, 0.0), 0.6));
        assert_eq!(trouble(vec![&beside]), 0.0);
        let through = Shell::new(cube(foot + Vec3::new(0.5, 0.3, 0.0), 0.6));
        assert!(trouble(vec![&through]) > 0.05);
        let high = Affine3A::from_translation(foot + Vec3::Y * 0.2);
        let lifted: Vec<_> = spots.iter().map(|spot| Spot { at: spot.at + Vec3::Y * 0.2, ..*spot }).collect();
        let plant = Rooted::new(&high, &lifted);
        assert!(near(&soil, vec![]).plant_trouble(&lifted, &plant, false, false) > 0.05, "in the air");
    }
}
