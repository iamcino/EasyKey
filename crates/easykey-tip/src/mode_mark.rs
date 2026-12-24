//! The mark of a mode for the input indicator of Windows, drawn in one
//! colour on a clear ground: V, V in a frame for Mixed, E.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeMark {
    Vietnamese,
    Mixed,
    English,
}

type Point = (f32, f32);

const V: [[Point; 2]; 2] = [[(0.22, 0.20), (0.50, 0.80)], [(0.50, 0.80), (0.78, 0.20)]];
const FRAMED_V: [[Point; 2]; 2] = [[(0.32, 0.32), (0.50, 0.70)], [(0.50, 0.70), (0.68, 0.32)]];
const E: [[Point; 2]; 4] = [
    [(0.30, 0.20), (0.30, 0.80)],
    [(0.30, 0.20), (0.72, 0.20)],
    [(0.30, 0.50), (0.66, 0.50)],
    [(0.30, 0.80), (0.72, 0.80)],
];
const FRAME: [[Point; 2]; 4] = [
    [(0.09, 0.09), (0.91, 0.09)],
    [(0.91, 0.09), (0.91, 0.91)],
    [(0.91, 0.91), (0.09, 0.91)],
    [(0.09, 0.91), (0.09, 0.09)],
];

/// How much of each pixel the mark covers, 0 to 255, from the top left.
pub fn cover(mark: ModeMark, size: usize) -> Vec<u8> {
    let n = size as f32;
    let thick = (n * 0.12).max(1.5);
    let thin = (n * 0.07).max(1.0);
    let lines: Vec<([Point; 2], f32)> = match mark {
        ModeMark::Vietnamese => V.map(|line| (line, thick)).to_vec(),
        ModeMark::English => E.map(|line| (line, thick)).to_vec(),
        ModeMark::Mixed => FRAMED_V
            .map(|line| (line, thick))
            .into_iter()
            .chain(FRAME.map(|line| (line, thin)))
            .collect(),
    };
    let pixel = |index: usize| {
        let at = ((index % size) as f32 + 0.5, (index / size) as f32 + 0.5);
        let most = lines
            .iter()
            .map(|(line, width)| on_line(at, line.map(|(x, y)| (x * n, y * n)), *width))
            .fold(0.0, f32::max);
        (most * 255.0).round() as u8
    };
    (0..size * size).map(pixel).collect()
}

/// How far a line with round ends covers the pixel whose middle is at `at`.
fn on_line(at: Point, [a, b]: [Point; 2], width: f32) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let along = ((at.0 - a.0) * dx + (at.1 - a.1) * dy) / (dx * dx + dy * dy);
    let t = along.clamp(0.0, 1.0);
    let away = (at.0 - a.0 - t * dx).hypot(at.1 - a.1 - t * dy);
    (width / 2.0 + 0.5 - away).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_differ_and_stay_clear_of_each_other_at_every_size() {
        for size in [16, 20, 24, 32, 40, 48] {
            let marks = [ModeMark::Vietnamese, ModeMark::Mixed, ModeMark::English]
                .map(|mark| cover(mark, size));
            for (index, mark) in marks.iter().enumerate() {
                assert_eq!(mark.len(), size * size);
                let ink = mark.iter().filter(|c| **c > 128).count();
                // Neither nearly empty nor a blot.
                assert!(
                    (size * size / 12..size * size / 2).contains(&ink),
                    "{size}: {ink}"
                );
                assert_ne!(mark, &marks[(index + 1) % 3]);
            }
        }
    }
}
