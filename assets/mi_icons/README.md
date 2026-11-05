# Launcher icons of the module apps

Original artwork made for this project: 24 one-colour icons drawn as geometry (circles, lines, arcs, polygons) by
`tools/make_mi_icons.py`. Not traced from, extracted from or derived from any third-party logo or panel artwork, so
there is no third-party attribution to carry; the licence is that of the rest of the repository.

* `<id>.svg`: the drawing (48 x 48, `currentColor`, one stroke weight, one frame per launcher category).
* `png/<id>.png` (360 px) and `png/<id>_s.png` (64 px): white on transparent, made by `tools/rasterize_mi_icons.py`,
  which is where the launcher looks (`AppManifest::icon_file`).
* `contact_sheet.png`: every icon at 150 px and 30 px, labelled.

Names, grouping and the reasons: `docs/MI_RENAME.md`. Redraw: edit `tools/make_mi_icons.py`, then
`python3 tools/make_mi_icons.py && python3 tools/rasterize_mi_icons.py --sheet`.
