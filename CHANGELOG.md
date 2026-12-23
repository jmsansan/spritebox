# Changelog

## Unreleased

- `spritebox paint`: art painted stroke by stroke on a PNG that keeps its strokes inside, and
  seen after every one: before and now, enlarged between rulers. Strokes made before are
  changed in place. `spritebox mcp` gives the same to an assistant, with the picture in
  the answer. `Painting`, `Painted`, `Mark`, `ViewOptions` and `view` in the library.
- Brushes for it: planks, bricks, tiles, plaster, cobble, grass, folds, books, stripes and
  ragged fringes, laid on the faces of things with depth; leaves and tufts; and lamps
  that light all of a scene.
- `examples/atelier/bookshop.png` and `nadia.png`, painted with it.
- `part NAME art`: pixels drawn by hand among the parts of a figure, that move by whole
  pixels; `stiff=` keeps a head the same in every frame, and `hem=` lets a coat hang.
  `shade=flat` for the arms and legs that go with them.
- Characters from eight sides: `sides=all`, or `s`, `e`, `n` and `w` for games seen from above,
  with `facing`, `side` and `away` drawings of an item. `view=`, `raise` and
  `behind` in motions.
- `import spritebox:villagers`: people drawn pixel by pixel, with their heads, clothes and
  things to eat and drink. Nine everyday actions in `spritebox:people`: `chat`, `bow`, `cheer`,
  `surprise`, `sigh`, `stretch`, `sleep`, `drink` and `eat`.
- `critique` notes `boil`: a head drawn a little differently in every frame.
- `examples/atelier/village.spritebox`: four villagers and their square.
- Motions from key to key: `turn`, `move` and `stretch` with `FRAME:VALUE[:WAY]`, `once`,
  `hold` for the time of a frame, and `use` for another sprite in some of them.
- `drag=` on a part: hair, capes and ribbons that come late and settle.
- `trail`: what a blade leaves in the air. `effect`: slashes, stabs, bursts, rings, dust,
  sparks and blasts, as animations.
- `fill(KEY)` and `fade(PERCENT)` modifiers, `Sprite::fill` and `Sprite::fade`.
- Characters that fight: weapons, ten actions, `sides=`, `trail=` and `spin`.
- An `iso` has up to 128 frames, and what happens `once` in it starts with its `during=`.
- `examples/atelier/duel.spritebox`, a practice fight.
- `character`: people from templates, in four directions, with their walk. `import
  spritebox:people` brings 6 bodies, 58 clothes, hats, hair styles, weapons and things to carry, and
  17 actions; `body`, `item` and `action` write others. `spritebox library` prints them.
- `spritebox import` and `import_image`: pixel art from a PNG as text, at its own size, with
  a palette in ramps, its sprites apart, or a sheet cut into animations.
- `spritebox compare`, `Reference` and `Document::compare`: how near art is to the look of a
  picture, and what sets them apart. `critique --reference` and `Document::critique_like`
  let pass what the picture does.
- `critique` notes characters whose silhouettes are `alike`, and leaves out what only a few
  frames of a motion do.
- Figures: `mirror=yes`, `keys=` for blocks of pixels, `RAMP@N` for a shade of a ramp, and
  in motions `turn` and `at=`.
- `iso` for games: `footprint=` and `tile=`, a canvas made to measure with `height=`, and
  `turns=`, which draws a thing from its four sides, with `left_back=`, `right_back=` and
  `only=`. `order=depth` sorts a scene by pixel, in whatever order it is written.
- `Document::placements`, `Placement` and `Facing`, and `atlas.iso` in the metadata: where
  each thing stands on the tiles, and which is behind which.
- `shadow` and `glow` over a rectangle, with `size=`.
- `render` draws a smaller preview when the sheet would pass the limits, instead of
  failing the export, unless `--scale`, `--lint` or `--preview` ask for it.
- `examples/atelier`: a catalogue of furniture, a flat made from it, four new characters
  and ten creatures. The characters replace those of the street.
- `figure`: sprites from shaded parts, with one light, plus pixels placed by hand.
- `spritebox live`: a page, for this computer only, with the art of a file as it
  changes. A click finds the lines that drew a pixel and leaves a note on them, and
  `spritebox notes` reads the notes, waits for them and answers them.
- `Document::parse_traced`, `Document::trace` and `Document::definition`: where each
  pixel comes from.
- `tube`, `blob` and `fin` parts, with scales, bellies, stripes and spots that follow
  their shape, inner edges and light sent back from around.
- `motion`: figures that bend, swing, drift and blink, drawn again for each frame.
- Walks: `swing` for several parts, `bend`, `feet=` and `mirror=`.
- `night` with lights, `slope`, and `to=` and `during=` for people who come and go.
- Animated `iso`, with `put`, `glow` and `edge=`; tilemaps in screens.
- `max_scene_work` is 256 Mi by default.
- `examples/atelier`: creatures, an animated room, an island and an interface.
- `rig`: hand-drawn pieces posed around their pivots, with poses between poses.
- `iso` and `isomap`: 2:1 isometric solids, drawn textures on their faces, and maps.
- `shade(n)` modifier: every key moved along its ramp.
- `spritebox look`, `sheet` (with Aseprite JSON) and `gif`; `Document::look`, `sheet`
  and `gif`.
- `spritebox critique` and `Document::critique`: form, contrast, light and motion.
- `spritebox guide` prints `docs/agents.md`, how an assistant should draw.
- `examples/quest`: a knight, monsters, an isometric village and its interface.

## 0.6.0

The limits found while drawing the concept art of the first game made with
spritebox (#55). `examples/first_game.spritebox` uses every addition, and
`examples/first_game_gallery.spritebox` draws the README's picture of each.

### Added

- Layers with their own palettes (#56): `layer NAME = CHAIN` may name a sprite in
  another palette, which colors that layer; layers are composited with the same
  source-over. `flip_*`, `rot*`, `offset`, `pad`, `size` and `shadow` keep working,
  and `outline`/`shadow` keys come from the sprite's declared palette. Themes recolor
  each layer by its palette. `Sprite::mixes_palettes` and `Sprite::layer_palettes`.
- `scale(n)` (#57): every pixel becomes an n × n block, n from 2 to 8, with no
  filtering; panel insets and metadata sizes are multiplied by n, and limits are
  checked before allocating. `Sprite::scale` and `scale_with`.
- `stroke=N` on surface `rect` and `ellipse` (#58): the filled shape minus the same
  shape shrunk by N, so a shape and its stroke meet exactly; keys inside the ring
  are kept. `SurfaceBuilder::stroke`.
- `place background NAME [layer=LAYER]` (#59) draws another background's flat image
  at camera 0,0, or one of its layers as it appears there, with crop and anchor.
  Forward references work, circles are errors naming the chain, nesting is bounded
  by `max_nesting`, and the placed background spends the placing one's budget.
  `SourceRef::Background { name, layer }`.
- `TILESET.TILE` wherever a chain starts (#60): derived sprites, layers, animation
  frames, screens, tiles and background placements. Unknown tilesets or tiles list
  what exists.
- Colors inside a text (#61): `{KEY}` switches to a palette key and `{}` returns to
  `color=`, with the glyph positions, kerning, wrapping and alignment of one color.
  `Font::sprite_runs` and `sprite_runs_with`.
- `render --background-scale N` (#62), 2 to 8, also writes every background PNG,
  flat, layer and themed, enlarged without filtering as `STEM@Nx.png`. Native files
  and metadata are unchanged.

### Changed

- **Breaking:** `SourceRef` has a new `Background` variant, so exhaustive matches
  on it need another arm. This is why the release is 0.6.0.
- **Breaking:** in a `text`, `{` starts a color switch. Write the word `U+007B` for
  a literal `{`.
- A sprite whose layers mix palettes cannot be swapped with `swap(...)` (a
  positioned error naming each layer's palette) or be a tile.
- Preserve Rust 1.85, safe Rust, zero production dependencies and in-memory WASM.
  Existing examples keep their atlas metadata, golden pixels and lint results.

## 0.5.0

### Added

- Finite backgrounds with ordered native layers, mixed-palette sprite/surface/map
  sources, crop, anchors and native clipping. Backgrounds and surfaces remain
  outside sprite atlases (#42).
- Exact rational camera parallax with mathematical floor and Euclidean repetition,
  including negative origins/cameras and transparent repeat margins (#43).
- Immutable palette-key surfaces, typed builders, and aliased rectangle, line,
  polygon and ellipse painting with documented coverage/overwrite rules (#44).
- Banded and Bayer-dithered gradients that select authored keys without RGB
  interpolation; all geometry remains stable across themes and alpha changes (#45).
- Reusable wrapped-noise profiles and a specified FNV-1a/SplitMix64 named seed
  contract, with pinned seed, height and placement vectors (#46).
- Exact-count/density weighted sprite scatter with raw-key masks, profile
  baselines, wrapped spacing and finite attempt/work budgets (#47).
- Flat/native layer PNG export, stable ordinal filenames and optional version-1
  background metadata for exact integer-alpha reconstruction, including themes (#48).
- CLI `--background`, `--camera`, `--background-mode`, bounded camera-aware
  thumbnails and positioned `background_clipped` lint (#49).
- Complete harbor/day/night and static Night Shift examples, background reference
  documentation, exact output fixtures and cross-feature compatibility tests (#50).

### Changed

- Add `Limits::{max_scene_commands,max_scene_pixels,max_scene_work,max_scatter_attempts}`;
  scene work/storage is shared through generators, transformed sources, layers,
  themes and CLI preview/export. Temporary buffers and platform byte limits are checked.
- `ExportOptions` and `PreviewOptions` add background options; `ThemeExport` adds
  background images. Use `..Default::default()` in option struct literals.
- `Export::file_names` supports complete collision/file-count preflight without
  encoding images. Legacy documents retain existing metadata and golden pixels.
- Preserve Rust 1.85, safe Rust, zero production dependencies and in-memory WASM.

## 0.4.1

### Changed

- Clarify the package description around text-based pixel art and 2D game asset
  generation, including the Rust library, CLI and supported export formats.
- Use the five crates.io keywords for pixel art, sprites, game development,
  tilemaps and procedural generation.
- Expand the README introduction with concrete uses for sprites, tilesets,
  textures, UI assets and pixel fonts. Rendering and public APIs are unchanged.

## 0.4.0

UI building blocks, composed and previewed at their real pixel sizes.

### Added

- Resizable nine-slice and three-slice panels (#27): `:size(WxH)` stretches with
  nearest-neighbour sampling; `:size(WxH,tile)` repeats edges and centres. Corners
  and insets survive resizing and transforms. `Fill`, `Sprite::resize` and
  `resize_with` are public.
- Palette-key text sprites (#28): `text NAME font=FONT color=KEY`, optional width,
  alignment and line height, literal leading spaces and Unicode glyph escapes.
  Fonts accept kerning pairs; rendering and optional TrueType format-0 `kern`
  export share them. `TextOptions`, `Align`, `KernPair` and font sprite APIs are public.
- Hard and long silhouette shadows (#29), including translucent palette colors,
  canvas growth and adjusted panel insets. `Shadow` and sprite shadow APIs are public.
- Widget states (#30): `normal` is mandatory and first; state sprites use dotted
  names, matching dimensions and panel insets, and `atlas.states` metadata.
- Fixed-grid icon sets (#31), with hard outline/margin validation, named preview
  strips, set lint, and `atlas.icon_sets` metadata.
- Named palette themes (#32), `Document::with_theme`, all-theme atlas/tileset
  export, and shared region metadata. Palette-key deduplication keeps the atlas
  layout stable when theme colors or alpha change.
- Fixed-position screens (#33), independent of the atlas, sprite-chain placement,
  clipped integer source-over rendering, 1x/2x/3x previews, and CLI `--screen` PNGs.
- Screen lint: `screen_bounds`, `off_grid`, optional `screen_overlap`, and text
  `low_contrast` against its composed backing. Theme selection works with lint.
- `examples/ui.spritebox` and `docs/ui-preview.png`: title/pause screens, button and
  checkbox states, six icons, and light/dark colors.
- Independent ab_glyph and FreeType checks of exported kerning in CI.

### Changed

- `Limits` adds `max_kerning_pairs`, `max_screen_items` and `max_export_files`;
  themed image exports share an aggregate pixel budget, checked before tile image
  construction. Screen storage joins the document's aggregate pixel budget.
- Growing modifier chains check layer and pixel bounds before allocation.
- Image allocation checks also enforce the platform's addressable byte limit.
- `LintOptions` adds `screen_overlap` and `min_text_contrast`; struct literals
  should use `..LintOptions::default()` when keeping default thresholds.
- JSON format version remains 1: new optional metadata members are additive.
- Existing fonts without kerning and documents without UI features retain their
  previous rendering, preview and metadata fixtures.

## 0.3.0

Lint: sixteen checks for the signs of careless pixel art, each with its line and
column, marked on previews and explained in the README's "Pixel-art rules"; palette
ramps made with hue shifting; groups; and the Night Shift example.

### Added

- Lint (#21): `Document::lint` and `spritebox lint` report art that is valid but
  strays from pixel-art practice. A `Lint` holds `Warning` values with a stable
  `LintCode`, the position of the pixel's character in its row, the sprite and its
  pixels, and the count of each code. The first checks are `orphan_pixel` and
  `unused_key`. `lint=allow(CODE,...)` on any definition and `lint allow CODE...` in
  a file allow codes on purpose; `--strict` and `--deny` make warnings fail.
  `Limits::max_warnings` bounds the warnings kept, not the counts.
- Lint checks for line work (#22): `jaggy` (uneven steps along a silhouette),
  `double_outline` (outlines two pixels thick at L corners) and `stray_alpha` (lone
  translucent pixels left from smoothing).
- Lint checks for shading and scale (#23): `pillow_shading`, `banding`, `mixel`
  (sprites drawn at 2×–4× among 1× art) and `too_many_colors`, with their
  thresholds in `LintOptions`. Lightness is OKLab's, in fixed point.
- Palette ramps (#24): `ramp NAME KEYS` names a material's keys, dark to light, and
  `ramp NAME KEYS base=#rrggbb shift=DEGREES` makes their colors around a base,
  with hue shifting, deterministically. `Palette::ramps` and `Ramp` are public.
- Lint checks for palettes (#24): `near_duplicate_color`, `flat_ramp` and
  `low_contrast`, with their thresholds in `LintOptions`.
- Groups (#25): `group NAME SPRITE...` names sprites that belong together.
  `Document::groups` and `Group` are public, and the metadata has `groups`.
- Lint checks for sets (#25): `inconsistent_size`, `inconsistent_outline`,
  `inconsistent_palette` and `inconsistent_scale`, across an animation's frames, a
  group's sprites and a tileset's tiles.
- Lint marks on previews (#26): `render --lint` and `PreviewOptions::lint` frame
  each pixel a warning is about, and each sprite a warning is about as a whole, with
  a legend. `examples/lint.spritebox` breaks every rule once, next to the art
  corrected, and the README's "Pixel-art rules" explains each.
- The command-line tool's JSON diagnostics have a `severity`, `error` or `warning`.
- The Night Shift example (#38): an original rainy-city scene in
  `examples/night_shift/`, whose animated preview opens the README.

### Changed

- `PreviewOptions` has a `lint` field: code that builds it field by field adds
  `..PreviewOptions::default()`.
- The metadata has a `groups` member, after `animations`; readers of version 1 that
  ignore unknown members are unaffected.
- The showcase example's `dusk` palette no longer overrides keys its sprite does not
  use, which lint reported.

## 0.2.0

Procedural textures, the last step of the initial plan, and a fix for Windows.

### Added

- Procedural textures: `texture NAME WxH seed=N` with `noise` (seeded value noise
  that wraps, in octaves), a `ramp` of palette keys and ordered `dither`ing. A
  texture is a sprite, so it serves as a layer, a tile, a terrain's piece or a frame.
  `Noise`, `Dither` and `bayer` are public.

### Fixed

- On Windows, the command-line tool printed imported files' paths with mixed
  separators.

## 0.1.0

First release: the art of a 2D game as plain text, from palettes to TrueType fonts,
with the metadata that Diamon's sprites, animations, tilemaps and panels read.

### Added

- The text format's palettes, with `from=` copies, and sprites as grids of keys.
- Diagnostics with a line, a column and a stable `ErrorCode`; `check` returns every
  error in a file at once.
- `import NAME`: definitions of other files, loaded through a caller's loader
  (`Document::parse_with_loader`, `check_with_loader`); the command-line tool reads
  them from disk. Errors in imported files name the file.
- Builds for `wasm32-unknown-unknown`; nothing on the path from text to output
  touches the file system.
- `Limits` on text, definitions, palettes, sprite and image sizes, and nesting.
- `Image`: RGBA8 pixels, sRGB-encoded, not premultiplied, top row first.
- `png`: a deterministic encoder that writes indexed PNG for pixel art, and a
  decoder for every standard PNG, with the crate's own DEFLATE, zlib, CRC-32 and
  Adler-32.
- Layers: rows of keys, or other sprites through modifier chains, composited in
  order.
- Derived sprites and modifier chains: `flip_x`, `flip_y`, `rot90`, `rot180`,
  `rot270`, `offset(dx,dy)`, `pad(n)`, `swap(palette)` and `outline(key)`, also as
  methods of `Sprite`.
- Animations: frames of sprites or chains with ticks, looping or once. A frame's
  trailing flips are flags of the frame, not flipped pixels.
- Panels: `slice=` marks a sprite as a nine-slice panel; its borders follow flips,
  rotations and padding, and appear in the metadata.
- Tileset textures with the atlas's padding and extrusion.
- Tilesets of plain tiles and autotiled terrains: 16 variants from 4 pieces, or 47
  from 5, assembled by quarters from each tile's neighbours.
- Tilemaps: a legend of keys for tiles, terrains, fixed variants and `empty`, a map
  of keys, autotiling with `outside=same|empty`, and solid tiles.
- `Document::export`: the atlas, a texture for each tileset, the tilemaps, and their
  metadata in one JSON file.
- `covers=ascii,latin1,spanish` on a font: `check` reports the glyphs it lacks. The
  example font covers printable ASCII and Spanish.
- Pixel fonts: glyph grids with an advance, a baseline and a line height; text drawn
  with them; and TrueType export whose outlines are the pixels as squares, merged
  where they share an edge, with the em at the glyph height.
- A metadata reference in the README: every field, with its units and origin.
- Atlases: sprites and frame sprites packed into one texture with padding,
  extruded by default, within a largest side of 2048 by default, identical sprites shared, with each sprite's rectangle and
  each animation's frames as Rust structs and as JSON written by the crate.
- Preview sheets of a document's sprites and animations, labelled in a built-in
  pixel font.
- The `spritebox` command: `check`; `render`, which writes the atlas, the tileset
  textures, the fonts, their metadata and the preview sheet; and `font`, which
  writes one font as TrueType; JSON diagnostics and stable exit statuses.
