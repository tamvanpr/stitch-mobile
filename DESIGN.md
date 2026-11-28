# Design brief: Stitch Mobile

## Purpose
Offline Android tool for stitching comic pages into long vertical strips and
splitting them at safe gutters. Used one-handed on a phone, often with 200+
pages, so progress and state must stay legible without decoration.

## Direction
Name: editorial-quiet. Palette: user-chosen steel blue on warm paper (light)
and warm graphite (dark). Light-first; dark scheme is fully designed.

## Palette
Accent `#3B5BA9` (light) / `#799CE9` (dark), used only for the primary action,
selected state, and the single key figure. Neutrals: paper `#F7F5F0`, surface
`#FCFAF6`, container `#F1EEE7`, variant `#EDE9E1`; graphite `#191A1D`,
surface `#202126`, container `#242529`. Text: primary `#1C1B18` / `#EDEAE3`,
secondary `#4E4B45` / `#B9BBC2`. Status: error only, separate from the accent.

## Type
Display: system serif (`FontFamily.Serif`). Text: system sans (`FontFamily.SansSerif`).
Mono: system monospace for counts and sizes. Base 16sp, ratio 1.20. Two weights
per screen (regular, medium). Numeric columns use tabular figures.

## Shape and density
Radii: 4dp labels, 8dp controls, 16dp containers. Balanced density: 52-60dp
rows, 16dp screen margin, 24dp between sections. Touch targets at least 48dp.

## Layout rules
Left alignment edge. One serif display title per screen is the focal point.
Sections are introduced by a short rule plus label (the signature move).
Group with space and one tonal container; a card is allowed only for an
item that stands alone. Section gaps are larger than inner gaps.

## Motion
Press: Material ripple. Selection: 150ms color/weight change. Screen change:
200ms fade-through. Counts tick or slide, never cross-fade. System animation
scale 0 becomes instant transitions.

## Signature
A 24dp rule followed by a small section label above each grouped block.

## Never
No emoji, no glyph icons, no gradients, no second accent hue, no card around
every row, no centered long text, no hardcoded color or font size in screens.

## Launcher and splash
The launcher/splash background remains logo teal `#0F766E` by earlier explicit
choice; only the in-app palette changes to steel blue.

## Open questions
None. UI copy remains Indonesian/English through `tr()` per explicit user
request, not resource strings.
