//! Goes along with an animal that was clicked. The view can still be turned and
//! zoomed around it, and returns to where it was once the animal is let go.

use bevy::{ecs::system::SystemParam, prelude::*};

use crate::{
    camera::{self, Eye, Orbit},
    check::Tag,
    nature,
    physics::Physics,
    roam::Roamer,
};

/// Which animal is followed: its object, and which copy.
#[derive(Resource, Default)]
pub struct Follow {
    thing: Option<(usize, usize)>,
    /// A spot in the picture, from 0 to 1, that was clicked while only watching.
    pub spot: Option<Vec2>,
}

impl Follow {
    /// Follows this one, or lets go of it if it already is followed.
    pub fn toggle(&mut self, thing: (usize, usize)) {
        self.thing = Some(thing).filter(|_| self.thing != Some(thing));
    }

    pub fn start(&mut self, thing: (usize, usize)) {
        self.thing = Some(thing);
    }

    pub fn let_go(&mut self) {
        (self.thing, self.spot) = (None, None);
    }
}

pub struct FollowPlugin;

impl Plugin for FollowPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Follow>()
            .add_systems(Update, (click, along).chain().after(nature::live).before(camera::glide));
    }
}

/// How much of the picture's height an animal takes when it is followed.
const FILLS: f32 = 0.34;
/// How near to an animal a click has to be, as a part of the picture's height.
/// Most are small, and many don't sit still.
pub const SLACK: f32 = 0.03;
/// The view is free if this part of the way to the camera is.
const FREE: f32 = 0.98;
/// Seconds between two searches for a better view, which take many questions.
const LOOKS: f32 = 0.25;
/// Half as wide as the free way the camera needs.
const CAMERA: f32 = 0.07;

/// The animals of the scene, and what is known about them.
#[derive(SystemParam)]
pub struct Animals<'w, 's> {
    tags: Query<'w, 's, (&'static Tag, &'static ChildOf)>,
    roamers: Query<'w, 's, &'static Roamer>,
    physics: Option<Res<'w, Physics>>,
}

impl Animals<'_, '_> {
    /// Where the middle of its body is, and how long it is.
    fn find(&self, thing: (usize, usize)) -> Option<(Vec3, f32)> {
        self.all().find(|(one, ..)| *one == thing).map(|(_, at, long)| (at, long))
    }

    fn all(&self) -> impl Iterator<Item = ((usize, usize), Vec3, f32)> {
        self.tags.iter().filter_map(|(tag, above)| {
            let roamer = self.roamers.get(above.parent()).ok().filter(|roamer| !roamer.is_away())?;
            let at = self.physics.as_ref()?.body(roamer.body).translation();
            Some((tag.key(), at, roamer.length()))
        })
    }

    /// The animal at a spot in the picture, if no stone or soil hides it.
    pub fn at(
        &self,
        spot: Vec2,
        camera: &Camera,
        eye: &GlobalTransform,
        slack: f32,
    ) -> Option<(usize, usize)> {
        let size = camera.logical_viewport_size()?;
        let physics = self.physics.as_ref()?;
        let from = eye.translation();
        self.all()
            .filter_map(|(thing, at, long)| {
                let middle = camera.world_to_viewport(eye, at).ok()?;
                let end = camera.world_to_viewport(eye, at + eye.right() * long * 0.5).ok()?;
                let off = (middle - spot * size).length() / size.y;
                let near = (middle.distance(end) / size.y * 0.8).max(slack);
                (off < near && physics.free_way(at, from, 0.0) > 0.99).then_some((thing, off))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(thing, _)| thing)
    }
}

/// While only watching, a click on an animal follows it, and one beside all of
/// them lets go.
fn click(
    mut follow: ResMut<Follow>,
    camera: Single<(&Camera, &GlobalTransform), With<Eye>>,
    animals: Animals,
) {
    let Some(spot) = follow.spot.take() else { return };
    let (camera, eye) = *camera;
    match animals.at(spot, camera, eye, SLACK) {
        Some(thing) => follow.toggle(thing),
        None => follow.let_go(),
    }
}

/// Keeps the camera with the animal.
fn along(
    mut follow: ResMut<Follow>,
    mut orbit: ResMut<Orbit>,
    animals: Animals,
    time: Res<Time<Real>>,
    mut before: Local<Option<(usize, usize)>>,
    mut waited: Local<f32>,
) {
    let _timed = crate::times::rest_of("following");
    let found = follow.thing.and_then(|thing| Some((thing, animals.find(thing)?)));
    let Some((thing, (at, long))) = found else {
        // Let go, eaten, or in another scene.
        if before.take().is_some() {
            follow.thing = None;
            orbit.go_back();
        }
        return;
    };
    if *before != Some(thing) {
        *before = Some(thing);
        *waited = LOOKS;
        let high = 2.0 * (orbit.fov().to_radians() / 2.0).tan();
        orbit.approach((long / (FILLS * high)).clamp(0.6, 5.0));
    } else if !orbit.is_along() {
        // The view was slid away from it.
        follow.thing = None;
        *before = None;
        return;
    }
    let Some(physics) = &animals.physics else { return };
    // Where soil or a stone is in the way, it looks from higher up or from
    // beside that, and stays there until its own view is free again.
    let far = orbit.distance();
    let room = |off: Vec2| physics.free_way(at, at + orbit.way(off) * far, CAMERA);
    let mut best = (Vec2::ZERO, room(Vec2::ZERO));
    let kept = orbit.off();
    *waited += time.delta_secs();
    if best.1 < FREE && *waited < LOOKS {
        best = (kept, room(kept));
    } else if best.1 < FREE {
        *waited = 0.0;
        let steps =
            (0..4).flat_map(|up| (-4..=4).map(move |side| Vec2::new(side as f32 * 0.35, up as f32 * 0.3)));
        let mut others: Vec<_> = steps.collect();
        others.sort_by(|a, b| a.distance(kept).total_cmp(&b.distance(kept)));
        for off in others {
            let free = room(off);
            if free > best.1 + 0.02 {
                best = (off, free);
            }
            if free > FREE {
                break;
            }
        }
    }
    let part = 1.0 - (-3.0 * time.delta_secs()).exp();
    // It moves with every picture, which is no change of the lens or the light.
    orbit.bypass_change_detection().go_along(at, best.0, best.1, part);
}
