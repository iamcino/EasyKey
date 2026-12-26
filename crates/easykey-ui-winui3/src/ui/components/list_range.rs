pub(super) fn visible_rows(
    count: usize,
    row: f64,
    offset: f64,
    viewport: f64,
) -> std::ops::Range<usize> {
    let first = ((offset.max(0.) / row).floor() as usize).min(count);
    let end = (first + (viewport / row).ceil() as usize + 4).min(count);
    first.saturating_sub(2)..end
}

#[cfg(test)]
mod tests {
    use super::visible_rows;
    #[test]
    fn thousand_rows_only_materialize_the_viewport() {
        let first = visible_rows(1000, 44., 0., 240.);
        assert!(first.len() <= 12 && first.start == 0);
        let middle = visible_rows(1000, 44., 4400., 240.);
        assert!(middle.contains(&100) && middle.len() <= 14);
        let end = visible_rows(1000, 44., 44000., 240.);
        assert!(end.end == 1000);
    }
}
