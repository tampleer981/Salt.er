# Design language

Salt.er looks like a part of Windows 11: a translucent Fluent flyout over the
desktop. It draws its own controls, with the metrics, colours and states of the
WinUI ones. This page is the reference for `crates/salter-ui`.

## Principles

- **System first.** The user's theme, accent colour, transparency, contrast,
  animation and scrolling settings all apply. Fonts and icons are the system's.
- **Content over chrome.** The desktop shows through the window; wallpapers are
  the only colourful surfaces. The brand appears in the header's mark and the
  accent dot of the wordmark only.
- **Quiet motion.** Short, one-off transitions; nothing runs continuously except
  the loading placeholders and progress rings, and only while something loads.

## Colours

`theme.rs` holds every colour. Names and values follow the WinUI theme
resources; `Theme::new` builds the dark, light or high-contrast set.

| Token | WinUI resource | Use |
| --- | --- | --- |
| `text`, `text_secondary`, `text_tertiary`, `text_disabled` | `TextFillColor…` | Titles and values; descriptions; hints and credits; disabled controls |
| `accent`, `accent_text`, `on_accent` | `AccentFillColorDefault`, `AccentTextFillColorPrimary`, `TextOnAccentFillColorPrimary` | Selected pills, primary buttons, links, the wordmark dot |
| `control`, `control_hover`, `control_pressed` | `ControlFillColor…` | Buttons, unselected pills, image placeholders |
| `subtle_hover`, `subtle_pressed` | `SubtleFillColor…` | Icon buttons, segments, menu items, tag pills |
| `track`, `segment` | `ControlAltFillColorSecondary`, `ControlSolidFillColorDefault` | Segmented controls, check boxes, switches |
| `card`, `card_stroke` | `CardBackgroundFillColorDefault`, `CardStrokeColorDefault` | Filters panel, settings cards |
| `control_stroke`, `control_strong` | `ControlStrokeColorDefault`, `ControlStrongStrokeColorDefault` | Outlines; the underline of text boxes, check boxes and switches |
| `divider` | `DividerStrokeColorDefault` | Hairlines under headers and above the detail action |
| `floating…`, `popup` | | Refresh button and toast; menus and tooltips |
| `glass` | | The very light layer over the acrylic |
| `solid` | | The background without acrylic: a soft vertical gradient |
| `rim` | | The window's outline, drawn by the system |

## Type and geometry

- Segoe UI Variable, or Segoe UI on Windows 10. Caption 12, body 14, title 20;
  semi-bold for headers and selections. Titles use the Display cut.
- Icons are Segoe Fluent Icons glyphs (Segoe MDL2 Assets on Windows 10).
- Cards and wallpapers have 8 px corners, controls 4 px, pills are round.
- Side padding is 12 px, gaps between cards 8 px, headers are 48 px high.
- The renderer rounds every edge to whole physical pixels, so lines stay sharp
  at any display scale.

## Window

The flyout is 372 × 660 px and shrinks on small screens. The acrylic
(`Acrylic::glass`) is the blurred desktop with its brightness pulled towards a
dark or light tint: clearly translucent, yet readable over any wallpaper.

**Rim rule.** The window manager rounds the corners, draws the one-pixel outline
(`rim`) and casts the shadow. The contents fill the whole window with square
corners. Never draw an outline or a rounded shape along the window's edge: it
cannot match the system's curve exactly, and light pixels show in between.

## Components

| Component | Look |
| --- | --- |
| Header | Brand mark, name, 32 px icon buttons on the right, hairline below |
| Text box | Translucent fill, underline that turns into a 2 px accent line with the focus; clear button while typing |
| Pills | Genres (30 px) and filter values (26 px); the selected one has the accent fill |
| Sort tabs | Text tabs with a 16 px accent bar under the selected one |
| Wallpaper card | Rounded image; pointing at it adds a lighter outline, the resolution and an accent **Set** button |
| Refresh | 40 px floating circle |
| Settings card | Icon, title and description on the left; the control on the right or below |
| Segmented control | Track with a raised tile; display and theme choice |
| Toast | Floating bar with a status icon, visible for 2.4 seconds |
| Menu, tooltip | Floating surfaces, always kept inside the window |

## Motion

| What | How |
| --- | --- |
| Opening | Fades in and rises 12 px in 180 ms |
| Changing screens | Fades in 150 ms; the details also rise like a sheet |
| Pointer feedback | 83 ms, as in the WinUI templates |
| Hover overlay, switch, tab bar | 150 ms |
| Images | Fade in over 200 ms once loaded |
| Mouse wheel | Glides to its target; touchpads and fingers scroll directly |

`Transitions` in `anim.rs` drives all of it. When Windows animation effects are
off, everything jumps to its final state.

## Keyboard

<kbd>Tab</kbd> visits each control, and each list once. The arrow keys move
within a list; in the feed, up and down move between wallpapers and right moves
to **Set**. The focus outline shows only while the keyboard is used.
