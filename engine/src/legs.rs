//! Feet that find the ground. An animation knows only level ground. After it has
//! posed an animal, every foot looks for what is really under it: it stays put
//! while it carries weight, the leg bends to reach, toes lie along the surface,
//! and the body leans and rises to where all of them can stand and it touches
//! nothing itself.
//!
//! It works for any skeleton, because `skeleton` finds the legs, and on any
//! side of things, because "down" is towards what the animal holds on to.
//!
//! The body's height comes from what each leg can reach, after R. S. Johansen,
//! "Automated Semi-Procedural Animation for Character Locomotion" (2009). Each
//! step is worked out from the animation's own pose, never from the last result.

use bevy::{
    app::AnimationSystems,
    mesh::{
        VertexAttributeValues,
        skinning::{SkinnedMesh, SkinnedMeshInverseBindposes},
    },
    platform::collections::HashMap,
    prelude::*,
    transform::TransformSystems,
};

use crate::{
    physics::{Group, Physics, WALL},
    roam::Roamer,
    skeleton::{self, Joint, Skin},
};

pub struct LegsPlugin;

impl Plugin for LegsPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PostUpdate,
            (prepare, stand).chain().after(AnimationSystems).before(TransformSystems::Propagate),
        );
    }
}

/// On an animal, for the legs of its model.
#[derive(Component)]
pub struct Legs {
    model: Entity,
    /// Where the model is in the animal without any correction.
    place: Transform,
    /// Joints that the scene says are feet.
    named: Vec<Entity>,
    joints: Vec<Bone>,
    legs: Vec<Leg>,
    /// Points on the outside of the body, seen from their joint.
    hull: Vec<(usize, Vec3)>,
    leans: f32,
    /// How the body is moved from where the animation has it.
    lean: Quat,
    rise: f32,
    /// Pictures since the model appeared.
    seen: u32,
    ready: bool,
}

struct Bone {
    entity: Entity,
    parent: Option<usize>,
    /// A second joint in the same place that turns half as far, which keeps the
    /// skin round where a limb bends.
    twin: Option<Entity>,
}

struct Leg {
    hip: usize,
    knee: usize,
    foot: usize,
    /// The foot and every joint below it, parents first.
    parts: Vec<Part>,
    /// Its length when it is straight.
    long: f32,
    /// How high the animation's ground is, learned from the resting pose. A foot
    /// that pushes deeper for a moment, as in a leap, doesn't change that.
    floor: f32,
    /// Not one it stands on, such as a feeler.
    idle: bool,
    /// Where it stands while it carries weight.
    held: Option<Held>,
    /// A step it takes of itself: from where, and the part that is done.
    step: Option<(Vec3, f32)>,
    /// What is left of a jump in where it should be, which fades.
    slack: Vec3,
    /// Where the foot was last, in the world.
    last: Option<Vec3>,
    /// The place under it that touches the ground.
    sole: Option<Vec3>,
    /// The slope under the foot, seen from the animal.
    slope: Vec3,
    /// How far it is from where it should stand, and for how long.
    miss: (f32, f32),
    /// Seconds until it looks again for a place where it folds better.
    waits: f32,
    /// Where its knee was last, seen from the hip.
    bent: Option<Vec3>,
    /// How far it is drawn in, beside something that is in the way.
    drawn: Vec3,
    /// Where the animation had it a moment ago, seen from the animal.
    posed: Option<Vec3>,
    /// How often it had to be let go because the body had gone too far.
    pulled: u32,
}

#[derive(Clone, Copy)]
struct Held {
    at: Vec3,
    up: Vec3,
}

struct Part {
    joint: usize,
    /// Points under it, seen from the joint, from near to far.
    soles: Vec<Vec3>,
    /// How far it is raised from the animation's pose, in radians.
    raised: f32,
}

/// Something to stand on, seen from the animal.
#[derive(Clone, Copy)]
struct Ground {
    at: Vec3,
    up: Vec3,
}

impl Legs {
    /// `named` are joints that are known to be feet, if any.
    pub fn new(model: Entity, place: Transform, named: Vec<Entity>) -> Self {
        Self {
            model,
            place,
            named,
            joints: Vec::new(),
            legs: Vec::new(),
            hull: Vec::new(),
            leans: 1.0,
            lean: Quat::IDENTITY,
            rise: 0.0,
            seen: 0,
            ready: false,
        }
    }

    pub fn model(&self) -> Entity {
        self.model
    }

    /// Where the model is in the animal without any correction.
    pub fn place(&self) -> Transform {
        self.place
    }

    /// How what is above each hip and each knee is turned: seen from the model,
    /// and from the hip.
    pub fn above(&self, places: &Query<&mut Transform>) -> Vec<[Quat; 2]> {
        let pose = self.pose(places);
        let parent =
            |joint: usize| self.joints[joint].parent.map_or(self.place.rotation, |i| pose[i].rotation);
        let hip = |leg: &Leg| self.place.rotation.inverse() * parent(leg.hip);
        let knee = |leg: &Leg| pose[leg.hip].rotation.inverse() * parent(leg.knee);
        self.legs.iter().map(|leg| [hip(leg), knee(leg)]).collect()
    }

    pub fn ready(&self) -> bool {
        self.ready
    }

    /// The joints of each leg: the hip or shoulder, the one that bends, and the
    /// foot.
    pub fn limbs(&self) -> impl Iterator<Item = [Entity; 3]> {
        self.legs.iter().map(|leg| [leg.hip, leg.knee, leg.foot].map(|joint| self.joints[joint].entity))
    }

    /// Whether each of them is one it stands on.
    pub fn carrying(&self) -> impl Iterator<Item = bool> {
        self.legs.iter().map(|leg| !leg.idle)
    }

    /// Where the sole of each foot is that carries weight and isn't taking a
    /// step, which way the ground faces there, and how often one had to be let
    /// go before the animation lifted it, for the check.
    pub fn planted(&self) -> impl Iterator<Item = (Option<[Vec3; 2]>, u32)> {
        self.legs.iter().map(|leg| {
            let held = leg.held.filter(|_| leg.step.is_none() && !leg.idle);
            (held.zip(leg.sole).map(|(held, sole)| [sole, held.up]), leg.pulled)
        })
    }

    /// How its legs do, for the check.
    pub fn tell(&self) -> String {
        let legs = self.legs.iter().map(|leg| {
            let raised: Vec<_> = leg.parts.iter().map(|part| (part.raised * 57.3).round() as i32).collect();
            format!(
                "held {} miss {:.1} slack {:.1} drawn {:.1} step {} slope {:.2} {raised:?}",
                leg.held.is_some(),
                leg.miss.0 * 100.0,
                leg.slack.length() * 100.0,
                leg.drawn.length() * 100.0,
                leg.step.is_some(),
                leg.slope.y
            )
        });
        format!(
            "rise {:.3} lean {:.0} {:?}",
            self.rise,
            self.lean.to_axis_angle().1 * 57.3,
            legs.collect::<Vec<_>>()
        )
    }

    /// Where every joint is in the animation's pose, seen from the animal.
    fn pose(&self, places: &Query<&mut Transform>) -> Vec<Transform> {
        let mut pose: Vec<Transform> = Vec::with_capacity(self.joints.len());
        for bone in &self.joints {
            let own = places.get(bone.entity).copied().unwrap_or_default();
            pose.push(bone.parent.map_or(self.place, |parent| pose[parent]) * own);
        }
        pose
    }
}

/// Learns the build of an animal, once its model rests in front of us.
fn prepare(
    mut animals: Query<(&mut Roamer, &mut Legs)>,
    children: Query<&Children>,
    parents: Query<&ChildOf>,
    places: Query<&mut Transform>,
    skins: Query<(&SkinnedMesh, &Mesh3d)>,
    meshes: Res<Assets<Mesh>>,
    poses: Res<Assets<SkinnedMeshInverseBindposes>>,
) {
    for (mut roamer, mut legs) in &mut animals {
        if legs.ready {
            continue;
        }
        // The resting animation has to have begun.
        legs.seen += 1;
        if legs.seen < 4 {
            continue;
        }
        let found: Vec<_> =
            children.iter_descendants(legs.model).filter_map(|entity| skins.get(entity).ok()).collect();
        if found
            .iter()
            .any(|(skin, mesh)| meshes.get(&mesh.0).is_none() || poses.get(&skin.inverse_bindposes).is_none())
        {
            continue;
        }
        // Every joint with skin and all that they hang on, parents first.
        let mut depth: HashMap<Entity, usize> = HashMap::default();
        for &joint in found.iter().flat_map(|(skin, _)| &skin.joints) {
            let above = parents.iter_ancestors(joint).take_while(|&one| one != legs.model);
            let line: Vec<_> = std::iter::once(joint).chain(above).collect();
            for (i, &one) in line.iter().enumerate() {
                depth.insert(one, line.len() - i);
            }
        }
        let mut order: Vec<_> = depth.into_iter().collect();
        order.sort_by_key(|&(entity, depth)| (depth, entity));
        let index: HashMap<_, _> = order.iter().enumerate().map(|(i, &(entity, _))| (entity, i)).collect();
        legs.joints = order
            .iter()
            .map(|&(entity, _)| Bone {
                entity,
                parent: parents.get(entity).ok().and_then(|parent| index.get(&parent.parent()).copied()),
                twin: None,
            })
            .collect();
        for i in 0..legs.joints.len() {
            let own =
                |i: usize| places.get(legs.joints[i].entity).map_or(Vec3::MAX, |place| place.translation);
            let same = |&j: &usize| {
                let has_more = legs.joints.iter().any(|bone| bone.parent == Some(j));
                j != i
                    && legs.joints[j].parent == legs.joints[i].parent
                    && !has_more
                    && own(i).distance(own(j)) < 1e-5
            };
            let has_more = legs.joints.iter().any(|bone| bone.parent == Some(i));
            let twin = if has_more { (0..legs.joints.len()).find(same) } else { None };
            legs.joints[i].twin = twin.map(|twin| legs.joints[twin].entity);
        }
        let pose = legs.pose(&places);
        let joints: Vec<_> = legs
            .joints
            .iter()
            .zip(&pose)
            .map(|(bone, at)| Joint { parent: bone.parent, at: at.translation })
            .collect();
        let mut points = Vec::new();
        for (skin, mesh) in found {
            let (Some(mesh), Some(bind)) = (meshes.get(&mesh.0), poses.get(&skin.inverse_bindposes)) else {
                continue;
            };
            let Some(at) = mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|points| points.as_float3())
            else {
                continue;
            };
            let Some(VertexAttributeValues::Uint16x4(moved)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_INDEX)
            else {
                continue;
            };
            let Some(VertexAttributeValues::Float32x4(parts)) = mesh.attribute(Mesh::ATTRIBUTE_JOINT_WEIGHT)
            else {
                continue;
            };
            let own: Vec<_> =
                skin.joints.iter().map(|joint| index.get(joint).copied().unwrap_or(0)).collect();
            let now: Vec<_> =
                own.iter().zip(bind.iter()).map(|(&joint, bind)| pose[joint].to_matrix() * *bind).collect();
            for ((&at, moved), parts) in at.iter().zip(moved).zip(parts) {
                let most = (0..4).max_by(|&a, &b| parts[a].total_cmp(&parts[b])).unwrap_or(0);
                let place = (0..4)
                    .filter(|&i| parts[i] > 0.0)
                    .filter_map(|i| Some(now.get(moved[i] as usize)?.transform_point3(at.into()) * parts[i]))
                    .sum();
                let Some(&joint) = own.get(moved[most] as usize) else { continue };
                points.push(Skin { joint, at: place });
            }
        }
        // A twin's skin counts as that of the joint it helps.
        let twins: HashMap<_, _> =
            (0..legs.joints.len()).filter_map(|i| Some((*index.get(&legs.joints[i].twin?)?, i))).collect();
        for point in &mut points {
            point.joint = twins.get(&point.joint).copied().unwrap_or(point.joint);
        }
        let named: Vec<_> = legs.named.iter().filter_map(|joint| index.get(joint).copied()).collect();
        let build = skeleton::read(&joints, &points, &named);
        let from_joint = |joint: usize, at: Vec3| pose[joint].compute_affine().inverse().transform_point3(at);
        legs.hull = build.hull.iter().map(|point| (point.joint, from_joint(point.joint, point.at))).collect();
        legs.leans = build.leans;
        legs.legs = build
            .limbs
            .iter()
            .map(|limb| {
                let mut long = 0.0;
                let mut joint = limb.foot;
                while joint != limb.hip
                    && let Some(parent) = joints[joint].parent
                {
                    long += joints[joint].at.distance(joints[parent].at);
                    joint = parent;
                }
                // Some feet are only a mark at the end of the last part of the
                // leg, or even a little beyond it.
                let bare = !points.iter().any(|point| limb.parts.contains(&point.joint));
                let tip = joints[limb.foot].parent.filter(|_| bare).and_then(|above| {
                    let foot = joints[limb.foot].at;
                    let near = |at: Vec3| at.distance(foot);
                    let own = || points.iter().filter(|point| point.joint == above).map(|point| point.at);
                    let nearest = own().map(near).fold(f32::MAX, f32::min);
                    own().filter(|&at| near(at) < nearest + long * 0.03).min_by(|a, b| a.y.total_cmp(&b.y))
                });
                let parts = limb.parts.iter().map(|&joint| Part {
                    joint,
                    soles: soles(&points, joint, joints[joint].at)
                        .into_iter()
                        .chain(tip.filter(|_| joint == limb.foot))
                        .map(|at| from_joint(joint, at))
                        .collect(),
                    raised: 0.0,
                });
                Leg {
                    hip: limb.hip,
                    knee: limb.knee,
                    foot: limb.foot,
                    parts: parts.collect(),
                    long,
                    floor: f32::MAX,
                    idle: false,
                    held: None,
                    step: None,
                    slack: Vec3::ZERO,
                    last: None,
                    sole: None,
                    slope: Vec3::Y,
                    miss: (0.0, 0.0),
                    waits: 0.0,
                    bent: None,
                    drawn: Vec3::ZERO,
                    posed: None,
                    pulled: 0,
                }
            })
            .collect();
        // Legs that rest on the ground say where that is, also for any that is
        // lifted just now.
        let lowest: Vec<_> = legs.legs.iter().map(|leg| leg.lowest(&pose)).collect();
        let ground = lowest.iter().copied().fold(f32::MAX, f32::min);
        for (leg, own) in legs.legs.iter_mut().zip(lowest) {
            leg.idle = own - ground >= leg.long * 0.05;
            leg.floor = if leg.idle { ground } else { own };
        }
        legs.ready = true;
        let stance =
            build.limbs.iter().map(|limb| [limb.knee, limb.foot].map(|joint| joints[joint].at)).collect();
        let long = legs.legs.iter().map(|leg| leg.long).fold(f32::MAX, f32::min);
        roamer.knows_its_legs(stance, if long < f32::MAX { long } else { 0.0 });
        if crate::feet_check::wanted() {
            eprintln!(
                "@time a model of {} joints has {} legs, leans {:.2}",
                joints.len(),
                legs.legs.len(),
                build.leans
            );
        }
    }
}

/// The lowest points under one part of a foot: half way along it and at its end.
fn soles(points: &[Skin], joint: usize, from: Vec3) -> Vec<Vec3> {
    let own: Vec<_> = points.iter().filter(|point| point.joint == joint).map(|point| point.at).collect();
    let away = |at: Vec3| (at - from).with_y(0.0).length();
    let far = own.iter().map(|&at| away(at)).fold(0.0, f32::max);
    [(0.0, 0.35), (0.35, 0.7), (0.7, 1.01)]
        .into_iter()
        .filter_map(|(near, end)| {
            let some = own.iter().copied().filter(|&at| (near * far..end * far).contains(&away(at)));
            some.min_by(|a, b| a.y.total_cmp(&b.y))
        })
        .collect()
}

/// The height and slope of the plane nearest to some points, each with its
/// weight. Points in a line, like two feet, say nothing about the slope across.
pub fn plane(points: &[(Vec3, f32)]) -> (f32, Vec3) {
    let sum: f32 = points.iter().map(|(_, weight)| weight).sum();
    if sum <= 0.0 {
        return (0.0, Vec3::Y);
    }
    let middle = points.iter().map(|&(at, weight)| at * weight).sum::<Vec3>() / sum;
    let (mut xx, mut xz, mut zz, mut xy, mut zy) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for &(at, weight) in points {
        let at = at - middle;
        xx += weight * at.x * at.x;
        xz += weight * at.x * at.z;
        zz += weight * at.z * at.z;
        xy += weight * at.x * at.y;
        zy += weight * at.z * at.y;
    }
    // Keeps the result level where nothing says otherwise.
    let least = (xx + zz) * 0.02 + 1e-9;
    let (xx, zz) = (xx + least, zz + least);
    let whole = xx * zz - xz * xz;
    let (a, b) = ((xy * zz - zy * xz) / whole, (zy * xx - xy * xz) / whole);
    (middle.y - a * middle.x - b * middle.z, Vec3::new(-a, 1.0, -b).normalize())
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

/// How far a hip has to move up so that it is `long` away from a foot.
fn hip_height(hip: Vec3, foot: Vec3, long: f32) -> f32 {
    let aside = (hip - foot).with_y(0.0).length_squared();
    foot.y + (long * long - aside).max(0.0).sqrt() - hip.y
}

pub fn stand(
    mut animals: Query<(Entity, &mut Roamer, &mut Legs)>,
    mut places: Query<&mut Transform>,
    physics: Option<Res<Physics>>,
    time: Res<Time>,
) {
    let Some(physics) = physics else { return };
    let seconds = time.delta_secs().min(0.1);
    for (owner, mut roamer, mut legs) in &mut animals {
        let Ok(&body) = places.get(owner) else { continue };
        if !legs.ready || roamer.is_away() || roamer.is_limp() {
            continue;
        }
        let feels = Feels { physics: &physics, body, with: roamer.stands_on() };
        let pose = legs.pose(&places);
        let (moved, turned) = legs.settle(&feels, &pose, Gait::of(&roamer), seconds);
        if let Ok(mut model) = places.get_mut(legs.model) {
            *model = moved * legs.place;
        }
        for (joint, turn) in turned {
            let bone = &legs.joints[joint];
            let Ok(mut place) = places.get_mut(bone.entity) else { continue };
            let before = place.rotation;
            if !turn.is_finite() {
                continue;
            }
            place.rotation = turn.normalize();
            let half = Quat::IDENTITY.slerp(before.inverse() * place.rotation, 0.5);
            if let Some(mut twin) = bone.twin.and_then(|twin| places.get_mut(twin).ok()) {
                twin.rotation = (twin.rotation * half).normalize();
            }
        }
        let total = legs.legs.len().max(1) as f32;
        let holds = legs.legs.iter().filter(|leg| leg.held.is_some() && leg.miss.0 < leg.long * 0.1).count();
        let miss = legs.legs.iter().map(|leg| leg.miss.0).fold(0.0, f32::max);
        roamer.feels_its_feet(holds as f32 / total, miss, body.rotation * legs.lean, seconds);
    }
}

/// What an animal's feet need to know about what it does.
#[derive(Clone, Copy)]
struct Gait {
    stands: bool,
    still: bool,
    /// No animation moves its feet, so they step when they have to.
    alone: bool,
    /// How fast it turns on the spot, in radians a second.
    spin: f32,
    /// Its legs push it through the water.
    swims: bool,
    /// How fast it goes forward.
    along: f32,
}

impl Gait {
    fn of(roamer: &Roamer) -> Self {
        let stands = roamer.stands();
        let alone = stands && roamer.steps_itself();
        let (spin, swims, along) = (roamer.spin(), roamer.paddles(), roamer.goes_ahead());
        Self { stands, still: roamer.still(), alone, spin, swims, along }
    }
}

/// How long one small step takes in seconds, and how high it goes, compared
/// with how long the leg is.
const STEP: f32 = 0.24;
const STEP_HEIGHT: f32 = 0.16;

/// How an animal feels for the ground.
struct Feels<'a> {
    physics: &'a Physics,
    body: Transform,
    with: Group,
}

impl Feels<'_> {
    /// How large the animal is, compared to a full-grown one. All that is seen
    /// from the animal is as large as in a full-grown one.
    fn size(&self) -> f32 {
        self.body.scale.y.max(0.01)
    }

    /// What is under a place, seen from the animal, looking from `above` it.
    fn ground(&self, at: Vec3, above: f32, below: f32) -> Option<Ground> {
        let up = self.body.rotation * Vec3::Y;
        let size = self.size();
        let from = self.body.transform_point(at) + up * above * size;
        let (far, normal) = self.physics.touch(from, -up, (above + below) * size, self.with)?;
        Some(Ground { at: at + Vec3::Y * (above - far / size), up: self.body.rotation.inverse() * normal })
    }

    /// The first thing beside a place, looking as far to the side as `by` says.
    fn side(&self, at: Vec3, by: f32) -> Option<Ground> {
        let way = Vec3::X * by.signum();
        let (from, turned) = (self.body.transform_point(at), self.body.rotation * way);
        let size = self.size();
        let (far, normal) = self.physics.touch(from, turned, by.abs() * size, self.with)?;
        Some(Ground { at: at + way * far / size, up: self.body.rotation.inverse() * normal })
    }

    /// Whether nothing is between two places, seen from the animal.
    fn is_free(&self, from: Vec3, to: Vec3) -> bool {
        let [from, to] = [from, to].map(|at| self.body.transform_point(at));
        self.physics.sees(from, to, self.with | WALL)
    }

    /// Whether a leg with its foot at `to` goes through nothing. The joints and
    /// the foot are as the body sees them, which is moved by `body`.
    fn has_room(&self, body: &Transform, joints: [Vec3; 3], to: Vec3) -> bool {
        let long = joints[0].distance(joints[1]) + joints[1].distance(joints[2]);
        let [knee, foot] = knee_at(joints, to).map(|at| body.transform_point(joints[0] + at));
        // A little higher, so that the ground it rests on isn't in the way.
        let above = Vec3::Y * long * 0.12;
        let knee = knee + above;
        self.is_free(body.transform_point(joints[0]), knee) && self.is_free(knee, foot + above)
    }

    fn seen(&self, at: Vec3) -> Vec3 {
        self.body.rotation.inverse() * (at - self.body.translation) / self.size()
    }
}

impl Leg {
    /// How low it reaches in the animation's pose.
    fn lowest(&self, pose: &[Transform]) -> f32 {
        let soles = self.parts.iter().flat_map(|part| part.soles.iter().map(|&sole| (part.joint, sole)));
        soles
            .map(|(joint, sole)| pose[joint].transform_point(sole).y)
            .reduce(f32::min)
            .unwrap_or(pose[self.foot].translation.y)
    }

    /// Where its longest toe ends, seen from the foot's joint.
    fn tip(&self, pose: &[Transform]) -> Vec3 {
        let foot = pose[self.foot].translation;
        let soles = self.parts.iter().flat_map(|part| part.soles.iter().map(|&sole| (part.joint, sole)));
        let ends = soles.map(|(joint, sole)| pose[joint].transform_point(sole) - foot);
        ends.max_by(|a, b| a.length_squared().total_cmp(&b.length_squared())).unwrap_or(Vec3::ZERO)
    }

    /// A place to put the foot down. It feels for the ground under the whole
    /// foot here and all around, and takes what is flat and near. `tread` are
    /// the lowest points of the foot, beside its joint.
    ///
    /// Judging a patch by how far it is from a plane, how steep it is and how
    /// far away, is what walking robots do: Grandia et al., "Perceptive
    /// Locomotion through Nonlinear Model Predictive Control" (2022).
    ///
    /// `folds` says how much too high the knee has to go for a place, and `own` how
    /// high the foot's joint is above the ground. In many a dinosaur that is the
    /// ankle, far up.
    fn foothold(
        &self,
        feels: &Feels,
        below: Vec3,
        hip: Vec3,
        tread: &[Vec3],
        own: f32,
        folds: impl Fn(Vec3) -> f32,
    ) -> Option<Ground> {
        let reach = self.long * 0.6;
        let mut best: Option<(f32, Ground)> = None;
        let middle = Vec3::new(0.0, reach, hip.z);
        let mut try_at = |at: Vec3| {
            // Not behind or in something that is higher than that.
            if !feels.is_free(middle, at.with_y(reach)) {
                return;
            }
            let under = std::iter::once(Vec3::ZERO).chain(tread.iter().copied());
            let mut found = Vec::with_capacity(tread.len() + 1);
            let mut missing = 0.0;
            for point in under {
                match feels.ground((at + point).with_y(0.0), reach, reach) {
                    Some(ground) => found.push((ground.at, 1.0)),
                    None => missing += 1.0,
                }
            }
            let Some(&(first, _)) = found.first() else { return };
            let (height, up) = plane(&found);
            let on_plane = |at: Vec3| height - (at.x * up.x + at.z * up.z) / up.y;
            let rough = found.iter().map(|&(at, _)| (at.y - on_plane(at)).abs()).fold(0.0, f32::max);
            let middle = first.with_y(on_plane(first));
            let above_hip = middle.y > hip.y - self.long * 0.05;
            if up.y < 0.5
                || above_hip
                || (middle + Vec3::Y * own).distance(hip) > self.long * 0.99
                || first.xz().distance(at.xz()) > 1e-3
            {
                return;
            }
            let away = (at - below).with_y(0.0).length();
            let cost = away * 0.7
                + rough * 2.5
                + middle.y.abs() * 0.3
                + folds(middle) * 4.0
                + (1.0 - up.y) * self.long * 0.4
                + missing * self.long * 0.05;
            if best.is_none_or(|(least, _)| cost < least) {
                best = Some((cost, Ground { at: middle, up }));
            }
        };
        try_at(below);
        for ring in 1..=2 {
            for i in 0..8 {
                let (sin, cos) = ((i as f32 + ring as f32 * 0.5) * std::f32::consts::FRAC_PI_4).sin_cos();
                try_at(below + Vec3::new(cos, 0.0, sin) * self.long * 0.13 * ring as f32);
            }
        }
        // Where there is a stone, it draws the leg in.
        for part in [0.35, 0.6, 0.85] {
            try_at(below.lerp(hip, part).with_y(0.0));
        }
        best.map(|(_, found)| found)
    }

    /// Where there is nothing under the foot, as beside a thin trunk, it holds
    /// on to the side of what the body is on.
    fn grasp(&self, feels: &Feels, foot: Vec3, hip: Vec3) -> Option<Ground> {
        let mut best: Option<(f32, Ground)> = None;
        for down in [0.06, 0.16, 0.28, 0.42] {
            for along in [0.0, 0.14, -0.14, 0.28, -0.28] {
                let from = Vec3::new(foot.x, -down * self.long, foot.z + along * self.long);
                let Some(ground) = feels.side(from, -from.x) else { continue };
                let far = ground.at.distance(hip);
                let near = ground.at + ground.up * self.long * 0.02;
                if ground.up.y < -0.3 || far > self.long * 0.95 || !feels.is_free(hip, near) {
                    continue;
                }
                let cost = down + along.abs() + (1.0 - ground.up.y) * 0.2;
                if best.is_none_or(|(least, _)| cost < least) {
                    best = Some((cost, ground));
                }
            }
        }
        best.map(|(_, found)| found)
    }
}

/// Where a foot belongs a little later, if the animal goes on turning.
fn ahead_of(foot: Vec3, spin: f32) -> Vec3 {
    Quat::from_rotation_y((spin * 0.3).clamp(-0.4, 0.4)) * foot
}

impl Legs {
    /// Which feet have to take a step, since the body has turned away from
    /// where they stand. A frog that turns holds its feet where they are for as
    /// long as it can. Then the hand on the side it turns to goes first, and
    /// the other one after it. The hind feet wait longest. Never do two of the
    /// front or two of the hind feet go at once.
    fn next_steps(&self, feels: &Feels, pose: &[Transform], gait: Gait) -> Vec<usize> {
        let place = |leg: &Leg| pose[leg.foot].translation;
        let middle = self.legs.iter().map(|leg| place(leg).z).sum::<f32>() / self.legs.len().max(1) as f32;
        // On two legs, one of them always stands.
        let two = self.legs.len() < 3;
        let due = |leg: &Leg| {
            let foot = place(leg);
            let stands = feels.seen(leg.held.as_ref()?.at);
            let off = (stands - foot).with_y(0.0);
            // Nor does it wait until the leg is folded up altogether.
            let hip = pose[leg.hip].translation;
            let folded = hip.distance(foot) / hip.distance(stands).max(1e-4) / 1.35;
            let around = foot.with_y(0.0).length().max(leg.long * 0.3);
            // At the end of a turn it puts them where it sits well.
            let most = match (gait.spin.abs() > 0.02, foot.z > middle) {
                (true, true) => 0.28,
                (true, false) => 0.45,
                (false, _) => 0.2,
            };
            // Turning to the left, seen from above, goes against the clock.
            let inner = if foot.x * gait.spin > 0.0 { 1.15 } else { 1.0 };
            let turned = off.length() / around / most * inner;
            Some(if off.length() > leg.long * 0.08 { turned.max(folded) } else { turned })
                .filter(|due| *due > 1.0)
        };
        [true, false]
            .into_iter()
            .filter_map(|front| {
                let mut row =
                    self.legs.iter().enumerate().filter(|(_, leg)| (two || place(leg).z > middle) == front);
                if row.clone().any(|(_, leg)| leg.step.is_some()) {
                    return None;
                }
                let all = row.by_ref().filter_map(|(i, leg)| Some((i, due(leg)?)));
                all.max_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
            })
            .collect()
    }

    /// Works out how the body moves, seen from the animal, and how joints turn
    /// under their parents.
    fn settle(
        &mut self,
        feels: &Feels,
        pose: &[Transform],
        gait: Gait,
        seconds: f32,
    ) -> (Transform, Vec<(usize, Quat)>) {
        let Gait { stands, still, alone, spin, swims, along } = gait;
        let quick = |rate: f32| 1.0 - (-rate * seconds).exp();
        let steps = if alone { self.next_steps(feels, pose, gait) } else { Vec::new() };
        let moved = |lean: Quat, rise: f32| Transform::from_rotation(lean).with_translation(Vec3::Y * rise);
        // What is large takes longer to sway and to rise, as its weight has to
        // move further. Its legs even out the ground meanwhile.
        let long = self.legs.iter().map(|leg| leg.long).fold(0.0, f32::max) * feels.size();
        let slowly = (0.2 / long.max(1e-3)).sqrt().min(1.0);
        let was = moved(self.lean, self.rise);
        let unmoved = was.compute_affine().inverse();
        // First, where every foot should be.
        let mut goals = Vec::with_capacity(self.legs.len());
        for (i, leg) in self.legs.iter_mut().enumerate() {
            leg.sole = None;
            let foot = pose[leg.foot].translation;
            let lowest = leg.lowest(pose);
            let tread: Vec<_> = leg
                .parts
                .iter()
                .filter_map(|part| Some(pose[part.joint].transform_point(*part.soles.last()?) - foot))
                .filter(|at| at.with_y(0.0).length() > leg.long * 0.04)
                .collect();
            let lifted = lowest - leg.floor;
            // While it swings forward it isn't down yet, however low it is.
            let swings = leg.posed.replace(foot).is_some_and(|before| {
                let forward = (foot.z - before.z) / seconds.max(1e-3) * feels.size();
                along.abs() > 0.02 && forward * along.signum() > along.abs() * 0.15
            });
            let planted = stands && lifted < leg.long * 0.07 && !swings;
            if !planted {
                leg.step = None;
            }
            if !stands {
                leg.held = None;
                leg.miss = (0.0, 0.0);
                goals.push(None);
                continue;
            }
            let hip = was.transform_point(pose[leg.hip].translation);
            let own = foot.y - leg.floor.min(lowest);
            let joints = [leg.hip, leg.knee, leg.foot].map(|joint| pose[joint].translation);
            let folds = |at: Vec3| {
                let at = unmoved.transform_point3(at + Vec3::Y * own);
                let through = if feels.has_room(&was, joints, at) { 0.0 } else { leg.long * 0.2 };
                too_high(joints, at) + through
            };
            leg.waits -= seconds;
            if planted {
                // It carries weight, so it stays where it came down, until the
                // body has moved too far away or it can't reach any more.
                let most = leg.long * if alone { 0.8 } else { 0.4 };
                // Having just been put somewhere else, it stays there a moment.
                let most = if leg.waits > 0.0 && !alone { most * 2.0 } else { most };
                let far = |held: &Held| (feels.seen(held.at) - foot).with_y(0.0).length() > most;
                // Nor does a leg stay up on something when the body is down.
                let high = |held: &Held| {
                    let at = feels.seen(held.at);
                    folds(at) > 0.0 || at.y > hip.y - leg.long * 0.04
                };
                let is_high = leg.step.is_none() && leg.waits <= 0.0 && leg.held.as_ref().is_some_and(high);
                if is_high {
                    leg.waits = 0.7;
                }
                let goes = steps.contains(&i) || is_high;
                if leg.held.as_ref().is_some_and(|held| goes || far(held) || leg.miss.1 > 0.25) {
                    if alone && leg.step.is_none() {
                        leg.step = leg.last.map(|from| (from, 0.0));
                        leg.slack = Vec3::ZERO;
                    }
                    leg.pulled += u32::from(!alone && !is_high);
                    leg.waits = leg.waits.max(0.3);
                    leg.held = None;
                    leg.miss.1 = 0.0;
                }
                if leg.held.is_none() {
                    // It comes down where it is now, not where the animation is.
                    let now = leg
                        .last
                        .map(|at| feels.seen(at))
                        .filter(|at| !still && !alone && (at - foot).with_y(0.0).length() < leg.long * 0.3);
                    let found =
                        leg.foothold(feels, now.unwrap_or(ahead_of(foot, spin)), hip, &tread, own, folds);
                    let found = found.or_else(|| leg.grasp(feels, foot, hip));
                    leg.held = found.map(|ground| Held {
                        at: feels.body.transform_point(ground.at),
                        up: feels.body.rotation * ground.up,
                    });
                    // What comes down beside a good place goes on to that in the
                    // air. It never slides there.
                    if let (Some(held), Some(from), false) = (&mut leg.held, leg.last, alone || still)
                        && leg.step.is_none()
                    {
                        let up = if held.up.y > 0.5 { Vec3::Y / held.up.y } else { held.up };
                        let to = held.at + up * own * feels.size();
                        let off = (from - to).reject_from_normalized(held.up);
                        if off.length() > leg.long * 0.08 * feels.size() {
                            leg.step = Some((from, 0.0));
                            leg.slack = Vec3::ZERO;
                        } else {
                            // Where it touches is where it stays. Only what it
                            // is too high or too low still fades.
                            held.at += off;
                            leg.slack = feels.seen(from) - feels.seen(to + off);
                        }
                    }
                }
            } else {
                leg.held = None;
            }
            let ground = match leg.held {
                Some(held) => {
                    Some(Ground { at: feels.seen(held.at), up: feels.body.rotation.inverse() * held.up })
                }
                // It is lifted over what lies ahead.
                None => {
                    let reach = leg.long * 0.8;
                    let here = feels.ground(foot.with_y(0.0), reach, reach);
                    let ahead = feels.ground(foot.with_y(0.0) + Vec3::Z * leg.long * 0.12, reach, reach);
                    let more = ahead.map_or(f32::MIN, |ground| ground.at.y);
                    let here =
                        here.map(|ground| Ground { at: ground.at.with_y(ground.at.y.max(more)), ..ground });
                    here.or_else(|| leg.grasp(feels, foot, hip))
                }
            };
            goals.push(ground.map(|ground| {
                // Away from the surface, which on a steep one isn't above it.
                let off = if ground.up.y > 0.5 { Vec3::Y / ground.up.y } else { ground.up };
                let to = ground.at + off * own;
                leg.sole = Some(off * own);
                let Some((from, part)) = &mut leg.step else {
                    return (to, ground, if planted { 1.0 } else { 0.1 });
                };
                // Up, over and down again. The body doesn't lean on it.
                // What steps by itself takes the time that its legs need.
                *part += seconds / STEP * if alone { slowly } else { 1.0 };
                let done = part.min(1.0);
                let over = done * done * (3.0 - 2.0 * done);
                let height = (done * std::f32::consts::PI).sin() * leg.long * STEP_HEIGHT;
                // Round the hip, not under the body.
                let outside = Vec3::X * hip.x.signum() * height;
                let at = feels.seen(*from).lerp(to, over) + ground.up * height + outside;
                if done >= 1.0 {
                    leg.step = None;
                }
                (at, ground, 0.6)
            }));
        }

        // The body leans with the ground under its feet.
        let under: Vec<_> = goals.iter().flatten().map(|&(_, ground, weight)| (ground.at, weight)).collect();
        let (lean, mut rise) = if under.is_empty() {
            (Quat::IDENTITY, 0.0)
        } else {
            let (_, up) = plane(&under);
            let lean = Quat::from_rotation_arc(Vec3::Y, up);
            (Quat::IDENTITY.slerp(lean, self.leans), 0.0)
        };
        self.lean = self.lean.slerp(lean, quick(14.0 * slowly * slowly)).normalize();
        // Its height suits every leg, and none is stretched further than it is
        // long.
        let (mut low, mut sum, mut most, mut count) = (f32::MAX, 0.0, f32::MAX, 0.0);
        for (leg, goal) in self.legs.iter().zip(&goals) {
            let Some((to, _, weight)) = goal else { continue };
            if *weight < 0.5 {
                continue;
            }
            let hip = self.lean * pose[leg.hip].translation;
            let bent = pose[leg.hip].translation.distance(pose[leg.foot].translation);
            let wanted = hip_height(hip, *to, bent);
            low = low.min(wanted);
            sum += wanted;
            count += 1.0;
            most = most.min(hip_height(hip, *to, leg.long * 0.97));
        }
        if count > 0.0 {
            let (more, room) = (sum / count - low, (most - low).max(0.0));
            rise = low + if more + room > 1e-6 { more * room / (more + room) } else { 0.0 };
        }
        // It never lies in the ground or in a stone. But it isn't lifted off its
        // feet for what its tail or neck passes over.
        if stands {
            let mut lift = f32::MIN;
            let heights = self.hull.iter().map(|&(joint, at)| pose[joint].transform_point(at).y);
            let thick = (heights.clone().fold(f32::MIN, f32::max) - heights.fold(f32::MAX, f32::min)) * 0.45;
            for &(joint, at) in &self.hull {
                let clip = pose[joint].transform_point(at);
                let at = self.lean * clip;
                // What is higher than that is beside it, not under it.
                if let Some(ground) = feels.ground(at.with_y(at.y + rise), thick, thick) {
                    lift = lift.max(ground.at.y + clip.y.clamp(0.0, 0.004) - at.y);
                }
            }
            rise = rise.max(if count > 0.0 { lift.min(most.max(low)) } else { lift });
        }
        self.rise += (rise - self.rise) * quick(if rise > self.rise { 22.0 } else { 14.0 } * slowly);
        let body = moved(self.lean, self.rise);

        let mut turned = Vec::new();
        for (leg, goal) in self.legs.iter_mut().zip(goals) {
            let [a, b, c] = [leg.hip, leg.knee, leg.foot].map(|joint| body * pose[joint]);
            let (to, flat, wanted_slope) = match goal {
                Some((to, ground, weight)) => (to, if weight > 0.5 { 1.0 } else { 0.4 }, ground.up),
                None => (c.translation, 0.0, Vec3::Y),
            };
            // Where the goal jumps, the foot goes there quickly, but doesn't jump.
            // A step is quick by itself, and must not end beside its place.
            if let Some(last) = leg.last.filter(|_| leg.step.is_none()) {
                let off = feels.seen(last) - (to + leg.slack);
                if off.length() > leg.long * 0.06 {
                    leg.slack += off;
                }
            }
            leg.slack *= (-14.0 * seconds).exp();
            if leg.slack.length() < 1e-4 {
                leg.slack = Vec3::ZERO;
            }
            // As the body sees it, which leans, so that a knee is beside the body
            // and not above it.
            let joints = [leg.hip, leg.knee, leg.foot].map(|joint| pose[joint].translation);
            let reached = body.compute_affine().inverse().transform_point3(to + leg.slack);
            let reached = if goal.is_some() { beside_hip(joints, reached) } else { reached };
            // Beside something high it draws the leg in, not through that.
            let tip = leg.tip(pose);
            let has_room = |to: Vec3| {
                let [from, end] =
                    [to, to + tip].map(|at| feels.body.transform_point(body.transform_point(at)));
                let with = if swims { feels.with | WALL } else { WALL };
                feels.has_room(&body, joints, to) && feels.physics.sees(from, end, with)
            };
            let is_loose = goal.is_none() && !swims;
            let drawn = if is_loose || has_room(reached) {
                Vec3::ZERO
            } else {
                let to_hip = (joints[0] - reached).with_y(0.0);
                let ways = [0.25, 0.5, 0.75, 1.0].into_iter().flat_map(|part| {
                    [0.0, 0.2, -0.2, 0.4, -0.4].map(|along| to_hip * part + Vec3::Z * along * leg.long)
                });
                let mut free = ways.filter(|&way| has_room(reached + way));
                free.next().unwrap_or(leg.drawn)
            };
            leg.drawn = leg.drawn.lerp(drawn, quick(16.0));
            let reached = reached + leg.drawn;
            let part = quick(if goal.is_some() { 18.0 } else { 45.0 });
            let ([turn_a, turn_b], bent) = bend(joints, reached, leg.bent, part);
            leg.bent = Some(bent);
            let leaned = |turn: Quat| body.rotation * turn * body.rotation.inverse();
            let (turn_a, turn_b) = (leaned(turn_a), leaned(turn_b));
            let knee = a.translation + turn_a * (b.translation - a.translation);
            let foot = knee + turn_b * (c.translation - b.translation);
            leg.last = Some(feels.body.transform_point(foot));
            leg.sole = leg.sole.map(|above| feels.body.transform_point(foot - above));
            let miss = if goal.is_some_and(|(.., weight)| weight > 0.5) { foot.distance(to) } else { 0.0 };
            leg.miss.0 = miss;
            leg.miss.1 = if still && miss > leg.long * 0.03 { leg.miss.1 + seconds } else { 0.0 };

            // The foot lies along the slope, and each part of it on what is there.
            leg.slope = leg.slope.lerp(wanted_slope, quick(18.0)).normalize_or(Vec3::Y);
            let lie = Quat::from_rotation_arc(Vec3::Y, leg.slope);
            let upright = pose[leg.foot].rotation;
            let level = Quat::IDENTITY.slerp(lie, flat);
            let mut now: Vec<(usize, Transform)> = Vec::with_capacity(leg.parts.len());
            for part in &mut leg.parts {
                let above = self.joints[part.joint].parent;
                let start = if part.joint == leg.foot {
                    let turn = if goal.is_some() { level * upright } else { c.rotation };
                    Transform { translation: foot, rotation: turn, scale: c.scale }
                } else {
                    let parent = above.and_then(|above| now.iter().find(|(joint, _)| *joint == above));
                    let Some((_, parent)) = parent else { continue };
                    let own = above.map_or(Transform::IDENTITY, |above| {
                        let inverse = pose[above].compute_affine().inverse();
                        Transform::from_matrix((inverse * pose[part.joint].compute_affine()).into())
                    });
                    *parent * own
                };
                let mut place = start;
                let end = part.soles.last().map(|&sole| place.transform_vector(sole).with_y(0.0));
                if let Some(way) = end.and_then(Vec3::try_normalize) {
                    let axis = way.cross(Vec3::Y);
                    let raise = |angle: f32| Quat::from_axis_angle(axis, angle) * start.rotation;
                    place.rotation = raise(part.raised);
                    let mut more = f32::MIN;
                    if goal.is_some() && flat > 0.5 {
                        let far =
                            part.soles.last().map_or(0.0, |sole| place.transform_vector(*sole).length());
                        for &sole in &part.soles {
                            let at = place.transform_point(sole);
                            let away = (at - place.translation).dot(way);
                            let Some(ground) = feels.ground(at, leg.long * 0.5, leg.long * 0.5) else {
                                continue;
                            };
                            if away < far * 0.3 {
                                continue;
                            }
                            let clip = pose[part.joint].transform_point(sole).y - leg.floor;
                            let height =
                                ground.at.y + clip.max(0.0) / ground.up.y.max(0.5) - place.translation.y;
                            let have = at.y - place.translation.y;
                            more = more.max(height.atan2(away) - have.atan2(away));
                        }
                    }
                    // Without anything in reach it goes back to how it was.
                    let wanted = if more > f32::MIN { part.raised + more } else { 0.0 };
                    part.raised += (wanted.clamp(-0.9, 0.9) - part.raised) * quick(20.0);
                    place.rotation = raise(part.raised);
                }
                now.push((part.joint, place));
            }

            // Back to how each joint turns under its parent.
            let new_a = turn_a * a.rotation;
            let new_b = turn_b * b.rotation;
            let before = |joint: usize| {
                self.joints[joint].parent.map_or(body.rotation * self.place.rotation, |parent| {
                    body.rotation * pose[parent].rotation
                })
            };
            turned.push((leg.hip, before(leg.hip).inverse() * new_a));
            // Joints in between only go along.
            turned.push((leg.knee, (turn_a * before(leg.knee)).inverse() * new_b));
            for (joint, place) in &now {
                let above = self.joints[*joint].parent;
                let parent = above
                    .and_then(|above| now.iter().find(|(joint, _)| *joint == above))
                    .map_or(turn_b * before(*joint), |(_, parent)| parent.rotation);
                turned.push((*joint, parent.inverse() * place.rotation));
            }
        }
        (body, turned)
    }
}

/// How high a knee may be above its hip: a little more than the animation ever
/// has it when the animal sits. A leg that sticks up in the air looks broken.
fn knee_limit(hip: Vec3, knee: Vec3) -> f32 {
    (knee.y - hip.y).max(0.0) + hip.distance(knee) * 0.3
}

/// Where the knee is with the foot at `to`, and where the foot then is, both
/// seen from the hip.
///
/// The knee can be anywhere on a circle, and takes the place nearest to where
/// the animation has it. Turning the whole leg towards the foot instead would
/// throw the knee about, since the foot of a folded leg is right beside its hip.
fn knee_at([a, b, c]: [Vec3; 3], to: Vec3) -> [Vec3; 2] {
    let (upper, lower) = (a.distance(b), b.distance(c));
    let (short, long) = ((upper - lower).abs() * 1.01 + 1e-5, (upper + lower) * 0.998);
    let way = (to - a).try_normalize().or((c - a).try_normalize()).unwrap_or(Vec3::NEG_Y);
    let far = a.distance(to).clamp(short, long);
    // The middle of that circle, and how wide it is.
    let along = (upper * upper - lower * lower + far * far) / (2.0 * far);
    let wide = (upper * upper - along * along).max(0.0).sqrt();
    // The further the foot is from where the animation has it, the more the
    // knee points away from the body, rather than into it or up in the air.
    let away = (to.distance(c) / (upper * 0.5)).min(1.0);
    let out = Vec3::X * a.x.signum();
    let seen = b - a + out * upper * 0.7 * away;
    let knee = |low: f32| {
        let seen = seen + (Vec3::NEG_Y + out * 0.5) * upper * low;
        let aside = seen.reject_from_normalized(way);
        way * along + aside.try_normalize().unwrap_or_else(|| way.any_orthonormal_vector()) * wide
    };
    // Up in the air it is pulled down, by as little as will do.
    let limit = knee_limit(a, b);
    let (mut from, mut low) = (0.0, 0.0);
    if knee(0.0).y > limit {
        low = 1.5;
        for _ in 0..10 {
            let half = (from + low) / 2.0;
            if knee(half).y > limit { from = half } else { low = half }
        }
    }
    [knee(low), way * far]
}

/// How much higher than it should be a knee is with the foot at `to`.
fn too_high(joints: [Vec3; 3], to: Vec3) -> f32 {
    (knee_at(joints, to)[0].y - knee_limit(joints[0], joints[1]) - 1e-4).max(0.0)
}

/// The place nearest to `to` where the foot of a folded leg can be without its
/// knee going up in the air, which is a little further from under the hip.
fn beside_hip(joints: [Vec3; 3], to: Vec3) -> Vec3 {
    if too_high(joints, to) <= 0.0 {
        return to;
    }
    let [hip, knee, _] = joints;
    let upper = hip.distance(knee);
    let way = ((to - hip).with_y(0.0) + Vec3::X * hip.x.signum() * upper * 0.3).normalize_or(Vec3::X);
    let at = |by: f32| to + way * upper * by;
    let Some(far) = (1..14).map(|i| i as f32 * 0.1).find(|&by| too_high(joints, at(by)) <= 0.0) else {
        return to;
    };
    let (mut from, mut by) = (far - 0.1, far);
    for _ in 0..6 {
        let half = (from + by) / 2.0;
        if too_high(joints, at(half)) > 0.0 { from = half } else { by = half }
    }
    at(by)
}

/// How the two upper joints of a leg have to turn so that its foot comes to
/// `to`, or as near as it can, and where its knee then is, seen from the hip.
///
/// Between two ways to fold a leg the knee doesn't jump. From where it was,
/// `before`, it goes only this `part` of the way round to where it should be.
fn bend(joints: [Vec3; 3], to: Vec3, before: Option<Vec3>, part: f32) -> ([Quat; 2], Vec3) {
    let [a, b, c] = joints;
    let [knee, foot] = knee_at(joints, to);
    let way = foot.normalize_or(Vec3::NEG_Y);
    let aside = |knee: Vec3| knee.reject_from_normalized(way).try_normalize();
    let round = before.and_then(aside).zip(aside(knee)).map(|(was, wanted)| {
        let left = was.cross(wanted).dot(way).atan2(was.dot(wanted));
        Quat::from_axis_angle(way, -left * (1.0 - part))
    });
    let knee = round.map_or(knee, |round| round * knee);
    let turn = |before: Vec3, after: Vec3| {
        Quat::from_rotation_arc(before.normalize_or(Vec3::Y), after.normalize_or(Vec3::Y))
    };
    ([turn(b - a, knee), turn(c - b, foot - knee)], knee)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::TAU;

    use super::*;

    fn foot_after(joints: [Vec3; 3], to: Vec3, before: Option<Vec3>) -> (Vec3, Vec3) {
        let [a, b, c] = joints;
        let ([upper, lower], _) = bend(joints, to, before, 0.25);
        let knee = a + upper * (b - a);
        (knee, knee + lower * (c - b))
    }

    #[test]
    fn a_plane_lies_on_its_points() {
        let slope = |x: f32, z: f32| Vec3::new(x, 0.3 + 0.2 * x - 0.4 * z, z);
        let feet = [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.2, -1.0)].map(|(x, z)| (slope(x, z), 1.0));
        let (height, up) = plane(&feet);
        assert!((height - 0.3).abs() < 0.02, "{height}");
        assert!((up.x / up.y + 0.2).abs() < 0.02 && (up.z / up.y - 0.4).abs() < 0.02, "{up}");
        // Two feet beside each other on the same height: level.
        let (_, up) = plane(&[(Vec3::X, 1.0), (Vec3::NEG_X, 1.0)]);
        assert!(up.y > 0.999);
    }

    #[test]
    fn a_foot_reaches_where_it_should() {
        let leg = [Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.1, 0.55, 0.25), Vec3::new(0.0, 0.0, 0.05)];
        for to in [Vec3::new(0.0, 0.2, 0.1), Vec3::new(0.15, -0.02, 0.0), Vec3::new(-0.2, 0.3, 0.3), leg[2]] {
            let (knee, foot) = foot_after(leg, to, None);
            assert!(foot.distance(to) < 1e-3, "{foot} instead of {to}");
            // Bones don't stretch.
            assert!((knee.distance(leg[0]) - leg[1].distance(leg[0])).abs() < 1e-4);
        }
    }

    /// A frog's folded hind leg has its foot beside its hip.
    #[test]
    fn the_knee_of_a_folded_leg_stays_beside_the_body() {
        let leg = [Vec3::new(0.06, 0.1, -0.12), Vec3::new(0.16, 0.12, 0.02), Vec3::new(0.1, 0.02, -0.13)];
        let mut before: Option<Vec3> = None;
        for i in 0..25 {
            let (sin, cos) = (i as f32 * TAU / 24.0).sin_cos();
            let (knee, _) = foot_after(
                leg,
                leg[2] + Vec3::new(cos, 0.0, sin) * 0.07,
                before.map(|before| before - leg[0]),
            );
            assert!(knee.x > 0.08, "the knee is in the body, at {knee}");
            let up = (knee - leg[0]).normalize().y;
            assert!(up < 0.7, "the knee is up in the air, at {knee}");
            // A small step of the foot is a small one of the knee.
            let moved = before.map_or(0.0, |before| before.distance(knee));
            assert!(moved < 0.05, "the knee jumps by {moved} to {knee}");
            before = Some(knee);
        }
    }

    /// Wherever the foot is on uneven ground, no leg sticks up in the air.
    #[test]
    fn a_knee_never_goes_up_in_the_air() {
        let leg = [Vec3::new(0.05, 0.1, -0.12), Vec3::new(0.14, 0.11, -0.02), Vec3::new(0.1, 0.02, -0.16)];
        for i in 0..11 * 11 * 5 {
            let part = Vec3::new((i % 11) as f32, (i / 121) as f32, (i / 11 % 11) as f32);
            let to = Vec3::new(-0.05, -0.04, -0.3) + part * Vec3::new(0.025, 0.025, 0.035);
            let to = beside_hip(leg, to);
            let (knee, _) = foot_after(leg, to, None);
            let up = (knee - leg[0]).normalize().y;
            assert!(up < 0.55, "the knee is up in the air, {up:.2}, with the foot at {to}");
        }
    }

    #[test]
    fn a_foot_that_is_too_far_away_is_only_pointed_at() {
        let leg = [Vec3::Y, Vec3::new(0.0, 0.5, 0.2), Vec3::ZERO];
        let (_, foot) = foot_after(leg, Vec3::new(0.0, -3.0, 0.0), None);
        assert!(foot.x.abs() < 1e-3 && foot.z.abs() < 1e-3 && foot.y < 0.0, "{foot}");
    }
}
