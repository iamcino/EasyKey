//! Icon files, written from pixels.

/// An `.ico` file with `pictures`: the side of each, and its pixels as RGBA
/// from the top left.
pub fn ico(pictures: &[(usize, Vec<u8>)]) -> Vec<u8> {
    let mut file = Vec::new();
    let short = |file: &mut Vec<u8>, value: usize| file.extend((value as u16).to_le_bytes());
    let long = |file: &mut Vec<u8>, value: usize| file.extend((value as u32).to_le_bytes());
    // Which pixels to leave out, one bit each and rows of whole 32 bits. The
    // alpha says that better, so none.
    let mask = |side: usize| side.div_ceil(32) * 4 * side;
    for value in [0, 1, pictures.len()] {
        short(&mut file, value);
    }
    let mut at = 6 + 16 * pictures.len();
    for (side, pixels) in pictures {
        assert_eq!(pixels.len(), side * side * 4);
        let size = 40 + pixels.len() + mask(*side);
        file.extend([*side as u8, *side as u8, 0, 0]);
        short(&mut file, 1);
        short(&mut file, 32);
        long(&mut file, size);
        long(&mut file, at);
        at += size;
    }
    for (side, pixels) in pictures {
        long(&mut file, 40);
        long(&mut file, *side);
        // Windows counts the mask as a second picture below the first.
        long(&mut file, side * 2);
        short(&mut file, 1);
        short(&mut file, 32);
        file.extend([0; 24]);
        for row in pixels.chunks_exact(side * 4).rev() {
            for pixel in row.as_chunks::<4>().0 {
                file.extend([pixel[2], pixel[1], pixel[0], pixel[3]]);
            }
        }
        file.resize(file.len() + mask(*side), 0);
    }
    file
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_picture_lies_where_the_head_says_with_its_last_row_first() {
        let pixels: Vec<u8> = (0..16).collect();
        let file = super::ico(&[(2, pixels.clone()), (2, pixels)]);
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        assert_eq!(file[..6], [0, 0, 1, 0, 2, 0]);
        let (size, first, second) = (number(14), number(18), number(34));
        assert_eq!((size, first, second), (40 + 16 + 8, 38, 38 + size));
        assert_eq!(file.len(), second + size);
        assert_eq!((number(first + 4), number(first + 8)), (2, 4));
        assert_eq!(file[first + 40..][..4], [10, 9, 8, 11]);
    }
}
