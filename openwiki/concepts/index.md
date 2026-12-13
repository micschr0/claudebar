# Files

- [Sanitization and formatting helpers](sanitization-and-formatting.md) - The pure string transforms shared by every status segment — strip_control terminal-injection hardening, fish-style path abbreviation, and the number/time formatters (tokens, reset countdown, compact spans) — plus the locale-driven 12h/24h clock detection, all living in src/sanitize.rs and src/segment/clock.rs.
- [Segment catalog and per-segment contracts](segments-catalog.md) - The reference for every renderable status segment — Directory, Git, Model, Context, RateLimits, DevContext, Cost, Lines, Duration, Burn, Clock, UpdateNotice — documenting each one's input fields, emission contract, threshold gates, colors, glyphs, and live side effects.
- [Themes and styles](themes-and-styles.md) - How claudebar separates color (Theme) from glyph/decoration (Style), the registry! macro that keeps name tables and match arms in sync, and the theme × style resolution that flows into SegmentWriter.
