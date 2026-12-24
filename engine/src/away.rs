//! An animal that isn't there, because it is not born yet or was eaten, costs
//! next to nothing: its model is switched off with all its joints, so nothing
//! moves, animates or draws it, until the animal is there again.

use bevy::{ecs::entity_disabling::Disabled, prelude::*};

use crate::{check::Tag, legs::Legs, library::Part, roam::Roamer};

pub struct AwayPlugin;

impl Plugin for AwayPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, switch.after(crate::hunt::watch));
    }
}

/// Pictures for which a model is hidden before it is switched off, so that what
/// draws it has let go of it.
const LETS_GO: u8 = 10;

/// On an animal: whether its model is switched off.
#[derive(Component, Default)]
pub struct Model {
    hidden: u8,
    is_off: bool,
}

fn switch(
    mut commands: Commands,
    mut animals: Query<(&Roamer, &mut Model, &Children, Option<&Legs>)>,
    tagged: Query<(), With<Tag>>,
    (coming, drawn): (Query<(), With<Part>>, Query<(), With<Mesh3d>>),
    below: Query<&Children>,
) {
    for (roamer, mut model, parts, legs) in &mut animals {
        // A little too soon, as its joints have to be there with it.
        if roamer.is_here_soon() {
            if model.is_off {
                for &part in parts {
                    commands.entity(part).remove_recursive::<Children, Disabled>();
                }
            }
            if model.hidden > 0 {
                *model = Model::default();
            }
            continue;
        }
        if model.is_off {
            continue;
        }
        // All of it has to be there first, and its legs known.
        let has_come = |part: Entity| {
            !tagged.contains(part)
                || drawn.contains(part)
                || below.iter_descendants(part).any(|one| drawn.contains(one))
        };
        if model.hidden < LETS_GO {
            if coming.is_empty() && legs.is_none_or(Legs::ready) && parts.iter().all(has_come) {
                model.hidden += 1;
            }
            continue;
        }
        model.is_off = true;
        for &part in parts {
            commands.entity(part).insert_recursive::<Children>(Disabled);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{physics::Physics, roam::Around, scene::Roam, water::Pool};

    #[test]
    fn a_model_is_off_while_its_animal_is_away() {
        let mut physics = Physics::new(10.0);
        let mut around = Around { physics: &mut physics, soil: None, pool: &mut Pool::default() };
        let roamer = Roamer::new(&Roam::default(), Vec3::splat(0.1), &mut around, 1);
        let mut app = App::new();
        app.add_systems(Update, switch);
        let animal = app.world_mut().spawn((roamer, Model::default())).id();
        let joint = app.world_mut().spawn(Mesh3d::default()).id();
        app.world_mut().spawn(ChildOf(animal)).add_child(joint);
        let is_off = |app: &App| app.world().get::<Disabled>(joint).is_some();

        (0..30).for_each(|_| app.update());
        assert!(!is_off(&app), "it is there");
        app.world_mut().get_mut::<Roamer>(animal).unwrap().leave(&mut physics);
        app.update();
        assert!(!is_off(&app), "it is still drawn");
        (0..30).for_each(|_| app.update());
        assert!(is_off(&app));
        assert!(app.world_mut().get_mut::<Roamer>(animal).unwrap().come(&mut physics, Vec3::Y, 0.5));
        app.update();
        assert!(!is_off(&app), "it has come back");

        app.world_mut().get_mut::<Roamer>(animal).unwrap().come_later(&mut physics, 5.0, 1.0);
        (0..30).for_each(|_| app.update());
        assert!(is_off(&app), "it is still far away");
        app.world_mut().get_mut::<Roamer>(animal).unwrap().come_later(&mut physics, 0.5, 1.0);
        app.update();
        assert!(!is_off(&app), "it is on before it is seen");
        assert!(app.world().get::<Roamer>(animal).unwrap().is_away());
    }
}
