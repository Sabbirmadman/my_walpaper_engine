//! Someone small in the tank, who is steered with the keys and the mouse and
//! through whose eyes one sees.
//!
//! Physics moves them like everything else. They are a body with real weight.
//! Their legs hold it up and push it along, only as hard as legs can and only
//! where they reach the ground. Water carries them and takes them along.

use bevy::prelude::*;
use rapier3d::{
    parry::query::ShapeCastOptions,
    prelude::{
        CoefficientCombineRule, ColliderBuilder, ColliderHandle, Pose, RigidBodyBuilder, RigidBodyHandle,
        SharedShape,
    },
};

use crate::{
    camera::{self, Eyes, Orbit},
    nature,
    pace::Pace,
    physics::{ANIMAL, FIXED, LOOSE, Physics, WALL, filter, groups},
    soil::Soil,
    water::Pool,
};

/// What they are told to do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    /// To the right and ahead, each from -1 to 1.
    pub way: Vec2,
    pub fast: bool,
    pub jump: bool,
    pub low: bool,
}

impl Wish {
    /// From the names of all keys that are held now, such as `w d shift`.
    pub fn of(keys: &str) -> Self {
        let held = |name: &str| keys.split(' ').any(|key| key == name) as u8 as f32;
        Self {
            way: Vec2::new(held("d") - held("a"), held("w") - held("s")),
            fast: held("shift") > 0.0,
            jump: held("space") > 0.0,
            low: held("c") > 0.0,
        }
    }
}

// All lengths are parts of how tall they are, and all speeds are parts of
// `pace`, so that small and large people move alike.
/// Half as wide as they are.
const HALF: f32 = 0.13;
/// So high above the ground the body begins. Below are only legs, which step
/// over whatever is lower.
const KNEE: f32 = 0.27;
const EYES: f32 = 0.93;
/// How much is left of their height when they crouch.
const LOW: f32 = 0.6;
/// How much steeper than this ground is not stood on: the height of a unit
/// that points away from it.
const STEEP: f32 = 0.62;
const WALK: f32 = 0.36;
const RUN: f32 = 0.85;
const CREEP: f32 = 0.18;
const SWIM: f32 = 0.24;
/// Upwards at the start of a jump. It takes them about 0.4 of their height up.
const JUMP: f32 = 0.9;
const CLIMB: f32 = 0.6;
/// How well feet hold, as a part of the weight on them.
const GRIP: f32 = 1.3;
/// The strongest push of the legs, as a part of their weight.
const LEGS: f32 = 5.0;
/// How fast water takes them along.
const DRAG: f32 = 0.6;
/// People weigh about as much as water, and with air in their lungs a bit less.
const LIFT: f32 = 1.03;
/// So many places are compared before someone is put in.
const CHOICE: usize = 24;
/// In so many directions they look around for the best view.
const TURNS: usize = 16;

/// How fast something this tall moves by nature.
fn pace_of(tall: f32, gravity: f32) -> f32 {
    (tall * gravity).sqrt()
}

/// What of them is in the physics.
#[derive(Clone, Copy, Debug)]
struct Body {
    handle: RigidBodyHandle,
    collider: ColliderHandle,
    /// 1 if they stand, `LOW` if they crouch.
    up: f32,
    /// How high the eyes are above the middle of the body. This glides, or every
    /// pebble would shake the view.
    eyes: f32,
    stands: bool,
    /// How much of them is below the water, from 0 to 1.
    wet: f32,
    /// A jump needs the key to be let go in between.
    jumped: bool,
}

#[derive(Resource)]
pub struct Player {
    playing: bool,
    /// How tall they are.
    tall: f32,
    pub wish: Wish,
    /// The screen with this point shows what they see, in the engine's own window.
    window: Option<IVec2>,
    /// Whether that window has to come to the front.
    calls: bool,
    /// To the left and up, in radians.
    turn: f32,
    tilt: f32,
    body: Option<Body>,
    /// Where their feet were, so that they stay there while the tank is changed.
    last: Option<Vec3>,
}

impl Default for Player {
    fn default() -> Self {
        Self {
            playing: false,
            tall: 0.7,
            wish: Wish::default(),
            window: None,
            calls: false,
            turn: 0.0,
            tilt: 0.0,
            body: None,
            last: None,
        }
    }
}

impl Player {
    /// With a point of a screen, that one shows it in the engine's own window.
    pub fn enter(&mut self, window: Option<IVec2>) {
        if self.playing {
            self.calls = window.is_some();
            return;
        }
        (self.playing, self.window, self.calls) = (true, window, false);
    }

    pub fn is_inside(&self) -> bool {
        self.playing && self.body.is_some()
    }

    pub fn wants_window(&self) -> Option<IVec2> {
        self.window
    }

    /// Whether the window has to come to the front, which is only asked once.
    pub fn calls_window(&mut self) -> bool {
        std::mem::take(&mut self.calls)
    }

    pub fn leave(&mut self) {
        self.playing = false;
        self.wish = Wish::default();
    }

    /// The mouse moved: this far to the right and down, in radians.
    pub fn look(&mut self, right: f32, down: f32) {
        self.turn = (self.turn - right).rem_euclid(std::f32::consts::TAU);
        self.tilt = (self.tilt - down).clamp(-1.5, 1.5);
    }

    /// Everything was built anew, and what was in the old physics is gone.
    pub fn tank_changed(&mut self, tall: f32, other_scene: bool) {
        (self.body, self.tall) = (None, tall);
        if other_scene {
            if self.playing {
                eprintln!("@inside false");
            }
            self.leave();
            self.last = None;
        }
    }

    /// The body's middle above the feet, and half the length of its straight part.
    fn sizes(&self, up: f32) -> (f32, f32) {
        let (low, high) = (KNEE * up, up);
        ((low + high) / 2.0 * self.tall, ((high - low) / 2.0 - HALF).max(0.01) * self.tall)
    }

    fn facing(&self) -> Quat {
        Quat::from_rotation_y(self.turn)
    }

    /// Looks for a place to stand: dry, open, on the ground, and not far from
    /// `near`. Also says which way to look there.
    fn find_place(
        &self,
        physics: &Physics,
        soil: Option<&Soil>,
        pool: &Pool,
        near: Vec3,
        middle: Vec3,
    ) -> Option<(Vec3, f32)> {
        let (low, high) = match (physics.inside, soil) {
            (Some(inside), _) => (inside.low, inside.high),
            (None, Some(soil)) => {
                let (middle, size, _) = soil.room();
                (middle - size / 2.0, middle + size / 2.0 + Vec3::Y * self.tall * 4.0)
            }
            (None, None) => (middle - 5.0, middle + 5.0),
        };
        let edge = Vec3::new(1.0, 0.0, 1.0) * self.tall * 0.5;
        let (low, high) = (low + edge, high - edge);
        let near = near.clamp(low.min(high), high.max(low));
        let step = self.tall * 0.4;
        let count = ((high - low) / step).max(Vec3::ZERO).as_uvec3().min(UVec3::splat(200));
        let mut places: Vec<_> = (0..=count.x)
            .flat_map(|x| (0..=count.z).map(move |z| low + Vec3::new(x as f32, 0.0, z as f32) * step))
            .collect();
        places.push(near);
        places.sort_by(|a, b| a.xz().distance(near.xz()).total_cmp(&b.xz().distance(near.xz())));
        // Outside a round jar is the table that it stands on.
        let round = soil.map(Soil::room).filter(|room| room.2);
        let within = |at: Vec3| {
            let low = at.cmpge(low.with_y(f32::MIN)).all() && at.cmple(high.with_y(f32::MAX)).all();
            low && round.is_none_or(|(middle, size, _)| {
                at.xz().distance(middle.xz()) < size.x.min(size.z) / 2.0 - edge.x
            })
        };
        // A few near ones that are apart from each other, and of these the one
        // with the best view, even if it is a bit further away.
        let mut found: Vec<Vec3> = Vec::new();
        for place in places {
            let apart = |feet: &Vec3| feet.xz().distance(place.xz()) > self.tall;
            if within(place) && found.iter().all(apart) {
                found.extend(self.stands_at(physics, soil, pool, place, high.y));
            }
            if found.len() == CHOICE {
                break;
            }
        }
        let rated = found.into_iter().map(|feet| {
            let (turn, view) = self.best_view(physics, feet, middle, &within);
            (feet, turn, view - feet.xz().distance(near.xz()) / (12.0 * self.tall))
        });
        rated.max_by(|a, b| a.2.total_cmp(&b.2)).map(|(feet, turn, _)| (feet, turn))
    }

    /// Which way to look from there, and how much there is to see, from 0 to about 1.
    fn best_view(
        &self,
        physics: &Physics,
        feet: Vec3,
        middle: Vec3,
        within: &impl Fn(Vec3) -> bool,
    ) -> (f32, f32) {
        let eyes = feet + Vec3::Y * EYES * self.tall;
        let far = self.tall * 6.0;
        let seen = |turn: f32, up: f32| {
            let way = Quat::from_euler(EulerRot::YXZ, turn, up, 0.0) * Vec3::NEG_Z * far;
            let free = physics.free_way(eyes, eyes + way, 0.02 * self.tall);
            // Leaves are nothing solid, but they are in the way of the eyes.
            let leaf = (1..=20).map(|i| i as f32 / 20.0).find(|&part| physics.leaves.any(eyes + way * part));
            let free = free.min(leaf.unwrap_or(1.0));
            // Beyond the glass is only the room.
            if within(eyes + way * free) { free } else { 0.2 }
        };
        let turn = |i: usize| i as f32 / TURNS as f32 * std::f32::consts::TAU;
        let all: [f32; TURNS] = std::array::from_fn(|i| {
            [0.05, -0.15, -0.4].map(|up| seen(turn(i), up)).iter().sum::<f32>() / 3.0
        });
        let to_middle = (middle - feet).with_y(0.0).normalize_or(Vec3::NEG_Z);
        let views = (0..TURNS).map(|i| {
            let (left, right) = (all[(i + 1) % TURNS], all[(i + TURNS - 1) % TURNS]);
            let ahead = Quat::from_rotation_y(turn(i)) * Vec3::NEG_Z;
            let view = 0.5 * all[i] + 0.25 * (left + right);
            (turn(i), view + 0.15 * ahead.dot(to_middle))
        });
        views.max_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or_default()
    }

    /// Where the feet are if they can stand at this place.
    fn stands_at(
        &self,
        physics: &Physics,
        soil: Option<&Soil>,
        pool: &Pool,
        place: Vec3,
        top: f32,
    ) -> Option<Vec3> {
        // Not on a tree, but on the ground below it.
        let from = soil.map_or(top, |soil| soil.height(place.x, place.z) + self.tall * 0.3);
        let ground = physics.below(place.with_y(from), 100.0, FIXED)?;
        let feet = place.with_y(ground.height);
        let wet = pool.level(place.x, place.z).is_some_and(|level| level > ground.height + 0.02 * self.tall);
        if wet || ground.up.y < 0.85 {
            return None;
        }
        let (middle, half) = self.sizes(1.0);
        let shape = SharedShape::capsule_y(half, HALF * self.tall);
        let pose = Pose::from_translation(feet + Vec3::Y * middle);
        let all = filter(FIXED | WALL | LOOSE | ANIMAL);
        let query = physics.world.query_pipeline_with_filter(all);
        let free = query.intersect_shape(pose, &*shape.0).next().is_none();
        free.then_some(feet)
    }

    /// Puts them in with their feet there. From then on only forces move them.
    fn put_in(&mut self, physics: &mut Physics, feet: Vec3) {
        let (middle, half) = self.sizes(1.0);
        // Someone of 1.75 m weighs 70 kg, and water weighs 1 here.
        let mass = 0.07 * (self.tall / 1.75).powi(3);
        let collider = ColliderBuilder::capsule_y(half, HALF * self.tall)
            .mass(mass)
            .friction(0.0)
            .friction_combine_rule(CoefficientCombineRule::Min)
            .collision_groups(groups(ANIMAL, FIXED | WALL | LOOSE | ANIMAL));
        let body = RigidBodyBuilder::dynamic()
            .translation(feet + Vec3::Y * middle)
            .lock_rotations()
            .can_sleep(false)
            .ccd_enabled(true);
        let (handle, collider) = physics.world.insert(body, collider);
        let eyes = EYES * self.tall - middle;
        self.body = Some(Body { handle, collider, up: 1.0, eyes, stands: true, wet: 0.0, jumped: false });
        self.last = Some(feet);
    }

    fn take_out(&mut self, physics: &mut Physics) {
        if let Some(body) = self.body.take() {
            physics.remove(body.handle);
        }
        self.last = None;
    }

    /// The first thing below a ball that sinks from there: how far it gets,
    /// where they touch, which way that faces, and what it is.
    fn feel(
        physics: &Physics,
        own: RigidBodyHandle,
        from: Vec3,
        way: Vec3,
        radius: f32,
        reach: f32,
    ) -> Option<(f32, Vec3, Vec3, ColliderHandle)> {
        let options =
            ShapeCastOptions { max_time_of_impact: reach, stop_at_penetration: false, ..Default::default() };
        let filter = filter(FIXED | WALL | LOOSE).exclude_rigid_body(own);
        let ball = SharedShape::ball(radius);
        let (what, hit) =
            physics.world.cast_shape(&Pose::from_translation(from), way, &*ball.0, options, filter)?;
        let normal = if hit.normal1.dot(way) > 0.0 { -hit.normal1 } else { hit.normal1 };
        Some((hit.time_of_impact, hit.witness1, normal, what))
    }

    /// What the legs, arms and water do to them, for so many seconds.
    pub fn act(&mut self, physics: &mut Physics, pool: &mut Pool, seconds: f32) {
        let Some(mut own) = self.body else { return };
        let (tall, gravity) = (self.tall, physics.gravity());
        let pace = pace_of(tall, gravity);
        let radius = HALF * tall;
        let wish = self.wish;

        // Crouching, and standing up again where nothing is in the way.
        let mut up = if wish.low && own.wet < 0.6 { LOW } else { 1.0 };
        let at = physics.body(own.handle).translation();
        if up > own.up {
            let (_, half) = self.sizes(own.up);
            let head = at + Vec3::Y * half;
            let rise = (up - own.up) * tall;
            if Self::feel(physics, own.handle, head, Vec3::Y, radius * 0.95, rise).is_some() {
                up = own.up;
            }
        }
        if up != own.up {
            let most = seconds * 3.0;
            let new = own.up + (up - own.up).clamp(-most, most);
            // The feet stay where they are.
            let moved = self.sizes(new).0 - self.sizes(own.up).0;
            own.up = new;
            let shape = SharedShape::capsule_y(self.sizes(new).1, radius);
            if let Some(collider) = physics.world.colliders.get_mut(own.collider) {
                collider.set_shape(shape);
            }
            if own.stands {
                physics.body_mut(own.handle).set_translation(at + Vec3::Y * moved, true);
            }
        }

        let body = physics.body(own.handle);
        let (at, speed, mass) = (body.translation(), body.linvel(), body.mass());
        let (middle, half) = self.sizes(own.up);
        let knee = KNEE * own.up * tall;
        let feet = at.y - middle;
        let length = own.up * tall;
        let level = pool.level(at.x, at.z);
        let wet = level.map_or(0.0, |level| ((level - feet) / length).clamp(0.0, 1.0));

        // Legs reach a little further down than they stand, to hold on downhill.
        let ball = radius * 0.7;
        let from = at - Vec3::Y * half;
        let rest = middle - half - ball;
        let reach = rest + knee * 0.5;
        let below = Self::feel(physics, own.handle, from, Vec3::NEG_Y, ball, reach);
        // A stone's edge faces sideways, but what is right below it carries.
        let level_below =
            physics.below(at, middle + knee * 0.5, FIXED | LOOSE).is_some_and(|it| it.up.y > STEEP);
        let below = below.filter(|(_, _, up, _)| up.y > STEEP || level_below);
        let swims = wet > 0.75 && !(below.is_some() && wet < 0.8);
        let rising = own.jumped && speed.y > 0.1 * pace;

        let facing = self.facing();
        let way = wish.way.clamp_length_max(1.0);
        let along = facing * Vec3::new(way.x, 0.0, -way.y);
        // All of this is what each second changes of their speed.
        let mut push = Vec3::ZERO;
        own.stands = false;
        if let Some((far, spot, up, what)) = below.filter(|_| !swims && !rising) {
            own.stands = far < rest + knee * 0.25;
            // Like a spring that doesn't swing.
            let firm = 5.0 * pace / tall * 0.7;
            // Uphill the ground comes up to them all the time.
            let rises = -(speed.x * up.x + speed.z * up.z) / up.y.max(0.4);
            let sinks = rises.clamp(-pace, pace) - speed.y;
            let hold = gravity * (1.0 - wet * LIFT) + (rest - far) * firm * firm + sinks * 2.0 * firm;
            let hold = hold.clamp(0.0, LEGS * gravity);
            push.y += hold;
            let how = if wish.low {
                CREEP
            } else if wish.fast {
                RUN
            } else {
                WALK
            };
            let wanted = along * how * pace * (1.0 - wet * 0.5);
            let missing = (wanted - speed.with_y(0.0)) / (0.45 * tall / pace);
            // Feet that hardly touch hardly hold.
            push += missing.clamp_length_max(GRIP * hold.min(1.5 * gravity));
            // What carries them feels their weight.
            let other = physics.world.colliders.get(what).and_then(|what| what.parent());
            if let Some(other) = other.and_then(|other| physics.world.bodies.get_mut(other))
                && other.is_dynamic()
            {
                other.apply_impulse_at_point(Vec3::NEG_Y * hold * mass * seconds, spot, true);
            }
            if wish.jump && !own.jumped {
                own.jumped = true;
                own.stands = false;
                let body = physics.body_mut(own.handle);
                body.apply_impulse(Vec3::Y * (JUMP * pace - speed.y).max(0.0) * mass, true);
            }
        } else if swims {
            // They go where they look. Without any wish they stay at the top.
            let look = facing * Quat::from_rotation_x(self.tilt);
            let mut wanted = look * Vec3::new(way.x, 0.0, -way.y) * SWIM * pace;
            if wish.fast {
                wanted *= 1.6;
            }
            let head = level.unwrap_or(feet) - (feet + 0.84 * length);
            let dives = wish.low || wanted.y < -0.05 * pace;
            if wish.low {
                wanted.y -= SWIM * pace;
            } else if wish.jump {
                wanted.y += SWIM * pace;
            } else if !dives && head < 0.3 * tall {
                wanted.y = wanted.y.max((head * 4.0 / tall).clamp(-1.0, 1.0) * SWIM * pace);
            }
            let flow = pool.flow(at.x, at.z);
            let missing = (wanted + Vec3::new(flow.x, 0.0, flow.y) - speed) * 6.0;
            push += missing.clamp_length_max(0.35 * gravity);
        } else {
            // In the air only a little can be done.
            let wanted = along * WALK * pace;
            let missing = (wanted - speed.with_y(0.0)) * 4.0;
            if way != Vec2::ZERO && speed.with_y(0.0).dot(along) < WALK * pace {
                push += missing.clamp_length_max(0.15 * gravity);
            }
        }
        own.jumped &= wish.jump || rising;

        // Hands pull them up on what is not higher than their head.
        if (!own.stands || wet > 0.3) && way.y > 0.0 && (wish.jump || wet > 0.3) {
            let ahead = facing * Vec3::NEG_Z;
            let over = at + ahead * (radius + 0.12 * tall);
            let top = feet + 1.1 * length;
            let ledge = physics.below(over.with_y(top), top - feet - knee * 0.5, FIXED);
            if ledge.is_some_and(|ledge| ledge.up.y > 0.5) && speed.y < CLIMB * pace {
                let lift = (CLIMB * pace - speed.y) * 10.0 + gravity;
                push.y = push.y.max(lift.min(2.5 * gravity));
            }
        }

        if wet > 0.0 {
            push.y += gravity * LIFT * wet;
            let flow = pool.flow(at.x, at.z);
            push += (Vec3::new(flow.x, 0.0, flow.y) - speed) * DRAG * wet * pace / tall;
            if own.wet == 0.0 && speed.y < -0.3 * pace {
                pool.splash(at.x, at.z, radius * 1.5, (-speed.y * 0.006).min(0.03));
            }
        }
        own.wet = wet;
        let body = physics.body_mut(own.handle);
        body.reset_forces(false);
        body.add_force(push * mass, true);
        self.body = Some(own);
    }

    /// Frees them if they got below the ground after all.
    pub fn stay_above(&mut self, physics: &mut Physics, soil: Option<&Soil>) {
        let Some(own) = self.body else { return };
        physics.keep_in(own.handle, Vec3::new(HALF, 0.0, HALF) * self.tall);
        // Only straight panes are known there. A round jar and a tank without
        // glass end where their ground does.
        if let (None, Some(soil)) = (physics.inside, soil) {
            let (middle, size, round) = soil.room();
            let edge = size / 2.0 - Vec3::new(1.0, 0.0, 1.0) * HALF * self.tall;
            let body = physics.body_mut(own.handle);
            let off = (body.translation() - middle).with_y(0.0);
            let kept = if round { off.clamp_length_max(edge.x.min(edge.z)) } else { off.clamp(-edge, edge) };
            if let Some(back) = (kept - off).try_normalize() {
                body.set_translation(body.translation() + kept - off, true);
                let speed = body.linvel();
                body.set_linvel(speed - back * speed.dot(back).min(0.0), true);
            }
        }
        let at = physics.body(own.handle).translation();
        let (middle, _) = self.sizes(own.up);
        let floor = soil
            .map(|soil| soil.height(at.x, at.z))
            .or(physics.inside.map(|inside| inside.low.y))
            .unwrap_or(f32::MIN);
        if at.y < floor {
            let body = physics.body_mut(own.handle);
            body.set_translation(at.with_y(floor + middle), true);
            body.set_linvel(Vec3::ZERO, true);
        }
        self.last = Some(at.with_y(at.y - middle));
    }
}

/// Puts them in and takes them out, and lends the camera their eyes.
fn see(
    mut player: ResMut<Player>,
    physics: Option<ResMut<Physics>>,
    soil: Option<Res<Soil>>,
    pool: Res<Pool>,
    mut orbit: ResMut<Orbit>,
    mut pace: ResMut<Pace>,
    time: Res<Time>,
    mut said: Local<f32>,
) {
    let Some(mut physics) = physics else { return };
    pace.play(player.playing);
    if !player.playing {
        if player.body.is_some() {
            player.take_out(&mut physics);
            eprintln!("@inside false");
        }
        if orbit.eyes().is_some() {
            orbit.look_through(None);
        }
        return;
    }
    if player.body.is_none() {
        let (camera, middle) = orbit.stands();
        let near = player.last.unwrap_or(camera);
        let Some((feet, view)) = player.find_place(&physics, soil.as_deref(), &pool, near, middle) else {
            eprintln!("@inside nowhere");
            player.leave();
            return;
        };
        if player.last.is_none() {
            (player.turn, player.tilt) = (view, -0.08);
        }
        player.put_in(&mut physics, feet);
        eprintln!("@inside {}", if player.window.is_some() { "window" } else { "true" });
    }
    let (tall, turn, tilt) = (player.tall, player.turn, player.tilt);
    let Some(mut own) = player.body else { return };
    let middle = player.sizes(own.up).0;
    let wanted = EYES * own.up * tall - middle;
    let body = physics.body(own.handle);
    // The legs give way under them, and the head stays calmer than the hips.
    let step = body.linvel().y * time.delta_secs();
    let glide = (-14.0 * time.delta_secs()).exp();
    let kept = if own.stands { (own.eyes - wanted - step) * glide } else { (own.eyes - wanted) * glide };
    own.eyes = wanted + kept.clamp(-0.12 * tall, 0.012 * tall);
    let at = body.translation() + Vec3::Y * own.eyes;
    let look = Quat::from_euler(EulerRot::YXZ, turn, tilt, 0.0);
    // Nothing about its own view is new, only where the eyes are.
    orbit.bypass_change_detection().look_through(Some(Eyes { at, turn: look, near: 0.028 * tall }));
    if std::env::var_os("TERRARIUM_STEPS").is_some() {
        *said += time.delta_secs();
        if *said > 0.1 {
            *said = 0.0;
            let feet = body.translation() - Vec3::Y * middle;
            let ground = soil.as_ref().map_or(0.0, |soil| soil.height(feet.x, feet.z));
            eprintln!(
                "@step {{\"feet\":[{:.3},{:.3},{:.3}],\"ground\":{ground:.3},\"turn\":{turn:.3},\"speed\":{:.2},\"stands\":{},\"wet\":{:.2}}}",
                feet.x,
                feet.y,
                feet.z,
                body.linvel().length(),
                own.stands,
                own.wet
            );
        }
    }
    player.body = Some(own);
}

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Player>().add_systems(Update, see.after(nature::live).before(camera::glide));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{physics::Group, scene::Terrain};

    const STEP: f32 = 1.0 / 60.0;

    /// Flat ground, and someone who stands on it.
    fn flat() -> (Physics, Soil, Player) {
        ground([12.0, 8.0], false)
    }

    fn ground(size: [f32; 2], round: bool) -> (Physics, Soil, Player) {
        let terrain = Terrain {
            size,
            round,
            height: 0.5,
            hills: vec![],
            streams: vec![],
            shelves: vec![],
            rough: 0.0,
            seed: 1,
        };
        let soil = Soil::new("ground", &terrain, Vec3::ZERO);
        let mut physics = Physics::new(30.0);
        physics.follow(&soil);
        physics.step(STEP);
        let mut player = Player { playing: true, ..default() };
        let feet = Vec3::new(0.0, soil.height(0.0, 0.0), 0.0);
        player.put_in(&mut physics, feet);
        (physics, soil, player)
    }

    fn wait(player: &mut Player, physics: &mut Physics, soil: &Soil, seconds: f32) -> Vec3 {
        let mut pool = Pool::default();
        for _ in 0..(seconds / STEP) as u32 {
            player.act(physics, &mut pool, STEP);
            physics.step(STEP);
            player.stay_above(physics, Some(soil));
        }
        player.last.unwrap()
    }

    fn block(physics: &mut Physics, middle: Vec3, half: Vec3) {
        let collider = ColliderBuilder::cuboid(half.x, half.y, half.z).translation(middle);
        let all = ANIMAL | LOOSE;
        physics.world.insert_collider(collider.collision_groups(groups(FIXED, all)), None);
    }

    #[test]
    fn they_stand_still_where_they_are_put() {
        let (mut physics, soil, mut player) = flat();
        let feet = wait(&mut player, &mut physics, &soil, 3.0);
        assert!(feet.xz().length() < 0.01, "{feet}");
        assert!((feet.y - soil.height(0.0, 0.0)).abs() < 0.03, "{feet}");
    }

    #[test]
    fn they_start_inside_a_round_jar() {
        let (physics, soil, player) = ground([8.0, 8.0], true);
        let outside = Vec3::new(3.9, 3.0, 3.9);
        let found = player.find_place(&physics, Some(&soil), &Pool::default(), outside, Vec3::ZERO);
        let (feet, _) = found.unwrap();
        assert!(feet.xz().length() < 4.0, "{feet}");
        assert!((feet.y - soil.height(feet.x, feet.z)).abs() < 0.05, "{feet}");
    }

    #[test]
    fn they_stay_inside_a_round_jar() {
        let (mut physics, soil, mut player) = ground([8.0, 8.0], true);
        player.look(0.7, 0.0);
        player.wish = Wish::of("w shift");
        let feet = wait(&mut player, &mut physics, &soil, 6.0);
        assert!((3.5..4.0).contains(&feet.xz().length()), "{feet}");
        assert!((feet.y - soil.height(feet.x, feet.z)).abs() < 0.05, "{feet}");
    }

    #[test]
    fn keys_move_them_the_way_they_look() {
        let (mut physics, soil, mut player) = flat();
        player.wish = Wish::of("w");
        let walked = wait(&mut player, &mut physics, &soil, 1.0);
        assert!(walked.z < -1.0 && walked.x.abs() < 0.05, "{walked}");
        player.look(std::f32::consts::FRAC_PI_2, 0.0);
        player.wish = Wish::of("w shift");
        let ran = wait(&mut player, &mut physics, &soil, 1.0) - walked;
        assert!(ran.x > 1.8 * -walked.z, "to the right, and faster: {ran}");
        player.wish = Wish::default();
        let stopped = wait(&mut player, &mut physics, &soil, 0.5);
        assert!(stopped.distance(wait(&mut player, &mut physics, &soil, 0.5)) < 0.02);
    }

    #[test]
    fn a_jump_goes_up_and_comes_down_once() {
        let (mut physics, soil, mut player) = flat();
        let ground = wait(&mut player, &mut physics, &soil, 0.5).y;
        player.wish = Wish::of("space");
        let mut highest = 0.0_f32;
        for _ in 0..60 {
            highest = highest.max(wait(&mut player, &mut physics, &soil, 1.01 * STEP).y - ground);
        }
        assert!((0.2..0.4).contains(&highest), "{highest}");
        // The key is still held.
        let after = wait(&mut player, &mut physics, &soil, 0.2).y;
        assert!((after - ground).abs() < 0.03, "{after}");
    }

    #[test]
    fn they_go_up_steps_but_not_through_walls() {
        let (mut physics, soil, mut player) = flat();
        let ground = soil.height(0.0, 0.0);
        block(&mut physics, Vec3::new(0.0, ground, -1.0), Vec3::new(1.0, 0.14, 0.4));
        block(&mut physics, Vec3::new(0.0, ground, -2.5), Vec3::new(3.0, 2.0, 0.1));
        player.wish = Wish::of("w shift");
        let mut highest = f32::MIN;
        for _ in 0..180 {
            let feet = wait(&mut player, &mut physics, &soil, 1.01 * STEP);
            highest = highest.max(feet.y);
            assert!(feet.z > -2.4 + HALF * player.tall - 0.01, "in the wall: {feet}");
        }
        assert!(highest > ground + 0.12, "over the step: {highest}");
        assert!(player.last.unwrap().z < -2.0, "to the wall: {:?}", player.last);
    }

    #[test]
    fn who_crouches_gets_under_things_and_stays_low_there() {
        let (mut physics, soil, mut player) = flat();
        let ground = soil.height(0.0, 0.0);
        let roof = ground + 0.8 * player.tall;
        block(&mut physics, Vec3::new(0.0, roof + 0.5, -2.0), Vec3::new(3.0, 0.5, 1.0));
        player.wish = Wish::of("w");
        let held = wait(&mut player, &mut physics, &soil, 2.0);
        assert!(held.z > -1.1, "too tall: {held}");
        player.wish = Wish::of("w c");
        let under = wait(&mut player, &mut physics, &soil, 2.0);
        assert!(under.z < -1.4, "{under}");
        player.wish = Wish::default();
        wait(&mut player, &mut physics, &soil, 1.0);
        assert!(player.body.unwrap().up < 0.85, "stands in the roof");
    }

    #[test]
    fn a_loose_stone_gives_way() {
        let (mut physics, soil, mut player) = flat();
        let ground = soil.height(0.0, 0.0);
        let body = RigidBodyBuilder::dynamic().translation(Vec3::new(0.0, ground + 0.13, -1.0));
        let stone = ColliderBuilder::ball(0.13).density(0.4).collision_groups(groups(LOOSE, Group::ALL));
        let stone = physics.world.insert(body, stone).0;
        player.wish = Wish::of("w");
        wait(&mut player, &mut physics, &soil, 2.0);
        let moved = physics.body(stone).translation();
        assert!(moved.xz().distance(Vec2::new(0.0, -1.0)) > 0.1, "{moved}");
    }
}
