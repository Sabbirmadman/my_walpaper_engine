//! Everything alive in the tank. Positions are in pixels of the scene artwork.

pub const SCENE: Vec2 = Vec2 { x: 1672.0, y: 941.0 };

/// Open water the animals can use, seen through the front glass.
const WATER_LEFT: f32 = 620.0;
const WATER_RIGHT: f32 = 1500.0;
const WATER_TOP: f32 = 626.0;
const WATER_BOTTOM: f32 = 765.0;
/// Where food lands on the pond before it sinks.
const POND_SURFACE: f32 = 602.0;
const MAX_FOOD: usize = 60;

/// Flowers and leaves a butterfly can land on.
const PERCHES: [Vec2; 5] =
    [vec2(405.0, 312.0), vec2(1372.0, 238.0), vec2(796.0, 570.0), vec2(612.0, 550.0), vec2(1050.0, 336.0)];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

impl Vec2 {
    fn length(self) -> f32 {
        self.x.hypot(self.y)
    }
    fn to(self, other: Vec2) -> Vec2 {
        vec2(other.x - self.x, other.y - self.y)
    }
    fn plus(self, other: Vec2, scale: f32) -> Vec2 {
        vec2(self.x + other.x * scale, self.y + other.y * scale)
    }
    /// The same direction with the given length.
    fn with_length(self, length: f32) -> Vec2 {
        let now = self.length();
        if now < 0.001 { vec2(0.0, 0.0) } else { vec2(self.x / now * length, self.y / now * length) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Species {
    Tetra,
    Platy,
    Angelfish,
}

impl Species {
    fn cruise_speed(self) -> f32 {
        match self {
            Species::Tetra => 46.0,
            Species::Platy => 34.0,
            Species::Angelfish => 20.0,
        }
    }
    fn length(self) -> f32 {
        match self {
            Species::Tetra => 62.0,
            Species::Platy => 92.0,
            Species::Angelfish => 112.0,
        }
    }
    /// Space needed above and below the middle of the fish.
    fn half_height(self) -> f32 {
        match self {
            Species::Tetra => 14.0,
            Species::Platy => 24.0,
            Species::Angelfish => 52.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Fish {
    pub species: Species,
    pub position: Vec2,
    pub velocity: Vec2,
    pub length: f32,
    /// -1 facing left, 1 facing right, in between while turning round.
    pub facing: f32,
    /// Where the tail is in its beat.
    pub beat: f32,
    /// 0 close to the front glass, 1 at the back.
    pub depth: f32,
    /// 0 full, 1 starving.
    pub hunger: f32,
    target: Vec2,
    rethink_in: f32,
}

#[derive(Clone, Debug)]
pub struct Butterfly {
    pub morpho: bool,
    pub position: Vec2,
    pub velocity: Vec2,
    pub tilt: f32,
    pub beat: f32,
    pub resting: bool,
    target: Vec2,
    landing: bool,
    timer: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Food {
    pub position: Vec2,
    floating_for: f32,
    drift: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Bubble {
    pub position: Vec2,
    pub radius: f32,
    wobble: f32,
}

pub struct Tank {
    pub fish: Vec<Fish>,
    pub butterflies: Vec<Butterfly>,
    pub food: Vec<Food>,
    pub bubbles: Vec<Bubble>,
    pub lamp_on: bool,
    /// Follows the switch gradually. 0 is dark, 1 is fully lit.
    pub light: f32,
    /// Where the tetra school is heading.
    school: Vec2,
    school_rethink_in: f32,
    rng: u32,
}

impl Default for Tank {
    fn default() -> Self {
        Self::new()
    }
}

impl Tank {
    pub fn new() -> Self {
        let mut tank = Self {
            fish: Vec::new(),
            butterflies: Vec::new(),
            food: Vec::new(),
            bubbles: Vec::new(),
            lamp_on: true,
            light: 1.0,
            school: vec2(900.0, 680.0),
            school_rethink_in: 0.0,
            rng: 0x2545_F491,
        };
        for i in 0..7 {
            tank.add_fish(Species::Tetra, vec2(800.0 + 38.0 * i as f32, 665.0 + 11.0 * (i % 4) as f32));
        }
        tank.add_fish(Species::Platy, vec2(1060.0, 670.0));
        tank.add_fish(Species::Platy, vec2(1180.0, 700.0));
        tank.add_fish(Species::Angelfish, vec2(1300.0, 690.0));
        for (morpho, position) in [(false, vec2(570.0, 245.0)), (true, vec2(1215.0, 260.0))] {
            tank.butterflies.push(Butterfly {
                morpho,
                position,
                velocity: vec2(0.0, 0.0),
                tilt: 0.0,
                beat: 0.0,
                resting: false,
                target: position,
                landing: false,
                timer: 0.0,
            });
        }
        tank
    }

    fn add_fish(&mut self, species: Species, position: Vec2) {
        let fish = Fish {
            species,
            position,
            velocity: vec2(-10.0, 0.0),
            length: species.length() * self.between(0.88, 1.08),
            facing: -1.0,
            beat: self.between(0.0, 6.0),
            depth: self.between(0.1, 0.7),
            hunger: self.between(0.3, 0.6),
            target: position,
            rethink_in: 0.0,
        };
        self.fish.push(fish);
    }

    /// Is this a place where a click should drop food?
    pub fn is_over_water(at: Vec2) -> bool {
        (WATER_LEFT - 70.0..=WATER_RIGHT - 20.0).contains(&at.x) && (560.0..=800.0).contains(&at.y)
    }

    pub fn is_over_lamp(at: Vec2) -> bool {
        at.y < 112.0
    }

    /// Sprinkle a pinch of food onto the pond.
    pub fn feed(&mut self, x: f32) {
        for _ in 0..6 {
            if self.food.len() >= MAX_FOOD {
                return;
            }
            let spread = self.between(-34.0, 34.0);
            let food = Food {
                position: vec2((x + spread).clamp(WATER_LEFT, WATER_RIGHT - 25.0), POND_SURFACE),
                floating_for: self.between(0.2, 1.6),
                drift: self.between(0.0, 6.0),
            };
            self.food.push(food);
        }
    }

    pub fn step(&mut self, dt: f32) {
        let wanted = if self.lamp_on { 1.0 } else { 0.0 };
        self.light += (wanted - self.light) * (dt * 3.5).min(1.0);
        self.step_food(dt);
        self.step_fish(dt);
        self.step_butterflies(dt);
        self.step_bubbles(dt);
    }

    fn step_food(&mut self, dt: f32) {
        for food in &mut self.food {
            food.drift += dt;
            food.position.x += (food.drift * 1.7).sin() * 5.0 * dt;
            if food.floating_for > 0.0 {
                food.floating_for -= dt;
            } else {
                food.position.y += 17.0 * dt;
            }
        }
        self.food.retain(|food| food.position.y < WATER_BOTTOM + 25.0);
    }

    fn step_fish(&mut self, dt: f32) {
        self.school_rethink_in -= dt;
        if self.school_rethink_in <= 0.0 {
            self.school = self.somewhere_in_water(Species::Tetra);
            self.school_rethink_in = self.between(5.0, 11.0);
        }
        // With the lamp off, fish slow down and rest.
        let energy = 0.35 + 0.65 * self.light;

        for i in 0..self.fish.len() {
            self.fish[i].rethink_in -= dt;
            if self.fish[i].rethink_in <= 0.0 {
                let species = self.fish[i].species;
                self.fish[i].target = if species == Species::Tetra {
                    // A loose place of its own around the school.
                    vec2(self.between(-85.0, 85.0), self.between(-34.0, 34.0))
                } else {
                    self.somewhere_in_water(species)
                };
                self.fish[i].rethink_in = self.between(3.0, 9.0);
            }

            let me = &self.fish[i];
            let cruise = me.species.cruise_speed() * energy;
            let meal = (me.hunger > 0.12)
                .then(|| {
                    self.food
                        .iter()
                        .enumerate()
                        .filter(|(_, f)| f.position.y > WATER_TOP)
                        .map(|(n, f)| (n, f.position, me.position.to(f.position).length()))
                        .min_by(|a, b| a.2.total_cmp(&b.2))
                })
                .flatten();

            let (goal, speed) = match meal {
                // Aim the mouth, not the middle of the body, at the food.
                Some((_, food, _)) => {
                    let side = if me.position.x > food.x { 1.0 } else { -1.0 };
                    (vec2(food.x + side * me.length * 0.42, food.y), cruise * (1.6 + 1.4 * me.hunger))
                }
                None if me.species == Species::Tetra => (self.school.plus(me.target, 1.0), cruise),
                None => (me.target, cruise),
            };
            let to_goal = me.position.to(goal);
            let mut wish = to_goal.with_length(speed * (to_goal.length() / 45.0).min(1.0));

            for (j, other) in self.fish.iter().enumerate() {
                let away = other.position.to(me.position);
                let room = (me.length + other.length) * 0.42;
                // Fish at different depths can pass in front of each other.
                if j != i && away.length() < room && (me.depth - other.depth).abs() < 0.35 {
                    wish = wish.plus(away.with_length(30.0 * (1.0 - away.length() / room)), 1.0);
                }
            }

            let me = &mut self.fish[i];
            let response = (dt * if meal.is_some() { 3.0 } else { 1.3 }).min(1.0);
            me.velocity = me.velocity.plus(me.velocity.to(wish), response);
            me.position = me.position.plus(me.velocity, dt);
            let half = me.species.half_height() * me.length / me.species.length();
            me.position.x = me.position.x.clamp(WATER_LEFT, WATER_RIGHT);
            me.position.y = me.position.y.clamp(WATER_TOP + half, WATER_BOTTOM - half * 0.5);

            if me.velocity.x.abs() > 4.0 {
                let turn = (dt * 4.5).min(2.0);
                me.facing += (me.velocity.x.signum() - me.facing).clamp(-turn, turn);
            } else if me.facing.abs() < 1.0 {
                // Never stop halfway through a turn.
                let side = if me.facing >= 0.0 { 1.0 } else { -1.0 };
                me.facing = (me.facing + side * dt * 4.5).clamp(-1.0, 1.0);
            }
            me.beat = (me.beat + dt * (2.2 + me.velocity.length() * 0.13)) % std::f32::consts::TAU;
            me.hunger = (me.hunger + dt / 240.0).min(1.0);

            if let Some((n, food, _)) = meal {
                let mouth = me.position.plus(vec2(me.facing * me.length * 0.42, 0.0), 1.0);
                if mouth.to(food).length() < 11.0 {
                    me.hunger = (me.hunger - 0.16).max(0.0);
                    self.food.swap_remove(n);
                }
            }
        }
    }

    fn step_butterflies(&mut self, dt: f32) {
        for i in 0..self.butterflies.len() {
            let mut b = self.butterflies[i].clone();
            b.timer -= dt;
            if b.resting {
                b.beat = (b.beat + dt * 1.5) % std::f32::consts::TAU;
                b.velocity = vec2(0.0, 0.0);
                b.tilt *= 1.0 - (dt * 2.0).min(1.0);
                // They stay put in the dark.
                if b.timer <= 0.0 && self.light > 0.5 {
                    b.resting = false;
                    b.landing = false;
                    b.target = self.somewhere_in_air();
                    b.timer = self.between(2.0, 4.0);
                }
            } else {
                let to_target = b.position.to(b.target);
                if b.landing && to_target.length() < 7.0 {
                    b.resting = true;
                    b.position = b.target;
                    b.timer = self.between(5.0, 13.0);
                } else if !b.landing && (b.timer <= 0.0 || to_target.length() < 25.0) {
                    let taken = |p: Vec2| self.butterflies.iter().any(|o| o.landing && o.target == p);
                    let perch = PERCHES[self.rng as usize % PERCHES.len()];
                    b.landing = !taken(perch) && (self.light < 0.5 || self.random() < 0.3);
                    b.target = if b.landing { perch } else { self.somewhere_in_air() };
                    b.timer = self.between(2.0, 4.5);
                }
                let speed = if b.landing { (to_target.length() * 1.2).clamp(16.0, 80.0) } else { 80.0 };
                let wish = b.position.to(b.target).with_length(speed);
                b.velocity = b.velocity.plus(b.velocity.to(wish), (dt * 1.9).min(1.0));
                b.beat = (b.beat + dt * 19.0) % std::f32::consts::TAU;
                // Each wing beat lifts it a little, giving the fluttering path.
                let flutter = if b.landing { 9.0 } else { 34.0 };
                b.position = b.position.plus(b.velocity, dt).plus(vec2(0.0, b.beat.cos()), flutter * dt);
                b.tilt += ((b.velocity.x / 80.0).clamp(-1.0, 1.0) * 0.5 - b.tilt) * (dt * 3.0).min(1.0);
            }
            self.butterflies[i] = b;
        }
    }

    fn step_bubbles(&mut self, dt: f32) {
        // Air dragged under by the waterfall.
        if self.random() < dt * 5.0 {
            let bubble = Bubble {
                position: vec2(self.between(1085.0, 1235.0), self.between(650.0, 715.0)),
                radius: self.between(1.2, 3.4),
                wobble: self.between(0.0, 6.0),
            };
            self.bubbles.push(bubble);
        }
        for bubble in &mut self.bubbles {
            bubble.wobble += dt * 5.0;
            bubble.position.y -= (16.0 + bubble.radius * 7.0) * dt;
            bubble.position.x += bubble.wobble.sin() * 7.0 * dt;
        }
        self.bubbles.retain(|bubble| bubble.position.y > WATER_TOP);
    }

    fn somewhere_in_water(&mut self, species: Species) -> Vec2 {
        let half = species.half_height();
        vec2(
            self.between(WATER_LEFT + 60.0, WATER_RIGHT - 60.0),
            self.between(WATER_TOP + half, WATER_BOTTOM - half * 0.7),
        )
    }

    fn somewhere_in_air(&mut self) -> Vec2 {
        vec2(self.between(520.0, 1240.0), self.between(170.0, 410.0))
    }

    fn random(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1 << 24) as f32
    }

    fn between(&mut self, low: f32, high: f32) -> f32 {
        low + self.random() * (high - low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 30.0;

    fn run(tank: &mut Tank, seconds: usize, mut check: impl FnMut(&Tank)) {
        for _ in 0..seconds * 30 {
            tank.step(DT);
            check(tank);
        }
    }

    #[test]
    fn animals_stay_where_they_belong_for_an_hour() {
        let mut tank = Tank::new();
        run(&mut tank, 3600, |tank| {
            for fish in &tank.fish {
                let p = fish.position;
                assert!((WATER_LEFT..=WATER_RIGHT).contains(&p.x), "{p:?}");
                assert!((WATER_TOP..=WATER_BOTTOM).contains(&p.y), "{p:?}");
                assert!((-1.0..=1.0).contains(&fish.facing));
            }
            for b in &tank.butterflies {
                assert!((300.0..=1500.0).contains(&b.position.x), "{:?}", b.position);
                assert!((100.0..=600.0).contains(&b.position.y), "{:?}", b.position);
            }
            assert!(tank.bubbles.len() < 60);
        });
    }

    #[test]
    fn hungry_fish_find_and_eat_food() {
        let mut tank = Tank::new();
        tank.fish.iter_mut().for_each(|fish| fish.hunger = 0.9);
        let hunger = |tank: &Tank| tank.fish.iter().map(|fish| fish.hunger).sum::<f32>();
        let before = hunger(&tank);
        tank.feed(1000.0);
        assert_eq!(tank.food.len(), 6);
        run(&mut tank, 15, |_| {});
        assert!(tank.food.is_empty());
        // They keep getting hungrier meanwhile, so compare with not eating.
        let without_food = before + 15.0 / 240.0 * tank.fish.len() as f32;
        let eaten = (without_food - hunger(&tank)) / 0.16;
        assert!(eaten > 4.5, "only about {eaten:.1} of 6 pieces were eaten");
    }

    #[test]
    fn full_fish_ignore_food_and_it_is_cleared_away() {
        let mut tank = Tank::new();
        tank.fish.iter_mut().for_each(|fish| fish.hunger = 0.0);
        for _ in 0..50 {
            tank.feed(900.0);
        }
        assert_eq!(tank.food.len(), MAX_FOOD);
        run(&mut tank, 20, |_| {});
        assert!(tank.food.is_empty());
        assert!(tank.fish.iter().all(|fish| fish.hunger > 0.0));
    }

    #[test]
    fn butterflies_settle_for_the_night_and_wake_up() {
        let mut tank = Tank::new();
        tank.lamp_on = false;
        run(&mut tank, 60, |_| {});
        assert!(tank.light < 0.01);
        assert!(tank.butterflies.iter().all(|b| b.resting));
        assert_ne!(tank.butterflies[0].position, tank.butterflies[1].position);
        tank.lamp_on = true;
        let mut flew = false;
        run(&mut tank, 20, |tank| flew |= tank.butterflies.iter().any(|b| !b.resting));
        assert!(flew);
    }
}
