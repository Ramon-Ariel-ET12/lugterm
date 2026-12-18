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
                let (first_area, second_area) =
                    split_rect_nodes(area, *split_dir, *ratio, first, second);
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
                let (first_area, second_area) =
                    split_rect_nodes(area, *direction, *ratio, first, second);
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
    if dimension < 2 {
        return match direction {
            SplitDirection::Horizontal => (
                Rect::new(area.x, area.y, area.width, area.height),
                Rect::new(area.x + area.width, area.y, 0, area.height),
            ),
            SplitDirection::Vertical => (
                Rect::new(area.x, area.y, area.width, area.height),
                Rect::new(area.x, area.y + area.height, area.width, 0),
            ),
        };
    }
    let ratio = clamp_ratio(ratio, dimension);
    let rounded = ((f32::from(dimension) * ratio).round() as u16).clamp(1, dimension - 1);
    split_rect_first_dim(area, direction, rounded)
}

fn split_rect_first_dim(area: Rect, direction: SplitDirection, first_dim: u16) -> (Rect, Rect) {
    match direction {
        SplitDirection::Horizontal => {
            if area.width < 2 {
                return (
                    Rect::new(area.x, area.y, area.width, area.height),
                    Rect::new(area.x + area.width, area.y, 0, area.height),
                );
            }
            let first_width = first_dim.clamp(1, area.width - 1);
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
            let first_height = first_dim.clamp(1, area.height - 1);
            let second_height = area.height - first_height;
            (
                Rect::new(area.x, area.y, area.width, first_height),
                Rect::new(area.x, area.y + first_height, area.width, second_height),
            )
        }
    }
}

/// Splits `area` while respecting the minimum one-cell-per-leaf dimensions of
/// both subtrees. When the area is large enough to fit every leaf, no pane can
/// collapse to zero width/height.
fn split_rect_nodes(
    area: Rect,
    direction: SplitDirection,
    ratio: f32,
    first: &LayoutNode,
    second: &LayoutNode,
) -> (Rect, Rect) {
    let orientation = direction;
    let dimension = dimension_of(area, orientation);
    if dimension < 2 {
        return split_rect(area, orientation, ratio);
    }
    let ratio = clamp_ratio(ratio, dimension);
    let rounded = ((f32::from(dimension) * ratio).round() as u16).clamp(1, dimension - 1);
    let min_first = subtree_min_dimension(first, orientation);
    let min_second = subtree_min_dimension(second, orientation);
    let first_dim = if min_first.saturating_add(min_second) <= dimension {
        rounded
            .max(min_first)
            .min(dimension.saturating_sub(min_second))
    } else {
        rounded
    };
    split_rect_first_dim(area, orientation, first_dim)
}

impl LayoutNode {
    /// Resizes `target` toward `direction` by moving the boundary at that
    /// edge of the target.
    ///
    /// `grow = true` expands the target toward `direction`; `grow = false`
    /// contracts the target from that side. Only the split whose boundary is
    /// the target edge changes sides; nested same-orientation splits are
    /// compensated so sibling panes inside the resized subtree keep their exact
    /// dimensions instead of absorbing a proportional share. Sibling subtrees
    /// shrink or grow by the same cell delta, and minimum dimensions are
    /// enforced for every leaf so panes never collapse to zero cells. `amount`
    /// is cells or a percentage of the boundary split's parent dimension.
    pub fn resize(
        &mut self,
        target: PaneId,
        direction: Direction,
        grow: bool,
        amount: PaneSize,
        area: Rect,
    ) -> bool {
        let Some(target_dim) = self
            .rects(area, &HashSet::new())
            .into_iter()
            .find(|(pane, _)| *pane == target)
            .map(|(_, rect)| dimension_of(rect, direction.orientation()))
        else {
            return false;
        };
        if target_dim == 0 {
            return false;
        }
        let mut path = Vec::new();
        let mut found = None;
        locate_resize_boundary(self, target, direction, area, &mut path, &mut found);
        let Some((boundary_path, _boundary_area, target_in_first)) = found else {
            return false;
        };
        let backup = self.clone();
        let changed = resize_at_path(
            self,
            &boundary_path,
            target,
            direction,
            grow,
            amount,
            area,
            target_dim,
            target_in_first,
        );
        if !changed {
            *self = backup;
        }
        changed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChildSide {
    First,
    Second,
}

fn dimension_of(rect: Rect, orientation: SplitDirection) -> u16 {
    match orientation {
        SplitDirection::Horizontal => rect.width,
        SplitDirection::Vertical => rect.height,
    }
}

/// Minimum dimension required so every leaf in the subtree keeps at least one
/// cell along `orientation`.
fn subtree_min_dimension(node: &LayoutNode, orientation: SplitDirection) -> u16 {
    match node {
        LayoutNode::Leaf { .. } => 1,
        LayoutNode::Split {
            direction,
            first,
            second,
            ..
        } => {
            let first_min = subtree_min_dimension(first, orientation);
            let second_min = subtree_min_dimension(second, orientation);
            if *direction == orientation {
                first_min.saturating_add(second_min)
            } else {
                first_min.max(second_min)
            }
        }
    }
}

/// Finds the split whose boundary is the target's edge in `direction`.
///
/// For Right/Down the target must live in the first child, whose far edge is
/// the split boundary; for Left/Up it must live in the second child. Recursing
/// before testing the current split prefers the closest boundary to the
/// target, while a deeper split only wins when it actually bounds the target
/// leaf (not merely an ancestor subtree).
fn locate_resize_boundary(
    node: &LayoutNode,
    target: PaneId,
    direction: Direction,
    area: Rect,
    path: &mut Vec<ChildSide>,
    found: &mut Option<(Vec<ChildSide>, Rect, bool)>,
) {
    let LayoutNode::Split {
        direction: split_direction,
        ratio,
        first,
        second,
    } = node
    else {
        return;
    };
    let in_first = contains_pane(first, target);
    let in_second = contains_pane(second, target);
    if !in_first && !in_second {
        return;
    }
    let (first_area, second_area) = split_rect_nodes(area, *split_direction, *ratio, first, second);
    let side = if in_first {
        ChildSide::First
    } else {
        ChildSide::Second
    };
    let (child, child_area) = if in_first {
        (first.as_ref(), first_area)
    } else {
        (second.as_ref(), second_area)
    };
    path.push(side);
    locate_resize_boundary(child, target, direction, child_area, path, found);
    path.pop();
    if found.is_some() {
        return;
    }
    let qualifies = match direction {
        Direction::Right | Direction::Down => in_first,
        Direction::Left | Direction::Up => in_second,
    };
    if *split_direction == direction.orientation() && qualifies {
        *found = Some((path.clone(), area, in_first));
    }
}

/// Descends to the boundary split and applies the cell-exact resize.
#[allow(clippy::too_many_arguments)]
fn resize_at_path(
    node: &mut LayoutNode,
    path: &[ChildSide],
    target: PaneId,
    direction: Direction,
    grow: bool,
    amount: PaneSize,
    area: Rect,
    target_dim: u16,
    target_in_first: bool,
) -> bool {
    let Some((side, rest)) = path.split_first() else {
        return resize_boundary_split(
            node,
            target,
            direction,
            grow,
            amount,
            area,
            target_dim,
            target_in_first,
        );
    };
    let LayoutNode::Split {
        direction: split_direction,
        ratio,
        first,
        second,
    } = node
    else {
        return false;
    };
    let (first_area, second_area) = split_rect_nodes(area, *split_direction, *ratio, first, second);
    match side {
        ChildSide::First => resize_at_path(
            first,
            rest,
            target,
            direction,
            grow,
            amount,
            first_area,
            target_dim,
            target_in_first,
        ),
        ChildSide::Second => resize_at_path(
            second,
            rest,
            target,
            direction,
            grow,
            amount,
            second_area,
            target_dim,
            target_in_first,
        ),
    }
}

#[allow(clippy::too_many_arguments)]
fn resize_boundary_split(
    node: &mut LayoutNode,
    target: PaneId,
    direction: Direction,
    grow: bool,
    amount: PaneSize,
    area: Rect,
    target_dim: u16,
    target_in_first: bool,
) -> bool {
    let orientation = direction.orientation();
    let LayoutNode::Split {
        direction: split_direction,
        ratio,
        first,
        second,
    } = node
    else {
        return false;
    };
    let split_direction = *split_direction;
    if split_direction != orientation {
        return false;
    }
    let parent_dim = dimension_of(area, orientation);
    if parent_dim < 2 {
        return false;
    }
    let (first_area, second_area) = split_rect_nodes(area, split_direction, *ratio, first, second);
    let (old_first_dim, old_second_dim) = (
        dimension_of(first_area, orientation),
        dimension_of(second_area, orientation),
    );
    let old_target_side_dim = if target_in_first {
        old_first_dim
    } else {
        old_second_dim
    };
    let sibling_dim = if target_in_first {
        old_second_dim
    } else {
        old_first_dim
    };
    let sibling_node = if target_in_first {
        second.as_ref()
    } else {
        first.as_ref()
    };
    let min_sibling = subtree_min_dimension(sibling_node, orientation);
    let requested = match amount {
        PaneSize::Percent(percent) => {
            let raw = f32::from(parent_dim) * f32::from(percent) / 100.0;
            u16::try_from(raw.round().max(1.0) as u32)
                .unwrap_or(u16::MAX)
                .max(1)
        }
        PaneSize::Cells(cells) => cells.max(1),
    };
    let signed = if grow {
        i32::from(requested)
    } else {
        -i32::from(requested)
    };
    let effective = if signed > 0 {
        let max_grow = i32::from(sibling_dim.saturating_sub(min_sibling));
        signed.min(max_grow)
    } else {
        let max_shrink = i32::from(target_dim.saturating_sub(1));
        signed.max(-max_shrink)
    };
    if effective == 0 {
        return false;
    }
    let new_target_side = i32::from(old_target_side_dim) + effective;
    if new_target_side <= 0 || new_target_side >= i32::from(parent_dim) {
        return false;
    }
    let new_target_side = new_target_side as u16;
    let new_sibling_dim = parent_dim - new_target_side;
    let new_first_dim = if target_in_first {
        new_target_side
    } else {
        new_sibling_dim
    };
    *ratio = f32::from(new_first_dim) / f32::from(parent_dim);
    let (new_first_area, new_second_area) =
        split_rect_nodes(area, split_direction, *ratio, first, second);
    let (old_target_area, new_target_area, target_child) = if target_in_first {
        (first_area, new_first_area, first.as_mut())
    } else {
        (second_area, new_second_area, second.as_mut())
    };
    preserve_target_shift(
        target_child,
        target,
        orientation,
        old_target_area,
        new_target_area,
        effective,
    )
}

/// Keeps sibling panes inside the resized subtree at their old exact size
/// while the target leaf absorbs the full cell delta.
fn preserve_target_shift(
    node: &mut LayoutNode,
    target: PaneId,
    orientation: SplitDirection,
    old_area: Rect,
    new_area: Rect,
    signed_delta: i32,
) -> bool {
    match node {
        LayoutNode::Leaf { pane } => {
            if *pane != target {
                return false;
            }
            let old_dim = i32::from(dimension_of(old_area, orientation));
            let new_dim = i32::from(dimension_of(new_area, orientation));
            new_dim > 0 && new_dim - old_dim == signed_delta
        }
        LayoutNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            let split_direction = *direction;
            let in_first = contains_pane(first, target);
            let in_second = contains_pane(second, target);
            if !in_first && !in_second {
                return false;
            }
            let old_ratio = *ratio;
            let (old_first, old_second) =
                split_rect_nodes(old_area, split_direction, old_ratio, first, second);
            if split_direction == orientation {
                let new_parent_dim = dimension_of(new_area, orientation);
                if new_parent_dim == 0 {
                    return false;
                }
                let (new_first_dim, new_second_dim) = if in_first {
                    let sibling_dim = dimension_of(old_second, orientation);
                    (new_parent_dim.saturating_sub(sibling_dim), sibling_dim)
                } else {
                    let sibling_dim = dimension_of(old_first, orientation);
                    (sibling_dim, new_parent_dim.saturating_sub(sibling_dim))
                };
                if new_first_dim == 0
                    || new_second_dim == 0
                    || new_first_dim.saturating_add(new_second_dim) != new_parent_dim
                {
                    return false;
                }
                *ratio = f32::from(new_first_dim) / f32::from(new_parent_dim);
            }
            let (new_first, new_second) =
                split_rect_nodes(new_area, split_direction, *ratio, first, second);
            if in_first {
                preserve_target_shift(
                    first,
                    target,
                    orientation,
                    old_first,
                    new_first,
                    signed_delta,
                )
            } else {
                preserve_target_shift(
                    second,
                    target,
                    orientation,
                    old_second,
                    new_second,
                    signed_delta,
                )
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
    fn directional_resize_is_reversible_for_simple_and_nested_layouts() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let p4 = PaneId::from_raw(4);
        let area = Rect::new(0, 0, 100, 40);
        let mut layouts = Vec::new();

        let mut horizontal = LayoutNode::leaf(p1);
        horizontal.split(p1, p2, Direction::Right, None, area);
        layouts.push(horizontal);

        let mut vertical = LayoutNode::leaf(p1);
        vertical.split(p1, p2, Direction::Down, None, area);
        layouts.push(vertical);

        // Nested different orientation: [p1][p2 / p3]
        let mut mixed = LayoutNode::leaf(p1);
        mixed.split(p1, p2, Direction::Right, None, area);
        mixed.split(p2, p3, Direction::Down, None, area);
        layouts.push(mixed);

        // Nested same orientation: [[p1][p2]][p3]
        let mut same = LayoutNode::leaf(p1);
        same.split(p1, p2, Direction::Right, None, area);
        same.split(p2, p3, Direction::Down, None, area);
        same.split(p2, p4, Direction::Right, None, area);
        layouts.push(same);

        for (layout_index, layout) in layouts.iter().enumerate() {
            assert_valid_geometry(layout, area);
            let base = layout.rects(area, &HashSet::new());
            for &(pane, _) in &base {
                for direction in [
                    Direction::Left,
                    Direction::Right,
                    Direction::Up,
                    Direction::Down,
                ] {
                    for amount in [
                        PaneSize::Cells(5),
                        PaneSize::Percent(5),
                        PaneSize::Percent(20),
                    ] {
                        let mut grown = layout.clone();
                        let grew = grown.resize(pane, direction, true, amount, area);
                        let after_grow = grown.rects(area, &HashSet::new());
                        let mut shrunk = layout.clone();
                        let shrank = shrunk.resize(pane, direction, false, amount, area);
                        let after_shrink = shrunk.rects(area, &HashSet::new());
                        let base_rect = base.iter().find(|(id, _)| *id == pane).unwrap().1;
                        let grow_rect = after_grow.iter().find(|(id, _)| *id == pane).unwrap().1;
                        let shrink_rect =
                            after_shrink.iter().find(|(id, _)| *id == pane).unwrap().1;
                        let metric = |rect: Rect| match direction.orientation() {
                            SplitDirection::Horizontal => rect.width,
                            SplitDirection::Vertical => rect.height,
                        };
                        if grew {
                            assert!(
                                metric(grow_rect) > metric(base_rect),
                                "layout {layout_index} {pane:?} {direction:?} grew but did not increase: {base_rect:?} -> {grow_rect:?}"
                            );
                            assert_valid_geometry(&grown, area);
                            assert!(
                                shrank,
                                "layout {layout_index} {pane:?} {direction:?} grow succeeded but shrink failed"
                            );
                            assert!(
                                metric(shrink_rect) < metric(base_rect),
                                "layout {layout_index} {pane:?} {direction:?} shrank but did not decrease: {base_rect:?} -> {shrink_rect:?}"
                            );
                            assert_valid_geometry(&shrunk, area);
                            let mut round_trip = grown.clone();
                            assert!(round_trip.resize(pane, direction, false, amount, area,));
                            let restored = round_trip.rects(area, &HashSet::new());
                            assert_eq!(
                                restored, base,
                                "layout {layout_index} {pane:?} {direction:?} {amount:?} grow->shrink was not reversible: grown={after_grow:?}"
                            );
                        } else {
                            assert!(
                                !shrank,
                                "layout {layout_index} {pane:?} {direction:?} grow failed but shrink succeeded"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn nested_same_orientation_resize_exchanges_only_adjacent_siblings() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let area = Rect::new(0, 0, 100, 40);
        // [[p1][p2]][p3]
        let layout = LayoutNode::Split {
            direction: SplitDirection::Horizontal,
            ratio: 0.5,
            first: Box::new(LayoutNode::Split {
                direction: SplitDirection::Horizontal,
                ratio: 0.5,
                first: Box::new(LayoutNode::leaf(p1)),
                second: Box::new(LayoutNode::leaf(p2)),
            }),
            second: Box::new(LayoutNode::leaf(p3)),
        };
        assert_valid_geometry(&layout, area);
        let base = layout.rects(area, &HashSet::new());
        let width = |rects: &[(PaneId, Rect)], id: PaneId| {
            rects.iter().find(|(pane, _)| *pane == id).unwrap().1.width
        };
        assert_eq!(width(&base, p1), 25);
        assert_eq!(width(&base, p2), 25);
        assert_eq!(width(&base, p3), 50);

        let mut resized = layout.clone();
        assert!(resized.resize(p2, Direction::Right, true, PaneSize::Cells(5), area));
        let grown = resized.rects(area, &HashSet::new());
        assert_eq!(width(&grown, p1), 25, "unrelated p1 must not change");
        assert_eq!(
            width(&grown, p2),
            30,
            "target p2 must absorb the full delta"
        );
        assert_eq!(width(&grown, p3), 45, "adjacent p3 must exchange the delta");
        assert_valid_geometry(&resized, area);

        assert!(resized.resize(p2, Direction::Right, false, PaneSize::Cells(5), area));
        assert_eq!(resized.rects(area, &HashSet::new()), base);

        // p1's right edge is the inner split; resizing it must not move p3.
        assert!(resized.resize(p1, Direction::Right, true, PaneSize::Cells(4), area));
        let inner = resized.rects(area, &HashSet::new());
        assert_eq!(width(&inner, p1), 29);
        assert_eq!(width(&inner, p2), 21);
        assert_eq!(width(&inner, p3), 50);
        assert!(resized.resize(p1, Direction::Right, false, PaneSize::Cells(4), area));
        assert_eq!(resized.rects(area, &HashSet::new()), base);
    }

    #[test]
    fn resize_never_collapses_any_leaf_at_minimum_dimensions() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let p4 = PaneId::from_raw(4);
        let area = Rect::new(0, 0, 30, 15);
        // [p1][p2 / [p3][p4]] with a narrow branch to stress minimum sizes.
        let mut layout = LayoutNode::leaf(p1);
        assert!(layout.split(p1, p2, Direction::Right, None, area));
        assert!(layout.split(p2, p3, Direction::Down, None, area));
        assert!(layout.split(p2, p4, Direction::Right, None, area));
        assert_valid_geometry(&layout, area);
        for _ in 0..80 {
            let _ = layout.resize(p1, Direction::Right, true, PaneSize::Percent(50), area);
            let _ = layout.resize(p2, Direction::Left, true, PaneSize::Percent(50), area);
            let _ = layout.resize(p2, Direction::Down, true, PaneSize::Percent(50), area);
            let _ = layout.resize(p4, Direction::Left, true, PaneSize::Percent(50), area);
            let _ = layout.resize(p3, Direction::Up, true, PaneSize::Percent(50), area);
            let rects = layout.rects(area, &HashSet::new());
            assert_eq!(
                rects.len(),
                4,
                "a leaf collapsed and disappeared: {rects:?}"
            );
            assert!(
                rects
                    .iter()
                    .all(|(_, rect)| rect.width >= 1 && rect.height >= 1)
            );
            assert_valid_geometry(&layout, area);
        }
        for _ in 0..80 {
            let _ = layout.resize(p1, Direction::Right, false, PaneSize::Percent(50), area);
            let _ = layout.resize(p2, Direction::Left, false, PaneSize::Percent(50), area);
            let _ = layout.resize(p2, Direction::Down, false, PaneSize::Percent(50), area);
            let _ = layout.resize(p4, Direction::Left, false, PaneSize::Percent(50), area);
            let _ = layout.resize(p3, Direction::Up, false, PaneSize::Percent(50), area);
            let rects = layout.rects(area, &HashSet::new());
            assert_eq!(
                rects.len(),
                4,
                "a leaf collapsed and disappeared: {rects:?}"
            );
            assert!(
                rects
                    .iter()
                    .all(|(_, rect)| rect.width >= 1 && rect.height >= 1)
            );
            assert_valid_geometry(&layout, area);
        }
    }

    #[test]
    fn alternating_resize_cycles_do_not_drift() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let area = Rect::new(0, 0, 120, 35);
        let mut layout = LayoutNode::leaf(p1);
        assert!(layout.split(p1, p2, Direction::Right, None, area));
        let base = layout.rects(area, &HashSet::new());
        for _ in 0..200 {
            assert!(layout.resize(p1, Direction::Right, true, PaneSize::Percent(5), area));
            assert!(layout.resize(p1, Direction::Right, false, PaneSize::Percent(5), area));
            assert_eq!(layout.rects(area, &HashSet::new()), base);
            assert!(layout.resize(p2, Direction::Left, true, PaneSize::Cells(7), area));
            assert!(layout.resize(p2, Direction::Left, false, PaneSize::Cells(7), area));
            assert_eq!(layout.rects(area, &HashSet::new()), base);
        }
    }

    #[test]
    fn feasible_narrow_areas_keep_every_leaf_at_least_one_cell() {
        let p1 = PaneId::from_raw(1);
        let p2 = PaneId::from_raw(2);
        let p3 = PaneId::from_raw(3);
        let p4 = PaneId::from_raw(4);
        // [p1][vertical(top=[p2][p4], bottom=p3)]: min width 3, min height 2.
        let mut layout = LayoutNode::leaf(p1);
        assert!(layout.split(p1, p2, Direction::Right, None, Rect::new(0, 0, 30, 20)));
        assert!(layout.split(p2, p3, Direction::Down, None, Rect::new(0, 0, 30, 20)));
        assert!(layout.split(p2, p4, Direction::Right, None, Rect::new(0, 0, 30, 20)));
        for width in 3u16..40 {
            for height in 2u16..25 {
                let area = Rect::new(0, 0, width, height);
                let rects = layout.rects(area, &HashSet::new());
                assert_eq!(
                    rects.len(),
                    4,
                    "leaf collapsed in feasible {width}x{height}: {rects:?}"
                );
                assert!(
                    rects
                        .iter()
                        .all(|(_, rect)| rect.width >= 1 && rect.height >= 1),
                    "zero-sized leaf in {width}x{height}: {rects:?}"
                );
                assert_valid_geometry(&layout, area);
            }
        }

        // [[p1][p2]][p3]: min width 3, min height 1.
        let nested = LayoutNode::Split {
            direction: SplitDirection::Horizontal,
            ratio: 0.5,
            first: Box::new(LayoutNode::Split {
                direction: SplitDirection::Horizontal,
                ratio: 0.5,
                first: Box::new(LayoutNode::leaf(p1)),
                second: Box::new(LayoutNode::leaf(p2)),
            }),
            second: Box::new(LayoutNode::leaf(p3)),
        };
        for width in 3u16..30 {
            for height in 1u16..10 {
                let area = Rect::new(0, 0, width, height);
                let rects = nested.rects(area, &HashSet::new());
                assert_eq!(
                    rects.len(),
                    3,
                    "leaf collapsed in feasible {width}x{height}"
                );
                assert!(
                    rects
                        .iter()
                        .all(|(_, rect)| rect.width >= 1 && rect.height >= 1),
                    "zero-sized leaf in {width}x{height}: {rects:?}"
                );
                assert_valid_geometry(&nested, area);
            }
        }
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
