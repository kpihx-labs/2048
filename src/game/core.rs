//! Shared board transitions. Frontends own input, presentation and storage.

use rand::{seq::IteratorRandom, Rng};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Direction {
    Left,
    Right,
    Up,
    Down,
}

pub(crate) struct Merge {
    pub points: u64,
    pub largest_merge: u32,
}

pub(crate) fn slide(
    board: &mut [u32],
    width: usize,
    direction: Direction,
    max_tile: u32,
) -> Option<Merge> {
    let index = |line: usize, offset: usize| match direction {
        Direction::Left => line * width + offset,
        Direction::Right => line * width + (width - 1 - offset),
        Direction::Up => offset * width + line,
        Direction::Down => (width - 1 - offset) * width + line,
    };
    let mut moved = false;
    let mut result = Merge {
        points: 0,
        largest_merge: 0,
    };
    let mut next = Vec::with_capacity(width);
    for line in 0..width {
        next.clear();
        let mut occupied = (0..width)
            .map(|offset| board[index(line, offset)])
            .filter(|&value| value != 0)
            .peekable();
        while let Some(tile) = occupied.next() {
            if tile <= max_tile / 2 && occupied.next_if_eq(&tile).is_some() {
                let merged = tile * 2;
                next.push(merged);
                result.points += u64::from(merged);
                result.largest_merge = result.largest_merge.max(merged);
            } else {
                next.push(tile);
            }
        }
        next.resize(width, 0);
        for (offset, &value) in next.iter().enumerate() {
            let at = index(line, offset);
            moved |= board[at] != value;
            board[at] = value;
        }
    }
    moved.then_some(result)
}

pub(crate) fn can_move<T: Copy + Into<u32>>(board: &[T], width: usize, max_merge: u32) -> bool {
    board.iter().enumerate().any(|(index, &tile)| {
        let tile = tile.into();
        tile == 0
            || (tile <= max_merge
                && ((index % width + 1 < width && board[index + 1].into() == tile)
                    || (index + width < board.len() && board[index + width].into() == tile)))
    })
}

pub(crate) fn spawn<T: Copy + Into<u32>>(board: &[T]) -> Option<(usize, u8)> {
    let mut rng = rand::thread_rng();
    let index = board
        .iter()
        .enumerate()
        .filter_map(|(index, &tile)| (tile.into() == 0).then_some(index))
        .choose(&mut rng)?;
    Some((index, if rng.gen_bool(0.9) { 2 } else { 4 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn larger_grids_merge_once_and_keep_numeric_limits() {
        let mut grid = [0; 25];
        grid[..5].copy_from_slice(&[2, 2, 2, 2, 4]);
        grid[20..].copy_from_slice(&[0, 0, 0, 16, 16]);
        let result = slide(&mut grid, 5, Direction::Right, 16).unwrap();
        assert_eq!(&grid[..5], &[0, 0, 4, 4, 4]);
        assert_eq!(&grid[20..], &[0, 0, 0, 16, 16]);
        assert_eq!(result.points, 8);
        assert!(spawn(&[2u32; 4]).is_none());
    }
}
