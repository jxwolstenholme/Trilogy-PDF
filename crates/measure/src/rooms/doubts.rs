//! What may be wrong with an outline.
use serde::Serialize;

/// Another way to read the lines, which would give another area.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, thiserror::Error)]
#[serde(rename_all = "snake_case")]
pub enum Doubt {
    #[error("Single lines were taken for walls, because nothing else closes the room. Check that the outline follows walls and not a grid line.")]
    SingleLines,
    #[error("There are lines inside the outline that could be walls. If one of them is a wall, the room is smaller than this.")]
    LinesInside,
    #[error(
        "Something drawn against a wall, such as a worktop, a wardrobe or a bed, was counted as part of the room. If it is a wall, the room is smaller than this."
    )]
    Furniture,
    #[error(
        "Several lines run close together along the walls. The outline follows the innermost, which may be a skirting, a pipe or a cupboard front. If it is, the room is larger than this."
    )]
    CloseLines,
    #[error("Something that stands on its own was taken for a wall. If it is furniture, the room is larger than this.")]
    FreeStanding,
    #[error("The outline runs on through an opening wider than the widest one closed. If that is where the room ends, it is smaller than this.")]
    WideOpening,
    #[error("This is small enough to be a cupboard, a shaft or a piece of furniture. Check that it is the space you meant.")]
    Small,
}
