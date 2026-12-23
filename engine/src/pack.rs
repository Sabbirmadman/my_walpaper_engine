//! Packs pictures the way graphics cards read them directly (BC7), in a quarter
//! of the memory. Each block of 4 by 4 points becomes two colours and, for each
//! point, how far it lies between them.

const WEIGHTS: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// Packs one level of a picture. Edges that don't fill a block repeat.
pub fn pack(data: &[u8], width: usize, height: usize, packed: &mut Vec<u8>) {
    for top in (0..height).step_by(4) {
        for left in (0..width).step_by(4) {
            let points = std::array::from_fn(|i| {
                let (x, y) = ((left + i % 4).min(width - 1), (top + i / 4).min(height - 1));
                let from = (y * width + x) * 4;
                std::array::from_fn(|part| data[from + part] as f32)
            });
            packed.extend(block(&points).to_le_bytes());
        }
    }
}

fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn block(points: &[[f32; 4]; 16]) -> u128 {
    let mut middle = [0.0; 4];
    for point in points {
        for (sum, value) in middle.iter_mut().zip(point) {
            *sum += value / 16.0;
        }
    }
    // The line through the colours along which they differ most.
    let mut spread = [[0.0; 4]; 4];
    for point in points {
        let away: [f32; 4] = std::array::from_fn(|i| point[i] - middle[i]);
        for (row, &a) in spread.iter_mut().zip(&away) {
            for (sum, &b) in row.iter_mut().zip(&away) {
                *sum += a * b;
            }
        }
    }
    let widest = (0..4).max_by(|&a, &b| spread[a][a].total_cmp(&spread[b][b])).unwrap_or(0);
    let mut line = spread[widest];
    for _ in 0..4 {
        let next: [f32; 4] = std::array::from_fn(|i| dot(spread[i], line));
        let size = dot(next, next).sqrt();
        if size < 1e-6 {
            break;
        }
        line = next.map(|value| value / size);
    }
    let size = dot(line, line).sqrt().max(1e-6);
    let line = line.map(|value| value / size);
    let (mut low, mut high) = (0.0f32, 0.0f32);
    for point in points {
        let along = dot(std::array::from_fn(|i| point[i] - middle[i]), line);
        (low, high) = (low.min(along), high.max(along));
    }
    let [from, to] = [low, high].map(|along| end(std::array::from_fn(|i| middle[i] + line[i] * along)));

    // Where each point lies between the two colours as they are stored.
    let way: [f32; 4] = std::array::from_fn(|i| (to.1[i] - from.1[i]) as f32);
    let length = dot(way, way).max(1e-6);
    let mut steps = points.map(|point| {
        let along = dot(std::array::from_fn(|i| point[i] - from.1[i] as f32), way) / length * 64.0;
        (0..16).min_by(|&a, &b| near(along, a).total_cmp(&near(along, b))).unwrap_or(0) as u128
    });
    let (mut from, mut to) = (from, to);
    // The first one is stored in three bits, so it has to lie in the first half.
    if steps[0] > 7 {
        std::mem::swap(&mut from, &mut to);
        steps = steps.map(|step| 15 - step);
    }

    let mut bits = 1u128 << 6;
    let mut at = 7;
    let mut put = |value: u128, count: u32| {
        bits |= value << at;
        at += count;
    };
    for i in 0..4 {
        put((from.1[i] >> 1) as u128, 7);
        put((to.1[i] >> 1) as u128, 7);
    }
    put(from.0 as u128, 1);
    put(to.0 as u128, 1);
    put(steps[0], 3);
    for &step in &steps[1..] {
        put(step, 4);
    }
    bits
}

fn near(along: f32, step: usize) -> f32 {
    (along - WEIGHTS[step] as f32).abs()
}

/// The closest colour that can be stored. All four parts share their last bit.
fn end(color: [f32; 4]) -> (i32, [i32; 4]) {
    let with = |bit: i32| {
        let parts =
            color.map(|value| ((((value - bit as f32) / 2.0).round() as i32).clamp(0, 127) << 1) | bit);
        let off: f32 = parts.iter().zip(color).map(|(&part, value)| (part as f32 - value).powi(2)).sum();
        (off, bit, parts)
    };
    let (even, odd) = (with(0), with(1));
    // Solid stays entirely solid.
    let odd_wins = if color[3] > 254.5 { true } else { odd.0 < even.0 };
    if odd_wins { (odd.1, odd.2) } else { (even.1, even.2) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpack(bits: u128) -> [[i32; 4]; 16] {
        assert_eq!(bits & 0x7f, 1 << 6);
        let mut at = 7;
        let mut take = |count: u32| {
            let value = (bits >> at) & ((1 << count) - 1);
            at += count;
            value as i32
        };
        let mut ends = [[0; 4]; 2];
        for part in 0..4 {
            for end in &mut ends {
                end[part] = take(7) << 1;
            }
        }
        for end in &mut ends {
            let last = take(1);
            end.iter_mut().for_each(|part| *part |= last);
        }
        std::array::from_fn(|i| {
            let weight = WEIGHTS[take(if i == 0 { 3 } else { 4 }) as usize];
            std::array::from_fn(|part| ((64 - weight) * ends[0][part] + weight * ends[1][part] + 32) >> 6)
        })
    }

    #[test]
    fn a_shaded_block_comes_back_nearly_the_same() {
        for (from, to) in [([200, 90, 20, 255], [40, 60, 10, 255]), ([10, 200, 30, 0], [12, 220, 90, 255])] {
            let points: [[f32; 4]; 16] = std::array::from_fn(|i| {
                let part = ((i * 7) % 16) as f32 / 15.0;
                std::array::from_fn(|c| from[c] as f32 + (to[c] - from[c]) as f32 * part)
            });
            for (got, wanted) in unpack(block(&points)).iter().zip(&points) {
                for (got, wanted) in got.iter().zip(wanted) {
                    assert!((*got as f32 - wanted).abs() < 7.0, "{got} instead of {wanted}");
                }
            }
        }
    }

    #[test]
    fn one_color_stays_that_color() {
        for got in unpack(block(&[[77.0, 130.0, 128.0, 255.0]; 16])) {
            assert!(got[0].abs_diff(77) < 2 && got[1].abs_diff(130) < 2 && got[3] == 255, "{got:?}");
        }
    }
}
