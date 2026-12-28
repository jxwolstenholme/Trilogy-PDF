# Measure a room with one click

**Status:** built and tested, but not offered yet: it still misses fittings in some bathrooms without saying so.

**Why:** clicking every corner of every room is slow.

1. Choose **Room area** and click inside a room on a drawing exported from CAD. The outline follows the inside face of the walls and becomes an ordinary area measurement on the current layer, in one undo step.
2. The outline is shown before it is added, so a wrong one can be dropped. Its corners can be edited afterwards like any area.
3. Door openings are closed with a straight line across the gap, up to a gap size the person can change (in real units, from the page's scale). Door swings do not become part of the outline.
4. Columns and other closed shapes inside the room can be taken off as cut-outs, with a switch. Text, furniture and hatching are not mistaken for walls where that can be told; when it can't, the result is still a preview the person accepts.
   What stands against a wall and could be floor or wall is shown as a part with its size, counted by default unless it is clearly wall, and the person or the tool can switch each part before the area is added. A warning is kept for what no part explains.
   Every stretch of the outline follows the face of a wall or closes a doorway from wall to wall. One that does neither is marked on the drawing with "Check this edge", and the result lists it.
5. When the region is open, leaks to the sheet edge or is ambiguous, say so and add nothing.
6. On a scan, or a page with no lines, say that the drawing has no lines to follow and point to the Area tool.
7. The page needs a scale first; without one the tool says so.
8. On a dense drawing it answers within a couple of seconds or stops at a stated limit, and the window keeps responding.
9. Rotated pages, page offsets and curved walls work.
