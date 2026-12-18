//! Binary pane layout tree and geometry helpers.
//!
//! Owns proportional split geometry, focus navigation, resize operations, and
//! layout persistence. It depends only on stable pane identifiers.

#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use std::collections::HashSet;
use std::fmt;

use lugterm_sdk::PaneId;
use serde::{Deserialize, Serialize};

/// Direction used when splitting or resizing a pane.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    /// Place or move toward the right (horizontal split).
    Right,
    /// Place or move downward (vertical split).
    Down,
    /// Place or move toward the left (horizontal split).
    Left,
    /// Place or move upward (vertical split).
    Up,
}

impl Direction {
    /// Returns the split orientation for this placement direction.
    pub const fn orientation(self) -> SplitDirection {
        match self {
            Self::Left | Self::Right => SplitDirection::Horizontal,
            Self::Up | Self::Down => SplitDirection::Vertical,
        }
    }

    /// Returns `true` when the new pane is the second child of the split.
    pub const fn new_pane_is_second(self) -> bool {
        matches!(self, Self::Right | Self::Down)
    }
}

impl fmt::Display for Direction {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Right => "right",
            Self::Down => "down",
            Self::Left => "left",
            Self::Up => "up",
        })
    }
}

/// Split orientation: horizontal places panes side by side.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SplitDirection {
    /// Left/right split (children share width).
    Horizontal,
    /// Top/bottom split (children share height).
    Vertical,
}

/// Direction used when moving focus between panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FocusDirection {
    /// Focus the pane to the left.
    Left,
    /// Focus the pane to the right.
    Right,
    /// Focus the pane above.
    Up,
    /// Focus the pane below.
    Down,
    /// Focus the next pane in layout order.
    Next,
    /// Focus the previous pane in layout order.
    Prev,
    /// Focus the previously focused pane.
    Last,
}

/// Size requested for a new pane or a resize operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaneSize {
    /// Size in terminal cells.
    Cells(u16),
    /// Percentage of the available dimension (1-100).
    Percent(u8),
}

impl fmt::Display for PaneSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cells(cells) => write!(f, "{cells}"),
            Self::Percent(percent) => write!(f, "{percent}%"),
        }
    }
}

/// Error parsing a pane size string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseSizeError(String);

impl fmt::Display for ParseSizeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseSizeError {}

impl std::str::FromStr for PaneSize {
    type Err = ParseSizeError;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        let input = input.trim();
        if let Some(percent) = input.strip_suffix('%') {
            let value: u8 = percent
                .parse()
                .map_err(|_| ParseSizeError(format!("invalid percentage size '{input}'")))?;
            if !(1..=100).contains(&value) {
                return Err(ParseSizeError(format!(
                    "percentage size must be between 1% and 100%, got '{input}'"
                )));
            }
            Ok(Self::Percent(value))
        } else {
            let cells: u16 = input.parse().map_err(|_| {
                ParseSizeError(format!("invalid size '{input}' (expected N or N%)"))
            })?;
            if cells == 0 {
                return Err(ParseSizeError("size must be greater than zero".to_owned()));
            }
            Ok(Self::Cells(cells))
        }
    }
}

/// A rectangular cell area inside a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rect {
    /// Left column (0-based).
    pub x: u16,
    /// Top row (0-based).
    pub y: u16,
    /// Width in cells.
    pub width: u16,
    /// Height in cells.
    pub height: u16,
}

impl Rect {
    /// Creates a rectangle.
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

/// Binary split tree holding pane identifiers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LayoutNode {
    /// A leaf holding one pane.
    Leaf {
        /// Pane identifier.
        pane: PaneId,
    },
    /// A split with two children; `ratio` is the fraction given to `first`.
    Split {
        /// Split orientation.
        direction: SplitDirection,
        /// Fraction (0..1) allocated to the first child.
        ratio: f32,
        /// First child (left or top).
        first: Box<LayoutNode>,
        /// Second child (right or bottom).
        second: Box<LayoutNode>,
    },
}

/// Result of removing a leaf from a layout tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoveResult {
    /// The pane was not present.
    NotFound,
    /// The tree consisted only of this pane; caller must close the window.
    RemovedSingle,
    /// The pane was removed and the remaining tree is still valid.
    Removed,
}

fn clamp_ratio(ratio: f32) -> f32 {
    ratio.clamp(0.05, 0.95)
}

impl LayoutNode {
    /// Creates a single-leaf layout.
    pub const fn leaf(pane: PaneId) -> Self {
        Self::Leaf { pane }
    }

    /// Returns all leaves in layout order.
    pub fn leaves(&self) -> Vec<PaneId> {
        let mut out = Vec::new();
        self.collect_leaves(&mut out);
        out
    }

    fn collect_leaves(&self, out: &mut Vec<PaneId>) {
        match self {
            Self::Leaf { pane } => out.push(*pane),
            Self::Split { first, second, .. } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }

    /// Splits `target` and inserts `new_pane` in the requested direction.
    ///
    /// `area` is the window area used to resolve cell-based sizes.
    pub fn split(
        &mut self,
        target: PaneId,
        new_pane: PaneId,
        direction: Direction,
        size: Option<PaneSize>,
        area: Rect,
    ) -> bool {
        match self {
            Self::Leaf { pane } if *pane == target => {
                let orientation = direction.orientation();
                let dimension = match orientation {
                    SplitDirection::Horizontal => u32::from(area.width),
                    SplitDirection::Vertical => u32::from(area.height),
                };
                let fraction = match size {
                    None => 0.5,
                    Some(PaneSize::Percent(percent)) => f32::from(percent) / 100.0,
                    Some(PaneSize::Cells(cells)) => {
                        if dimension == 0 {
                            0.5
                        } else {
                            f32::from(cells) / dimension as f32
                        }
                    }
                };
                let fraction = clamp_ratio(fraction);
                let new_leaf = Self::Leaf { pane: new_pane };
                let old_leaf = Self::Leaf { pane: *pane };
                let (first, second, ratio) = if direction.new_pane_is_second() {
                    (Box::new(old_leaf), Box::new(new_leaf), 1.0 - fraction)
                } else {
                    (Box::new(new_leaf), Box::new(old_leaf), fraction)
                };
                *self = Self::Split {
                    direction: orientation,
                    ratio,
                    first,
                    second,
                };
                true
            }
            Self::Leaf { .. } => false,
            Self::Split {
                direction: split_dir,
                ratio,
                first,
                second,
            } => {
                let (first_area, second_area) = split_rect(area, *split_dir, *ratio);
                if first.split(target, new_pane, direction, size, first_area) {
                    return true;
                }
                second.split(target, new_pane, direction, size, second_area)
            }
        }
    }

    /// Removes a leaf, collapsing the parent split.
    pub fn remove_leaf(&mut self, target: PaneId) -> RemoveResult {
        match self {
            Self::Leaf { pane } if *pane == target => RemoveResult::RemovedSingle,
            Self::Leaf { .. } => RemoveResult::NotFound,
            Self::Split { first, second, .. } => {
                if matches!(first.as_ref(), Self::Leaf { pane } if *pane == target) {
                    *self = (**second).clone();
                    return RemoveResult::Removed;
                }
                if matches!(second.as_ref(), Self::Leaf { pane } if *pane == target) {
                    *self = (**first).clone();
                    return RemoveResult::Removed;
                }
                match first.remove_leaf(target) {
                    RemoveResult::Removed => RemoveResult::Removed,
                    RemoveResult::RemovedSingle => {
                        // If first was itself not reachable as a direct leaf after
                        // collapse, remove_leaf on a nested root leaf cannot occur
                        // without being caught above.
                        RemoveResult::Removed
                    }
                    RemoveResult::NotFound => second.remove_leaf(target),
                }
            }
        }
    }

    /// Swaps two pane ids in the tree simultaneously.
    pub fn swap_leaves(&mut self, first: PaneId, second: PaneId) -> bool {
        match self {
            Self::Leaf { pane } if *pane == first => {
                *pane = second;
                true
            }
            Self::Leaf { pane } if *pane == second => {
                *pane = first;
                true
            }
            Self::Leaf { .. } => false,
            Self::Split {
                first: left,
                second: right,
                ..
            } => {
                let left_changed = left.swap_leaves(first, second);
                let right_changed = right.swap_leaves(first, second);
                left_changed || right_changed
            }
        }
    }

    /// Replaces one pane leaf with another pane id.
    pub fn replace_leaf(&mut self, old: PaneId, new: PaneId) -> bool {
        match self {
            Self::Leaf { pane } if *pane == old => {
                *pane = new;
                true
            }
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                first.replace_leaf(old, new) || second.replace_leaf(old, new)
            }
        }
    }

    /// Computes visible pane rectangles within `area`.
    pub fn rects(&self, area: Rect, hidden: &HashSet<PaneId>) -> Vec<(PaneId, Rect)> {
        let mut out = Vec::new();
        self.collect_rects(area, hidden, &mut out);
        out
    }

    fn collect_rects(&self, area: Rect, hidden: &HashSet<PaneId>, out: &mut Vec<(PaneId, Rect)>) {
        match self {
            Self::Leaf { pane } => {
                if !hidden.contains(pane) && area.width > 0 && area.height > 0 {
                    out.push((*pane, area));
                }
            }
            Self::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                if !contains_visible(first, hidden) && !contains_visible(second, hidden) {
                    return;
                }
                if !contains_visible(first, hidden) {
                    second.collect_rects(area, hidden, out);
                    return;
                }
                if !contains_visible(second, hidden) {
                    first.collect_rects(area, hidden, out);
                    return;
                }
                let (first_area, second_area) = split_rect(area, *direction, *ratio);
                first.collect_rects(first_area, hidden, out);
                second.collect_rects(second_area, hidden, out);
            }
        }
    }
}

fn contains_visible(node: &LayoutNode, hidden: &HashSet<PaneId>) -> bool {
    match node {
        LayoutNode::Leaf { pane } => !hidden.contains(pane),
        LayoutNode::Split { first, second, .. } => {
            contains_visible(first, hidden) || contains_visible(second, hidden)
        }
    }
}

/// Splits a rectangle according to a direction and first-child ratio.
pub fn split_rect(area: Rect, direction: SplitDirection, ratio: f32) -> (Rect, Rect) {
    let ratio = clamp_ratio(ratio);
    match direction {
        SplitDirection::Horizontal => {
            if area.width < 2 {
                return (
                    Rect::new(area.x, area.y, area.width, area.height),
                    Rect::new(area.x + area.width, area.y, 0, area.height),
                );
            }
            let first_width =
                ((f32::from(area.width) * ratio).round() as u16).clamp(1, area.width - 1);
            let second_width = area.width - first_width;
            (
                Rect::new(area.x, area.y, first_width, area.height),
                Rect::new(area.x + first_width, area.y, second_width, area.height),
            )
        }
        SplitDirection::Vertical => {
            if area.height < 2 {
                return (
                    Rect::new(area.x, area.y, area.width, area.height),
                    Rect::new(area.x, area.y + area.height, area.width, 0),
                );
            }
            let first_height =
                ((f32::from(area.height) * ratio).round() as u16).clamp(1, area.height - 1);
            let second_height = area.height - first_height;
            (
                Rect::new(area.x, area.y, area.width, first_height),
                Rect::new(area.x, area.y + first_height, area.width, second_height),
            )
        }
    }
}

impl LayoutNode {
    /// Adjusts the ratio of the nearest split ancestor with `orientation`
    /// that contains `target`, growing the target pane when `grow` is true.
    ///
    /// `amount` is interpreted as cells or percent of the parent dimension.
    pub fn resize(
        &mut self,
        target: PaneId,
        orientation: SplitDirection,
        grow: bool,
        amount: PaneSize,
        area: Rect,
    ) -> bool {
        match self {
            Self::Leaf { .. } => false,
            Self::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let (first_area, second_area) = split_rect(area, *direction, *ratio);
                let in_first = first.leaves().contains(&target);
                let in_second = second.leaves().contains(&target);
                if !in_first && !in_second {
                    return false;
                }
                // Try the deeper split first so resizing the closest boundary
                // matches user expectation.
                if in_first && first.resize(target, orientation, grow, amount, first_area) {
                    return true;
                }
                if in_second && second.resize(target, orientation, grow, amount, second_area) {
                    return true;
                }
                if *direction != orientation {
                    return false;
                }
                let dimension = match orientation {
                    SplitDirection::Horizontal => f32::from(area.width),
                    SplitDirection::Vertical => f32::from(area.height),
                };
                if dimension <= 0.0 {
                    return false;
                }
                let delta = match amount {
                    PaneSize::Percent(percent) => f32::from(percent) / 100.0,
                    PaneSize::Cells(cells) => f32::from(cells) / dimension,
                };
                let sign = match (in_first, grow) {
                    (true, true) => 1.0,
                    (false, true) => -1.0,
                    (true, false) => -1.0,
                    (false, false) => 1.0,
                };
                *ratio = clamp_ratio(*ratio + sign * delta);
                true
            }
        }
    }
}

/// Finds the pane closest to `current` in `direction`.
pub fn find_focus(
    rects: &[(PaneId, Rect)],
    current: PaneId,
    direction: FocusDirection,
) -> Option<PaneId> {
    let current_rect = rects
        .iter()
        .find(|(id, _)| *id == current)
        .map(|(_, rect)| *rect)?;

    match direction {
        FocusDirection::Next | FocusDirection::Prev | FocusDirection::Last => None,
        FocusDirection::Left
        | FocusDirection::Right
        | FocusDirection::Up
        | FocusDirection::Down => {
            let mut best: Option<(u32, PaneId)> = None;
            for (id, rect) in rects {
                if *id == current {
                    continue;
                }
                let distance = match direction {
                    FocusDirection::Left => {
                        if rect.x + rect.width <= current_rect.x
                            && ranges_overlap(
                                rect.y,
                                rect.height,
                                current_rect.y,
                                current_rect.height,
                            )
                        {
                            Some(u32::from(current_rect.x) - u32::from(rect.x + rect.width))
                        } else {
                            None
                        }
                    }
                    FocusDirection::Right => {
                        if rect.x >= current_rect.x + current_rect.width
                            && ranges_overlap(
                                rect.y,
                                rect.height,
                                current_rect.y,
                                current_rect.height,
                            )
                        {
                            Some(u32::from(rect.x) - u32::from(current_rect.x + current_rect.width))
                        } else {
                            None
                        }
                    }
                    FocusDirection::Up => {
                        if rect.y + rect.height <= current_rect.y
                            && ranges_overlap(
                                rect.x,
                                rect.width,
                                current_rect.x,
                                current_rect.width,
                            )
                        {
                            Some(u32::from(current_rect.y) - u32::from(rect.y + rect.height))
                        } else {
                            None
                        }
                    }
                    FocusDirection::Down => {
                        if rect.y >= current_rect.y + current_rect.height
                            && ranges_overlap(
                                rect.x,
                                rect.width,
                                current_rect.x,
                                current_rect.width,
                            )
                        {
                            Some(
                                u32::from(rect.y) - u32::from(current_rect.y + current_rect.height),
                            )
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                if let Some(distance) = distance
                    && best.is_none_or(|(best_distance, _)| distance < best_distance)
                {
                    best = Some((distance, *id));
                }
            }
            best.map(|(_, id)| id)
        }
    }
}

fn ranges_overlap(start_a: u16, len_a: u16, start_b: u16, len_b: u16) -> bool {
    let end_a = start_a.saturating_add(len_a);
    let end_b = start_b.saturating_add(len_b);
    start_a < end_b && start_b < end_a
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area() -> Rect {
        Rect::new(0, 0, 80, 24)
    }

    #[test]
    fn split_right_places_new_pane_second() {
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        assert!(layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Right,
            None,
            area()
        ));
        let rects = layout.rects(area(), &HashSet::new());
        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].0, PaneId::from_raw(1));
        assert_eq!(rects[1].0, PaneId::from_raw(2));
        assert_eq!(rects[0].1.width + rects[1].1.width, 80);
    }

    #[test]
    fn split_left_places_new_pane_first() {
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        assert!(layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Left,
            None,
            area()
        ));
        let rects = layout.rects(area(), &HashSet::new());
        assert_eq!(rects[0].0, PaneId::from_raw(2));
        assert_eq!(rects[1].0, PaneId::from_raw(1));
    }

    #[test]
    fn remove_leaf_collapses_tree() {
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Down,
            None,
            area(),
        );
        assert_eq!(
            layout.remove_leaf(PaneId::from_raw(2)),
            RemoveResult::Removed
        );
        assert_eq!(layout.leaves(), vec![PaneId::from_raw(1)]);
        assert_eq!(
            layout.remove_leaf(PaneId::from_raw(1)),
            RemoveResult::RemovedSingle
        );
    }

    #[test]
    fn resize_grows_target_pane() {
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Right,
            None,
            area(),
        );
        let before = layout.rects(area(), &HashSet::new());
        assert!(layout.resize(
            PaneId::from_raw(1),
            SplitDirection::Horizontal,
            true,
            PaneSize::Percent(10),
            area()
        ));
        let after = layout.rects(area(), &HashSet::new());
        assert!(after[0].1.width > before[0].1.width);
    }

    #[test]
    fn swap_leaves_swaps_both_positions() {
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Right,
            None,
            area(),
        );
        assert!(layout.swap_leaves(PaneId::from_raw(1), PaneId::from_raw(2)));
        assert_eq!(
            layout.leaves(),
            vec![PaneId::from_raw(2), PaneId::from_raw(1)]
        );
    }

    #[test]
    fn focus_moves_right() {
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Right,
            None,
            area(),
        );
        let rects = layout.rects(area(), &HashSet::new());
        assert_eq!(
            find_focus(&rects, PaneId::from_raw(1), FocusDirection::Right),
            Some(PaneId::from_raw(2))
        );
        assert_eq!(
            find_focus(&rects, PaneId::from_raw(2), FocusDirection::Left),
            Some(PaneId::from_raw(1))
        );
    }
}
