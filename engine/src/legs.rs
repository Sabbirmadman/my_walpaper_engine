//! Feet that find the ground. An animation knows only level ground. After it has
//! posed an animal, every foot looks for what is really under it: it stays put
//! while it carries weight, the leg bends to reach, and the body sinks or rises
//! to where all of them can.

use bevy::{app::AnimationSystems, prelude::*, transform::TransformSystems};

use crate::{
    physics::{FIXED, LOOSE, Physics},
    roam::Roamer,
};

pub struct LegsPlugin;

impl Plugin for LegsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, stand.after(AnimationSystems).before(TransformSystems::Propagate));
    }
}

/// On an animal, for the legs of its model.
#[derive(Component)]
pub struct Legs {
    model: Entity,
    /// Where the model is in the animal without any correction.
    place: Transform,
    legs: Vec<Leg>,
    /// How far the body is moved up or down.
    drop: f32,
}

struct Leg {
    /// The joints of the hip or knee above, the one in between, and the foot.
    joints: [Entity; 3],
    /// How high the foot joint is above its sole.
    sole: f32,
    /// Where it stands while it carries weight.
    held: Option<Vec3>,
    /// The present correction, which changes smoothly.
    off: Vec3,
    lean: Quat,
}

impl Legs {
    /// `feet` are the joints at the end of each leg. The two above belong to it.
    pub fn new(
        model: Entity,
        place: Transform,
        feet: impl Iterator<Item = Entity>,
        parents: &Query<&ChildOf>,
    ) -> Self {
        let up = |joint: Entity| parents.get(joint).ok().map(ChildOf::parent);
        let legs = feet
            .filter_map(|foot| {
                let lower = up(foot)?;
                Some(Leg {
                    joints: [up(lower)?, lower, foot],
                    sole: f32::MAX,
                    held: None,
                    off: Vec3::ZERO,
                    lean: Quat::IDENTITY,
                })
            })
            .collect();
        Self { model, place, legs, drop: 0.0 }
    }
}

/// Where a joint is, from its own place and everything it hangs on.
pub fn whole(
    joint: Entity,
    owner: Entity,
    parents: &Query<&ChildOf>,
    places: &Query<&mut Transform>,
) -> Option<GlobalTransform> {
    let mut place = GlobalTransform::from(*places.get(joint).ok()?);
    let mut now = joint;
    while now != owner {
        now = parents.get(now).ok()?.parent();
        place = GlobalTransform::from(*places.get(now).ok()?) * place;
    }
    Some(place)
}

pub fn stand(
    mut animals: Query<(Entity, &Roamer, &mut Legs)>,
    parents: Query<&ChildOf>,
    mut places: Query<&mut Transform>,
    physics: Option<Res<Physics>>,
    time: Res<Time>,
) {
    let Some(physics) = physics else { return };
    let seconds = time.delta_secs().min(0.1);
    let quick = 1.0 - (-16.0 * seconds).exp();
    for (owner, roamer, mut legs) in &mut animals {
        let Ok(&body) = places.get(owner) else { continue };
        let stands = roamer.stands();
        let legs = &mut *legs;
        // As the animation has it, on level ground.
        if let Ok(mut model) = places.get_mut(legs.model) {
            *model = legs.place;
        }
        let up = body.rotation * Vec3::Y;
        let mut wanted = Vec::with_capacity(legs.legs.len());
        for leg in &mut legs.legs {
            let [Some(a), Some(b), Some(c)] = leg.joints.map(|joint| whole(joint, owner, &parents, &places))
            else {
                wanted.push(None);
                continue;
            };
            let long = a.translation().distance(b.translation()) + b.translation().distance(c.translation());
            let foot = c.translation();
            let above = (foot - body.translation).dot(up);
            leg.sole = (leg.sole + 0.02 * long * seconds).min(above).max(0.0);
            if !stands {
                leg.held = None;
                wanted.push(None);
                continue;
            }
            let lifted = above - leg.sole;
            let reach = long * 0.8;
            let near = leg.held.filter(|_| lifted < long * 0.1).unwrap_or(foot);
            let look = Vec3::new(near.x, foot.y + reach, near.z);
            let Some(ground) = physics.below(look, reach * 2.0, FIXED | LOOSE) else {
                leg.held = None;
                wanted.push(None);
                continue;
            };
            let mut to = foot.with_y(ground.height + leg.sole * up.y + lifted);
            if lifted < long * 0.1 {
                // It carries weight now, so it stays where it came down, until
                // the body has moved too far away from it.
                let held = *leg.held.get_or_insert(to);
                if held.xz().distance(to.xz()) < long * 0.35 {
                    (to.x, to.z) = (held.x, held.z);
                } else {
                    leg.held = Some(to);
                }
            } else {
                leg.held = None;
            }
            let flat = (1.0 - lifted / (long * 0.3)).clamp(0.0, 1.0);
            let lean = Quat::from_rotation_arc(up, ground.up);
            wanted.push(Some((to - foot, Quat::IDENTITY.slerp(lean, flat * 0.8), long)));
        }

        // The body goes to the middle of what its feet need.
        let rises = || wanted.iter().flatten().map(|(off, ..)| off.y);
        let long = wanted.iter().flatten().map(|(.., long)| *long).fold(f32::MAX, f32::min);
        let drop = if rises().next().is_some() {
            let (low, high) = (rises().fold(f32::MAX, f32::min), rises().fold(f32::MIN, f32::max));
            // Rather too low than with a foot in the air.
            (low * 0.65 + high * 0.35).clamp(-long * 0.4, long * 0.4)
        } else {
            0.0
        };
        legs.drop += (drop - legs.drop) * quick;
        if let Ok(mut model) = places.get_mut(legs.model) {
            model.translation += body.rotation.inverse() * (Vec3::Y * legs.drop) / body.scale;
        }

        for (leg, wanted) in legs.legs.iter_mut().zip(wanted) {
            let (off, lean) = wanted
                .map_or((Vec3::ZERO, Quat::IDENTITY), |(off, lean, _)| (off - Vec3::Y * legs.drop, lean));
            leg.off += (off - leg.off) * quick;
            leg.lean = leg.lean.slerp(lean, quick);
            if leg.off.length_squared() < 1e-9 && leg.lean.angle_between(Quat::IDENTITY) < 0.01 {
                continue;
            }
            let [Some(a), Some(b), Some(c)] = leg.joints.map(|joint| whole(joint, owner, &parents, &places))
            else {
                continue;
            };
            let [turn_a, turn_b] =
                bend([a, b, c].map(|place| place.translation()), c.translation() + leg.off);
            let Some(root) = parents
                .get(leg.joints[0])
                .ok()
                .and_then(|parent| whole(parent.parent(), owner, &parents, &places))
            else {
                continue;
            };
            let new_a = turn_a * a.rotation();
            let new_b = turn_b * b.rotation();
            let new_c = leg.lean * c.rotation();
            let turned =
                [root.rotation().inverse() * new_a, new_a.inverse() * new_b, new_b.inverse() * new_c];
            for (joint, turned) in leg.joints.into_iter().zip(turned) {
                if let Ok(mut place) = places.get_mut(joint)
                    && turned.is_finite()
                {
                    place.rotation = turned.normalize();
                }
            }
        }
    }
}

/// How the two upper joints of a leg have to turn so that its foot comes to
/// `to`, or as near as it can. The knee keeps pointing the way it does.
fn bend([a, b, c]: [Vec3; 3], to: Vec3) -> [Quat; 2] {
    let (upper, lower) = (a.distance(b), b.distance(c));
    let (short, long) = ((upper - lower).abs() * 1.01 + 1e-5, (upper + lower) * 0.998);
    let far = a.distance(to).clamp(short, long);
    let angle = |one: Vec3, other: Vec3| {
        one.normalize_or_zero().dot(other.normalize_or_zero()).clamp(-1.0, 1.0).acos()
    };
    let between = |side: f32, other: f32, across: f32| {
        ((side * side + other * other - across * across) / (2.0 * side * other).max(1e-9))
            .clamp(-1.0, 1.0)
            .acos()
    };
    let axis = (c - a).cross(b - a).normalize_or((c - a).any_orthogonal_vector().normalize_or(Vec3::X));
    let hip = between(upper, far, lower) - angle(c - a, b - a);
    let knee = between(upper, lower, far) - angle(a - b, c - b);
    let aim = Quat::from_rotation_arc((c - a).normalize_or(Vec3::Y), (to - a).normalize_or(Vec3::Y));
    let first = aim * Quat::from_axis_angle(axis, hip);
    [first, first * Quat::from_axis_angle(axis, knee)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn foot_after(joints: [Vec3; 3], to: Vec3) -> (Vec3, Vec3) {
        let [a, b, c] = joints;
        let [upper, lower] = bend(joints, to);
        let knee = a + upper * (b - a);
        (knee, knee + lower * (c - b))
    }

    #[test]
    fn a_foot_reaches_where_it_should() {
        let leg = [Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.1, 0.55, 0.25), Vec3::new(0.0, 0.0, 0.05)];
        for to in [Vec3::new(0.0, 0.2, 0.1), Vec3::new(0.15, -0.02, 0.0), Vec3::new(-0.2, 0.3, 0.3), leg[2]] {
            let (knee, foot) = foot_after(leg, to);
            assert!(foot.distance(to) < 1e-3, "{foot} instead of {to}");
            // Bones don't stretch.
            assert!((knee.distance(leg[0]) - leg[1].distance(leg[0])).abs() < 1e-4);
        }
    }

    #[test]
    fn a_foot_that_is_too_far_away_is_only_pointed_at() {
        let leg = [Vec3::Y, Vec3::new(0.0, 0.5, 0.2), Vec3::ZERO];
        let (_, foot) = foot_after(leg, Vec3::new(0.0, -3.0, 0.0));
        assert!(foot.x.abs() < 1e-3 && foot.z.abs() < 1e-3 && foot.y < 0.0, "{foot}");
    }
}
