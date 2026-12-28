//! What may be wrong with an outline.
use serde::Serialize;

/// Another way to read the lines, which would give another area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum Doubt {
    #[error("Part of the outline follows no wall and closes no doorway. Check this edge, which is marked on the page.")]
    CheckEdge,
    #[error("Single lines were taken for walls, because nothing else closes the room. Check that the outline follows walls and not a grid line.")]
    SingleLines,
    #[error("There are lines inside the outline that could be walls. If one of them is a wall, the room is smaller than this.")]
    LinesInside,
    #[error(
        "Two lines close together across the room were taken for a wall. If they are pipes, a screen or the front of a row of cubicles, the room is larger than this."
    )]
    CloseLines,
    #[error("Something that stands on its own was taken for a wall. If it is furniture, the room is larger than this.")]
    FreeStanding,
    #[error("The outline runs on through an opening wider than the widest one closed. If that is where the room ends, it is smaller than this.")]
    WideOpening,
    #[error("This is small enough to be a cupboard, a shaft or a piece of furniture. Check that it is the space you meant.")]
    Small,
}
