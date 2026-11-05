> **Retired.** Nothing here is shipped any more: the launcher icons are original artwork in `assets/mi_icons/`
> (see `docs/MI_RENAME.md`). These files are CC BY-SA 3.0 adaptations of third-party module artwork; if they ever go
> back into a build, this attribution and the share-alike condition below come with them. The tools are in `tools/`
> beside this file (their paths were written for `assets/mi_symbols/`).

# Module symbols: attribution and licence

## The module logo tiles (`logo/`), the symbols the apps use

Each Mutable Instruments module has its own square symbol (the "logo" tile on
the first page of its quickstart and on its documentation page). These are
the pictures the launcher uses for the MI apps (manifest `icon`).
They are NOT on the panel artwork (that is why the earlier extraction found
none for Plaits, Warps, Peaks, Streams, Stages, Veils, ...).

- Source repository: https://github.com/pichenettes/mutable-instruments-documentation
  (author Emilie Gillet; README: "License: cc-by-sa-3.0", i.e. CC BY-SA 3.0,
  https://creativecommons.org/licenses/by-sa/3.0/). Not vendored; the sources below are
  fetched by URL.
- Vector tiles (24 of 27 modules): page 1 of
  `https://raw.githubusercontent.com/pichenettes/mutable-instruments-documentation/main/docs/modules/<dir>/downloads/<name>_quickstart.pdf`
  (`<dir>/<name>`: beads, blades, blinds, branches, clouds, ears, elements, frames, grids, kinks,
  links, marbles, plaits, rings, ripples_2020/ripples, ripples_original/ripples1, shades_2020/shades,
  shades_original/shades1, shelves, stages, streams, tides_2018/tides, tides_original/tides1,
  veils_2020/veils, veils_original/veils1, warps, yarns). The tile is a real vector in the PDF (coloured
  paths); `tools/extract_mi_logos.py --pdfs DIR` keeps only those paths (the Mutable
  Instruments wordmark and portrait, the title and the panel drawing on the same page are
  dropped) and writes `logo/<dir>.svg` with `fill="currentColor"`, tight viewBox, paths
  otherwise unchanged. Files: `logo/*.svg`.
- Traced tiles (3 modules): braids, edges, peaks. Their quickstart PDFs are older (the page is one big
  raster, no vector tile), and no other vector source exists (the docs repo has no SVG at all, the
  hardware repo has no tile). Source: the 80 x 80 px
  `https://raw.githubusercontent.com/pichenettes/mutable-instruments-documentation/main/docs/modules/<module>/images/logo.png`
  (kept in `logo/raster_src/`). `tools/trace_mi_logo_png.py` upscales its alpha channel 8x and traces
  it with potrace into `logo/braids.svg`, `logo/edges.svg`, `logo/peaks.svg`. These are
  traces of the real artwork, slightly softer at the corners than a true vector (check: the same
  trace of the Plaits PNG matches the true Plaits vector on 97 % of the pixels,
  `logo/_check_plaits_traced.svg`, not used). If a real vector of these three ever
  surfaces, replace the files and re-run `tools/rasterize_mi_symbols.py`.
- `logo/png/<name>.png` (360 px, detail panel) and `logo/png/<name>_s.png` (64 px, list rows: the
  ink is eroded a little so the thin carved gaps stay open at 30 px) are made by
  `tools/rasterize_mi_symbols.py`. Same artwork, only stroke weight differs.
- Adapted: symbol isolated, recoloured to one colour (tinted by the launcher), optionally
  eroded for the small variant. Licence of these files: CC BY-SA 3.0 (share-alike as below).
- Apps: beads, braids, clouds, elements, marbles, rings, tides (`tides_original`; `tides_2018` is
  the same zigzag), plaits, warps, peaks, streams, stages. Tiles with no app here: blades, blinds,
  branches, ears, edges, frames, grids, kinks, links, ripples, shades, shelves, veils, yarns
  (extracted anyway, so the app list can grow).
- Not found as vector anywhere: braids, edges, peaks (traced, see above). Every module has a symbol.
- Unclear / for the owner to decide: the documentation repo is CC BY-SA 3.0 as a whole, but the
  tiles are also trademark-style brand marks of a product line; see Trademark below. The tile PDFs
  also sit beside the "Mutable Instruments" wordmark and portrait, which are NOT used here.

## The older panel ornaments (this directory, `*.svg`)

These were the first attempt (ornaments cut from the open-hardware panel artwork). They are no
longer assigned to any app; the files and `contact_sheet.png` are kept for reference.

The SVGs in this directory are the ornamental module symbols (paisleys,
mandalas, the Edges ghost) taken from the open-hardware panel artwork of the
Mutable Instruments Eurorack modules, one file per module, for use as app
icons.

## Source

- Repository: https://github.com/pichenettes/eurorack (vendored in this repo
  at `vendor/eurorack/`)
- Author: Emilie Gillet (Mutable Instruments)
- Files: `vendor/eurorack/<module>/hardware_design/panel/<panel>.ai`
  (Illustrator files, PDF compatible; see the table below for the exact file
  used per symbol)
- Licence of the hardware files: Creative Commons Attribution-ShareAlike 3.0
  (CC BY-SA 3.0), https://creativecommons.org/licenses/by-sa/3.0/
  (as stated in `vendor/eurorack/README.md`: "Hardware: cc-by-sa-3.0")
- Adapted: symbol extracted from the panel artwork. Only the pale-grey
  ornament shapes were kept. Everything else (knobs, jacks, labels, text, the
  border strip, colours) was removed; the result is a single outline-only path
  group with `fill="currentColor"`, re-framed to a tight viewBox. No other
  change was made to the shapes. Reproduce with
  `python3 tools/extract_mi_symbols.py --sheet`.

Each SVG also carries a short credit comment (author, licence, source repo,
"adapted") that does not contain the name of the original brand.

## Share-alike

These SVGs are adaptations of CC BY-SA 3.0 material, so they are themselves
licensed under CC BY-SA 3.0 (or a later compatible licence, per the licence
terms). If a derivative of these files is distributed (for example the
Portamax firmware image or a release bundle that includes `assets/mi_symbols/`,
or a recoloured/edited copy of a symbol), that derivative must keep this
attribution, state the changes, and be offered under CC BY-SA 3.0 too. This does
not by itself relicense the Rust/Slint code that merely loads the files as
images, but the owner should confirm that reading with the licence text
before shipping, especially if the symbols are compiled into the binary with
`@image-url` or `include_bytes!`. Keep the symbols in this directory and keep
this file next to them.

## Trademark

"Mutable Instruments" is a registered trademark. The upstream README says the
name must not be used on any derivative work made from these files. This
directory and the SVGs avoid the name in the artwork and metadata (the credit
is to the author by personal name). The module names themselves (Clouds,
Rings, Plaits, ...) are also the upstream product names; the upstream README
recommends not keeping them for derivative works. The Portamax apps are
currently named after the modules. That is a decision for the owner, who
may rename the apps or keep the names, and who must make sure the UI,
store listing and docs never present the apps or these symbols as
"Mutable Instruments" products.

## Naming table

One file per module, named `<module>.svg`. `_x` files are optional alternates
from the same panel. "Panel" is the file under
`vendor/eurorack/<module>/hardware_design/panel/`.

| Module | File | Panel | What it is |
|---|---|---|---|
| beads | `beads.svg` (+ `beads_b.svg`) | `beads.ai` | spiky wreath (TIME); the PITCH wreath is `_b` |
| blades | `blades.svg` | `blades.ai` | tall paisley (the panel holds a mirrored pair) |
| blinds | none | | no module-specific artwork |
| braids | `braids.svg` (+ `braids_b.svg`) | `braids.ai` | paisley; the second paisley is `_b` |
| branches | none | | no module-specific artwork |
| clouds | `clouds.svg` | `clouds.ai` | centre mandala (SIZE), clipped to a circle |
| edges | `edges.svg` | `edges.ai` | pixel ghost (solid shape) |
| elements | `elements.svg` (+ `elements_flow.svg`) | `elements.ai` | centre medallion; the FLOW wreath is `_flow` |
| frames | `frames.svg` | `frames.ai` | looped paisley |
| grids | `grids.svg` | `grids.ai` | tall paisley with ring (the knob hole is part of the art) |
| kinks | none | | no module-specific artwork |
| links | none | | no module-specific artwork |
| marbles | `marbles.svg` (+ `marbles_l.svg`, `marbles_r.svg`) | `marbles_v70.ai` | centre figure-eight (deja vu); left/right star wreaths are `_l`/`_r` |
| peaks | none | | only a braided-rope divider |
| plaits | none | | no module-specific artwork |
| rings | `rings.svg` (+ `rings_l.svg`) | `rings.ai` | STRUCTURE wreath; the FREQUENCY wreath is `_l` |
| ripples | `ripples.svg` | `ripples.ai` | paisley (`ripples2.ai` has the same motif, not used) |
| shades | none | | no module-specific artwork |
| shelves | none | | no module-specific artwork |
| stages | none | | no module-specific artwork |
| streams | none | | no module-specific artwork |
| tides | `tides.svg` | `tides.ai` | paisley (`sheep.ai` is a different module with the same motif) |
| tides2 | none | | only small functional icons |
| veils | none | | no module-specific artwork |
| warps | none | | only the ring of algorithm icons |
| yarns | none | | only a raster logo in `scale_editor/static`, not vector, not used |

`contact_sheet.png` shows every module (empty boxes for those with no symbol),
and the alternates at the end.
