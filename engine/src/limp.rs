//! Legs that go limp. While an animal falls without having leapt, or when
//! something hits it, its body and legs are left to physics: each part is a
//! body of its own, and joints with limits hold them together and draw them
//! softly to how they were. When it has come to rest it gathers itself, gets up
//! and goes on. Nothing of this exists for an animal that is on its feet.
//!
//! Joints that pull towards a pose instead of hanging loose, and a short blend
//! back into the animation, are the usual way; see D. Zordan and J. Hodgins,
//! "Motion Capture-Driven Simulations that Hit and React" (2002).

use bevy::{platform::collections::HashMap, prelude::*, transform::TransformSystems};
use rapier3d::prelude::{
    ColliderBuilder, JointAxis, MotorModel, Pose, RigidBodyBuilder, RigidBodyHandle, SphericalJointBuilder,
};

use crate::{
    legs::{self, Legs},
    physics::{ANIMAL, FIXED, LOOSE, Physics, WALL, groups},
    roam::Roamer,
    water::Pool,
    world::Open,
};

/// How strongly joints are drawn back to the pose, and how much they are
/// damped. This is weak: just enough to look alive.
const PULL: f32 = 90.0;
const DAMPING: f32 = 9.0;

/// How far hips and knees turn from the pose, in radians.
const HIP: f32 = 0.8;
const KNEE: f32 = 0.9;

/// Seconds in which it gathers itself.
const GETS_UP: f32 = 0.45;

/// It doesn't lie there longer than this, whatever happens.
const LONGEST: f32 = 6.0;

struct Doll {
    /// The version of the scene its bodies are in.
    scene: u32,
    own: RigidBodyHandle,
    /// The model's root, seen from the middle of the body.
    model: Transform,
    trunk: RigidBodyHandle,
    legs: Vec<[RigidBodyHandle; 2]>,
    gone: f32,
    still: f32,
}

/// How it lay when it began to get up.
struct Rising {
    model: Transform,
    turns: Vec<(Entity, Quat)>,
    part: f32,
}

#[derive(Resource, Default)]
struct Limp {
    dolls: HashMap<Entity, Doll>,
    rising: HashMap<Entity, Rising>,
}

pub struct LimpPlugin;

impl Plugin for LimpPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Limp>().add_systems(
            PostUpdate,
            (begin_and_end, lie).chain().after(legs::stand).before(TransformSystems::Propagate),
        );
    }
}

fn pose_of(place: Transform) -> Pose {
    Pose::from_parts(place.translation, place.rotation)
}

/// Makes the bodies of an animal that lies the way `joints` says. `half` is
/// half its size, and each leg is its hip, knee and foot.
fn make(
    physics: &mut Physics,
    middle: Transform,
    half: Vec3,
    legs: &[[Transform; 3]],
    speed: Vec3,
) -> (RigidBodyHandle, Vec<[RigidBodyHandle; 2]>) {
    // Its own parts pass through each other, since legs lie close to the body.
    let all = groups(ANIMAL, FIXED | WALL | LOOSE);
    let builder = |place: Transform| {
        RigidBodyBuilder::dynamic()
            .pose(pose_of(place))
            .linvel(speed)
            .angular_damping(1.5)
            .linear_damping(0.1)
            .ccd_enabled(true)
            .can_sleep(false)
            .additional_solver_iterations(6)
    };
    let half = half * Vec3::new(0.62, 0.72, 0.8);
    let round = half.min_element() * 0.7;
    let weight = 8.0 * half.element_product();
    let inner = half - round;
    let trunk = ColliderBuilder::round_cuboid(inner.x, inner.y, inner.z, round)
        .mass(weight)
        .friction(0.9)
        .collision_groups(all);
    let (trunk, _) = physics.world.insert(builder(middle), trunk);
    let mut parts = Vec::with_capacity(legs.len());
    for &[hip, knee, foot] in legs {
        let mut above = (trunk, middle);
        let mut made = [trunk; 2];
        for (i, (start, end, share)) in [(hip, knee, 0.3), (knee, foot, 0.2)].into_iter().enumerate() {
            let way = start.rotation.inverse() * (end.translation - start.translation);
            let thick = (way.length() * 0.14).max(half.y * 0.12);
            let shape = ColliderBuilder::capsule_from_endpoints(Vec3::ZERO, way, thick)
                .mass(weight * share)
                .friction(0.9)
                .collision_groups(all);
            let (body, _) = physics.world.insert(builder(start), shape);
            let most = if i == 0 { HIP } else { KNEE };
            let mut joint = SphericalJointBuilder::new()
                .local_frame1(pose_of(above.1).inverse() * pose_of(start))
                .local_frame2(Pose::IDENTITY);
            for axis in [JointAxis::AngX, JointAxis::AngY, JointAxis::AngZ] {
                joint = joint
                    .limits(axis, [-most, most])
                    .motor_model(axis, MotorModel::AccelerationBased)
                    .motor_position(axis, 0.0, PULL, DAMPING);
            }
            physics.world.insert_impulse_joint(above.0, body, joint);
            made[i] = body;
            above = (body, start);
        }
        parts.push(made);
    }
    (trunk, parts)
}

fn remove(physics: &mut Physics, doll: &Doll) {
    for &body in doll.legs.iter().flatten().chain([&doll.trunk]) {
        physics.world.remove_body(body);
    }
}

/// Whose legs give way, and who gets up again.
fn begin_and_end(
    mut animals: Query<(Entity, &mut Roamer, &Legs)>,
    places: Query<&GlobalTransform>,
    locals: Query<&Transform>,
    physics: Option<ResMut<Physics>>,
    pool: Res<Pool>,
    open: Option<Res<Open>>,
    mut limp: ResMut<Limp>,
    time: Res<Time>,
) {
    let Some(mut physics) = physics else { return };
    let physics = &mut *physics;
    let scene = open.map_or(0, |open| open.version);
    let seconds = time.delta_secs();
    let limp = &mut *limp;
    // Those that were taken away, or whose scene has gone.
    limp.dolls.retain(|&owner, doll| {
        let stays = doll.scene == scene && animals.contains(owner);
        if !stays && doll.scene == scene {
            remove(physics, doll);
        }
        stays
    });
    limp.rising.retain(|&owner, _| animals.contains(owner));
    for (owner, mut roamer, legs) in &mut animals {
        if !legs.ready() {
            continue;
        }
        let Some(doll) = limp.dolls.get_mut(&owner) else {
            if !roamer.is_limp() {
                continue;
            }
            let joints: Vec<_> = legs
                .limbs()
                .filter_map(|limb| {
                    let [hip, knee, foot] = limb.map(|joint| places.get(joint).ok());
                    Some([hip?, knee?, foot?].map(GlobalTransform::compute_transform))
                })
                .collect();
            let Ok(model) = places.get(legs.model()) else { continue };
            if joints.len() != legs.limbs().count() {
                roamer.gets_up(physics, None);
                continue;
            }
            let body = physics.body(roamer.body);
            let middle = Transform::from_translation(body.translation()).with_rotation(*body.rotation());
            let speed = body.linvel();
            let (trunk, parts) = make(physics, middle, roamer.build.all, &joints, speed);
            physics.body_mut(roamer.body).set_enabled(false);
            // A little spin, or it would fall like a statue.
            let spin = roamer.any_way() * 3.0;
            physics.body_mut(trunk).set_angvel(spin, true);
            let model = GlobalTransform::from(middle).affine().inverse() * model.affine();
            limp.rising.remove(&owner);
            limp.dolls.insert(
                owner,
                Doll {
                    scene,
                    own: roamer.body,
                    model: Transform::from_matrix(model.into()),
                    trunk,
                    legs: parts,
                    gone: 0.0,
                    still: 0.0,
                },
            );
            continue;
        };
        let trunk = physics.body(doll.trunk);
        let (at, turn) = (trunk.translation(), *trunk.rotation());
        let calm = trunk.linvel().length() < 0.35 && trunk.angvel().length() < 2.0;
        doll.gone += seconds;
        doll.still = if calm { doll.still + seconds } else { 0.0 };
        let swims = pool.level(at.x, at.z).is_some_and(|level| at.y < level);
        let done = doll.still > 0.4 || doll.gone > LONGEST || swims;
        if done || !roamer.is_limp() || !at.is_finite() {
            // From how it lies now, it goes back into its animation.
            let turns = legs.limbs().flat_map(|[hip, knee, _]| [hip, knee]);
            let turns = turns.filter_map(|joint| Some((joint, locals.get(joint).ok()?.rotation)));
            if let Ok(model) = places.get(legs.model()) {
                let model = model.compute_transform();
                limp.rising.insert(owner, Rising { model, turns: turns.collect(), part: 0.0 });
            }
            remove(physics, doll);
            limp.dolls.remove(&owner);
            // Someone may have picked it up meanwhile.
            let lies = roamer.is_limp().then_some((at, turn));
            roamer.gets_up(physics, lies);
            continue;
        }
        let own = physics.body_mut(doll.own);
        own.set_position(Pose::from_parts(at, turn), true);
    }
}

/// Shows them the way physics has them, and blends out of that again.
fn lie(
    animals: Query<(Entity, &Legs)>,
    mut places: Query<&mut Transform>,
    physics: Option<Res<Physics>>,
    mut limp: ResMut<Limp>,
    time: Res<Time>,
) {
    let Some(physics) = physics else { return };
    let limp = &mut *limp;
    for (owner, legs) in &animals {
        let Ok(&whole) = places.get(owner) else { continue };
        let back = |world: Transform| {
            Transform::from_matrix((whole.compute_affine().inverse() * world.compute_affine()).into())
        };
        if let Some(doll) = limp.dolls.get(&owner) {
            let trunk = physics.body(doll.trunk);
            let middle = Transform::from_translation(trunk.translation()).with_rotation(*trunk.rotation());
            let model = middle * doll.model;
            let above = legs.above(&places);
            if let Ok(mut place) = places.get_mut(legs.model()) {
                *place = back(model);
            }
            for ((&[thigh, shin], [hip, knee, _]), [to_hip, to_knee]) in
                doll.legs.iter().zip(legs.limbs()).zip(above)
            {
                let (thigh, shin) = (*physics.body(thigh).rotation(), *physics.body(shin).rotation());
                // What is above each of them, in the world.
                let turns = [
                    (hip, (model.rotation * to_hip).inverse() * thigh),
                    (knee, (thigh * to_knee).inverse() * shin),
                ];
                for (joint, turn) in turns {
                    if let Ok(mut place) = places.get_mut(joint)
                        && turn.is_finite()
                    {
                        place.rotation = turn.normalize();
                    }
                }
            }
        } else if let Some(rising) = limp.rising.get_mut(&owner) {
            rising.part += time.delta_secs() / GETS_UP;
            let part = rising.part.min(1.0);
            let part = part * part * (3.0 - 2.0 * part);
            let from = back(rising.model);
            if let Ok(mut place) = places.get_mut(legs.model()) {
                place.translation = from.translation.lerp(place.translation, part);
                place.rotation = from.rotation.slerp(place.rotation, part);
            }
            for &(joint, turn) in &rising.turns {
                if let Ok(mut place) = places.get_mut(joint) {
                    place.rotation = turn.slerp(place.rotation, part);
                }
            }
            if rising.part >= 1.0 {
                limp.rising.remove(&owner);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A small animal with four legs, thrown onto level ground.
    #[test]
    fn a_limp_body_falls_holds_together_and_comes_to_rest() {
        let mut physics = Physics::new(30.0);
        physics.add_box(Transform::from_xyz(0.0, -1.0, 0.0), Vec3::new(5.0, 1.0, 5.0));
        let middle = Transform::from_xyz(0.0, 1.0, 0.0).with_rotation(Quat::from_rotation_x(1.0));
        let leg = |x: f32, z: f32| {
            [Vec3::new(x, 0.0, z), Vec3::new(x * 2.5, 0.03, z), Vec3::new(x * 2.5, -0.07, z)]
                .map(|at| middle * Transform::from_translation(at))
        };
        let legs = [leg(0.05, 0.1), leg(-0.05, 0.1), leg(0.05, -0.1), leg(-0.05, -0.1)];
        let half = Vec3::new(0.13, 0.08, 0.19);
        let (trunk, parts) = make(&mut physics, middle, half, &legs, Vec3::new(1.0, 0.0, 0.0));
        physics.body_mut(trunk).set_angvel(Vec3::new(4.0, 2.0, 0.0), true);
        let (mut apart, mut worst) = (0, 0.0f32);
        for step in 0..60 * 4 {
            physics.step(1.0 / 60.0);
            for (part, leg) in parts.iter().zip(&legs) {
                let body = physics.body(trunk);
                let hip = body
                    .position()
                    .transform_point(middle.rotation.inverse() * (leg[0].translation - middle.translation));
                let off = hip.distance(physics.body(part[0]).translation());
                // A hard landing may stretch it, but only for a moment. The
                // picture never shows that, since it takes only the turns.
                apart += usize::from(off > 0.015);
                worst = worst.max(off);
                assert!(physics.body(part[1]).translation().y > -0.01, "in the ground at step {step}");
            }
        }
        assert!(apart <= 12, "legs were off their hips {apart} times, up to {worst}");
        let body = physics.body(trunk);
        assert!(body.linvel().length() < 0.1 && body.angvel().length() < 0.5, "{:?}", body.linvel());
        assert!(body.translation().y < 0.2, "{}", body.translation());
    }
}
