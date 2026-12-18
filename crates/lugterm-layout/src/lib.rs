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

fn clamp_ratio(ratio: f32, dimension: u16) -> f32 {
    if dimension < 2 {
        return 0.5;
    }
    let min = 1.0 / f32::from(dimension);
    ratio.clamp(min, 1.0 - min)
}

fn contains_pane(node: &LayoutNode, target: PaneId) -> bool {
    match node {
        LayoutNode::Leaf { pane } => *pane == target,
        LayoutNode::Split { first, second, .. } => {
            contains_pane(first, target) || contains_pane(second, target)
        }
    }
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
                let fraction = clamp_ratio(fraction, u16::try_from(dimension).unwrap_or(u16::MAX));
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
    let dimension = match direction {
        SplitDirection::Horizontal => area.width,
        SplitDirection::Vertical => area.height,
    };
    let ratio = clamp_ratio(ratio, dimension);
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
    /// Resizes `target` by moving its boundary in `direction`.
    ///
    /// `grow = true` expands the target toward `direction`; `grow = false`
    /// contracts the target from that side. The nearest matching split boundary
    /// in the requested direction is adjusted, so nested layouts preserve their
    /// tree shape and never overlap or lose panes. `amount` is interpreted as
    /// cells or percent of the split's parent dimension.
    pub fn resize(
        &mut self,
        target: PaneId,
        direction: Direction,
        grow: bool,
        amount: PaneSize,
        area: Rect,
    ) -> bool {
        match self {
            Self::Leaf { .. } => false,
            Self::Split {
                direction: split_direction,
                ratio,
                first,
                second,
            } => {
                let (first_area, second_area) = split_rect(area, *split_direction, *ratio);
                let in_first = contains_pane(first, target);
                let in_second = contains_pane(second, target);
                if !in_first && !in_second {
                    return false;
                }
                if *split_direction != direction.orientation() {
                    return if in_first {
                        first.resize(target, direction, grow, amount, first_area)
                    } else {
                        second.resize(target, direction, grow, amount, second_area)
                    };
                }
                let forward = matches!(direction, Direction::Right | Direction::Down);
                if in_first {
                    if forward {
                        if first.resize(target, direction, grow, amount, first_area) {
                            return true;
                        }
                    } else {
                        return first.resize(target, direction, grow, amount, first_area);
                    }
                } else if forward {
                    return second.resize(target, direction, grow, amount, second_area);
                } else if second.resize(target, direction, grow, amount, second_area) {
                    return true;
                }
                let dimension = match direction.orientation() {
                    SplitDirection::Horizontal => area.width,
                    SplitDirection::Vertical => area.height,
                };
                if dimension < 2 {
                    return false;
                }
                let parent = f32::from(dimension);
                let delta = match amount {
                    PaneSize::Percent(percent) => f32::from(percent) / 100.0,
                    PaneSize::Cells(cells) => f32::from(cells) / parent,
                };
                let candidate = if in_first {
                    if grow { *ratio + delta } else { *ratio - delta }
                } else if grow {
                    *ratio - delta
                } else {
                    *ratio + delta
                };
                let clamped = clamp_ratio(candidate, dimension);
                if (clamped - *ratio).abs() <= f32::EPSILON {
                    return false;
                }
                *ratio = clamped;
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

    fn width_of(layout: &LayoutNode, pane: PaneId) -> u16 {
        layout
            .rects(area(), &HashSet::new())
            .into_iter()
            .find(|(id, _)| *id == pane)
            .map(|(_, rect)| rect.width)
            .unwrap_or(0)
    }

    fn height_of(layout: &LayoutNode, pane: PaneId) -> u16 {
        layout
            .rects(area(), &HashSet::new())
            .into_iter()
            .find(|(id, _)| *id == pane)
            .map(|(_, rect)| rect.height)
            .unwrap_or(0)
    }

    fn assert_valid_geometry(layout: &LayoutNode, area: Rect) {
        let rects = layout.rects(area, &HashSet::new());
        let mut cells = HashSet::new();
        for (id, rect) in &rects {
            assert!(rect.width > 0 && rect.height > 0, "empty rect for {id}");
            assert!(
                rect.x >= area.x
                    && rect.y >= area.y
                    && rect.x + rect.width <= area.x + area.width
                    && rect.y + rect.height <= area.y + area.height,
                "rect out of bounds for {id}: {rect:?} in {area:?}"
            );
            for y in rect.y..rect.y + rect.height {
                for x in rect.x..rect.x + rect.width {
                    assert!(cells.insert((x, y)), "overlap at {x},{y} for {id}");
                }
            }
        }
        assert_eq!(
            cells.len(),
            usize::from(area.width) * usize::from(area.height),
            "panes must exactly tile the window area: {rects:?}"
        );
    }

    #[test]
    fn resize_moves_boundaries_in_all_four_directions() {
        // Horizontal split: p1 is left, p2 is right.
        let mut layout = LayoutNode::leaf(PaneId::from_raw(1));
        layout.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Right,
            None,
            area(),
        );
        assert_valid_geometry(&layout, area());
        let left_before = width_of(&layout, PaneId::from_raw(1));
        let right_before = width_of(&layout, PaneId::from_raw(2));
        assert!(layout.resize(
            PaneId::from_raw(1),
            Direction::Right,
            true,
            PaneSize::Percent(10),
            area(),
        ));
        assert!(width_of(&layout, PaneId::from_raw(1)) > left_before);
        assert!(width_of(&layout, PaneId::from_raw(2)) < right_before);
        assert_valid_geometry(&layout, area());
        // The left pane has no boundary to its left.
        assert!(!layout.resize(
            PaneId::from_raw(1),
            Direction::Left,
            true,
            PaneSize::Percent(10),
            area(),
        ));
        let right_after_grow = width_of(&layout, PaneId::from_raw(2));
        assert!(layout.resize(
            PaneId::from_raw(2),
            Direction::Left,
            true,
            PaneSize::Percent(10),
            area(),
        ));
        assert!(width_of(&layout, PaneId::from_raw(2)) > right_after_grow);
        assert!(!layout.resize(
            PaneId::from_raw(2),
            Direction::Right,
            true,
            PaneSize::Percent(10),
            area(),
        ));
        assert_valid_geometry(&layout, area());

        // Vertical split: p1 is top, p2 is bottom.
        let mut vertical = LayoutNode::leaf(PaneId::from_raw(1));
        vertical.split(
            PaneId::from_raw(1),
            PaneId::from_raw(2),
            Direction::Down,
            None,
            area(),
        );
        let top_before = height_of(&vertical, PaneId::from_raw(1));
        assert!(vertical.resize(
            PaneId::from_raw(1),
            Direction::Down,
            true,
            PaneSize::Cells(4),
            area(),
        ));
        assert!(height_of(&vertical, PaneId::from_raw(1)) > top_before);
        assert!(!vertical.resize(
            PaneId::from_raw(1),
            Direction::Up,
            true,
            PaneSize::Cells(4),
            area(),
        ));
        let bottom_after = height_of(&vertical, PaneId::from_raw(2));
        assert!(vertical.resize(
            PaneId::from_raw(2),
            Direction::Up,
            true,
            PaneSize::Cells(4),
            area(),
        ));
        assert!(height_of(&vertical, PaneId::from_raw(2)) > bottom_after);
        assert_valid_geometry(&vertical, area());
    }

    #[test]
    fn resize_selects_nearest_matching_boundary_in_nested_layout() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let mut layout = LayoutNode::leaf(p1);
        layout.split(p1, p2, Direction::Right, None, area());
        layout.split(p2, p3, Direction::Down, None, area());
        assert_valid_geometry(&layout, area());
        let p2_width = width_of(&layout, p2);
        assert!(layout.resize(p2, Direction::Left, true, PaneSize::Cells(6), area(),));
        assert!(width_of(&layout, p2) > p2_width);
        let p2_height = height_of(&layout, p2);
        assert!(layout.resize(p2, Direction::Down, true, PaneSize::Cells(3), area(),));
        assert!(height_of(&layout, p2) > p2_height);
        assert_valid_geometry(&layout, area());
        let p3_height = height_of(&layout, p3);
        assert!(layout.resize(p3, Direction::Up, true, PaneSize::Cells(2), area(),));
        assert!(height_of(&layout, p3) > p3_height);
        assert_valid_geometry(&layout, area());
    }

    #[test]
    fn repeated_resize_respects_minimum_cells_and_geometry() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let mut layout = LayoutNode::leaf(p1);
        layout.split(p1, p2, Direction::Right, None, area());
        for _ in 0..100 {
            let _ = layout.resize(p1, Direction::Right, true, PaneSize::Percent(50), area());
            assert_valid_geometry(&layout, area());
        }
        let rects = layout.rects(area(), &HashSet::new());
        assert!(rects.iter().all(|(_, rect)| rect.width >= 1));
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
