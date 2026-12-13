# Files

- [Input parsing: forgiving Claude Code session JSON](input-parsing.md) - How claudebar's stdin session JSON is parsed into InputData via a forgiving Coerce deserializer so any malformed field degrades to None rather than aborting the render.
- [Architecture overview](overview.md) - Layered module graph and invariants of the claudebar binary: model → render → segment → themes/styles, the single-render-path invariant, render-composition sub-layers (writer/bar/width/float), auto-layout, and tui feature gating.
- [Render pipeline (hot path)](render-pipeline.md) - The end-to-end flow that turns Claude Code hook JSON on stdin into an ANSI status line and an optional plain-text float file — render_line vs render_sample vs render_with, fixed vs auto layout, SegmentWriter emission, width computation, and where live side effects happen.
