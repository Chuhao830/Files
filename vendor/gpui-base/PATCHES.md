# gpui-base patches for Files

Vendored from `gpui-base 0.9.0` (crates.io).

1. `src/input/base/state.rs` — `set_text_align` no longer returns early for
   multi-line editors. Explorer centers wrapped rename text in Tiles and the
   icon grids, and the element/layout code already draws every line using
   `TextAlign::Center`.
2. `src/input/base/element.rs` — for multi-line text, `LastLayout::content_width`
   is the wrap width (`bounds.width - RIGHT_MARGIN`) rather than the full input
   width. Centered lines are therefore centered inside the visible text column
   (e.g. the rename box's inner width), not shifted right by half of the
   engine's 10 px right margin.
