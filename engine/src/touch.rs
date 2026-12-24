//! The small dark shadows right where things touch. Bevy looks for them once for
//! every lamp, at every point, and that costs more than anything else in its
//! lighting. This changes its shader to look only for one lamp: any of them by
//! chance, but the more light it gives there, the more often. Over a few pictures
//! that adds up to the same shadows, however many lamps there are.

use bevy::{prelude::*, shader::Source};

use crate::times::without;

/// Where Bevy keeps its lighting, which every material uses.
const LIGHTING: &str = "embedded://bevy_pbr/render/pbr_functions.wesl";

/// What is changed in it, and how often each of them is there.
const CHANGES: [(&str, usize, &str); 5] = [
    // Before the lamps.
    (
        "    // Point lights (direct)\n",
        1,
        "    // Light of all lamps that could have such a shadow, and the way to the chosen one.
    var touched = vec3<f32>(0.0);
    var strength = 0.0;
    var toward = vec3<f32>(0.0);
    var pick = utils::interleaved_gradient_noise(in.frag_coord.yx + 31.0, view_bindings::globals.frame_count);

    // Point lights (direct)
",
    ),
    // For each lamp.
    (
        "        var shadow: f32 = 1.0;\n        if ((in.flags",
        3,
        "        var nearby = vec4<f32>(0.0);\n        var shadow: f32 = 1.0;\n        if ((in.flags",
    ),
    (
        "shadow *= calculate_contact_shadow(in.world_position.xyz, in.frag_coord.xy, L, contact_shadow_steps);",
        3,
        "nearby = vec4<f32>(L, 1.0);",
    ),
    (
        "        direct_light += light_contrib * shadow;\n",
        3,
        "        if nearby.w > 0.0 {
            let lit = light_contrib * shadow;
            let weight = dot(lit, vec3<f32>(0.2126, 0.7152, 0.0722));
            touched += lit;
            strength += weight;
            // Takes the place of the one chosen so far as often as its share of
            // the light, and what is left of the random number serves again.
            let chance = weight / max(strength, 1e-9);
            if pick < chance {
                toward = nearby.xyz;
                pick /= chance;
            } else {
                pick = (pick - chance) / max(1.0 - chance, 1e-6);
            }
        } else {
            direct_light += light_contrib * shadow;
        }
",
    ),
    // After the lamps.
    (
        "@if(AREA_LIGHT_LUTS) {\n    // Rect lights\n",
        1,
        "    @if(CONTACT_SHADOWS && DEPTH_PREPASS)
    if strength > 0.0 {
        touched *= calculate_contact_shadow(in.world_position.xyz, in.frag_coord.xy, toward, contact_shadow_steps);
    }
    direct_light += touched;

@if(AREA_LIGHT_LUTS) {
    // Rect lights
",
    ),
];

pub struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        if !without("chosen-lamp") {
            app.add_systems(Update, lighten);
        }
    }
}

/// Changes the shader as soon as it is there, which is before anything uses it.
fn lighten(
    mut shaders: ResMut<Assets<Shader>>,
    server: Res<AssetServer>,
    mut lighting: Local<Option<Handle<Shader>>>,
    mut done: Local<bool>,
) {
    if *done {
        return;
    }
    let handle = lighting.get_or_insert_with(|| server.load(LIGHTING));
    let Some(mut shader) = shaders.get_mut(&*handle) else { return };
    *done = true;
    match changed(shader.source.as_str()) {
        Some(text) => shader.source = Source::Wesl(text.into()),
        None => error!("Bevy's lighting is not what touch.rs knows, so contact shadows stay slow"),
    }
}

/// The lighting with all changes, or nothing if it isn't as expected.
fn changed(lighting: &str) -> Option<String> {
    let mut text = lighting.replace("\r\n", "\n");
    for (old, times, new) in CHANGES {
        if text.matches(old).count() != times {
            return None;
        }
        text = text.replace(old, &new.replace("\r\n", "\n"));
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn looks_for_one_lamp_only() {
        let old: String = CHANGES.iter().map(|(old, times, _)| old.repeat(*times)).collect();
        let new = changed(&old).unwrap();
        assert_eq!(new.matches("calculate_contact_shadow(").count(), 1);
        assert_eq!(new.matches("nearby = vec4<f32>(L, 1.0);").count(), 3);
    }

    #[test]
    fn leaves_a_different_lighting_alone() {
        assert!(changed("fn apply_pbr_lighting() {}").is_none());
    }
}
