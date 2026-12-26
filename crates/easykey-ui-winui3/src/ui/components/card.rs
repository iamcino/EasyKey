use super::*;
pub(super) fn draw(l: &mut Layout, r: [i32; 4]) {
    layer(l, Part::Card, r, false, false, 1, None);
}
