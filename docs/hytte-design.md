# Hytte 2.0 design direction

[Compare the three concepts](img/hytte-concepts.png). Use the left column as the reference. The following decisions take precedence over the illustrative mockups.

## Obsidian

Keep the existing Hytte logo and top-edge silhouette. Expanded panes meet the screen edge flush, with curved shoulders and rounded lower corners. In dark mode, Obsidian uses pure black at every opacity. The slider changes transparency only. Aurora is a separate skin. Keep foreground controls independent of body opacity. Reserve a faint Aurora-style edge tint for new requests. Use Precision's aligned columns and tabular figures for time, progress and system readings.

Starting values in Windows logical pixels, to validate at 100%, 125%, 150% and 200% scaling.

- Surface #000000, raised controls #20262E, primary text #F5F7FA, secondary #B4BEC9, accent #79CEFF. Use dark ink on filled accent buttons.
- Amber #FFBD55 for attention, green #63DB96 for success, coral #FF8080 for failure. Pair status with an icon and text.
- Segoe UI Variable, 18 semibold headings, 14 body, 12 metadata. One rounded outline icon family at 18 or 20.
- 4 unit spacing grid, 16 outer padding, 8 between controls, 12 control radius, 24 lower shell radius. Minimum 32 square hit areas. Visible keyboard focus and explicit toggle states.

## Navigation and personalization

See [Home profiles and flows](profiles-and-flows.md) for contextual tabs, tile customization, profiles and optional focus completion automation. Search for tools in the command palette. Open Inbox from the Home header.

## Motion

The shell and group transitions use damped springs. Entering and leaving panes share the same row reveal curve to preserve continuity on reversal. Home tiles move as a group. Tab labels collapse when the available panes need more space. Reduced motion skips interpolation.
