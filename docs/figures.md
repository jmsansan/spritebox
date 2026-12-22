# Figures, rigs and isometric art

All of these make ordinary sprites, which take modifiers, go in animations, screens
and atlases, and are drawn with one palette. Lengths may have up to two decimals,
except the ends of a `line`, which are whole pixels.
Pixel `(x, y)` covers `x..x+1`, so the middle of a 32-pixel canvas is `16`.

Which to use: draw **rows of keys** for faces, icons and anything whose outline
matters. Use a **rig** to animate what is drawn. Use a **figure** for round volumes,
squash and stretch, and textures made of rectangles; use **iso** for buildings.

## Rigs

```text
rig knight 72x56 outline=k
  piece leg   k_thigh pivot=2.5,0.5 at=32.5,38.5 edge=k
  piece foot  k_shin  pivot=2.5,0.5 at=32.5,43.5 on=leg
  piece torso k_torso pivot=5.5,11  at=34.5,39   edge=k
  pose stand
  pose step from=stand
    all move=0,1
    leg turn=-30
    foot turn=10
  pose half from=stand to=step at=50

animation walk
  knight.stand 6
  knight.half 6
```

- **`piece NAME SPRITE pivot=X,Y at=X,Y`**, the farthest first. `pivot` is in the
  piece's own pixels; `at` is where the pivot rests on the canvas.
- **`on=PIECE`**: carried by it when it moves or turns. `at` is still on the canvas.
- **`edge=K`** draws `K` around the piece where it covers others. The rig's
  `outline=K` goes around the whole. Draw pieces without an outline of their own.
- **`hide=yes`**: shown only in poses that say `hide=no`.
- **`pose NAME [from=POSE [to=POSE at=PERCENT]]`** starts from the rest, a pose, or a
  mix of two. Its lines set `move=X,Y`, `turn=DEGREES` (clockwise),
  `use=SPRITE [pivot=X,Y]` and `hide=yes|no` of a piece; `all move=X,Y` moves the rig.
- A piece's `at` is its place at rest, before anything turns. A carried piece turns with
  its carrier, and turns add up along the chain: a foot on a shin on a thigh is level
  when its `turn=` cancels both. `on=` may
  name a piece written further down.
- Pieces under about 6 pixels wide break up when they turn. Draw such legs whole, one
  sprite for each step, and swap them with `use=`.
- Pose `P` of rig `R` is the sprite `R.P`.

- **`feet=PIECE,... ground=Y`** on the rig keeps the lowest of those pieces standing on
  row `Y` in every pose, so that feet do not float or sink. `all move=0,-8` then lifts
  the rig off the ground, for a jump.

Turned pieces are enlarged with Scale2x before they are sampled, so they keep their
colors and their lines; quarter turns and moves are exact.

## Figures

```text
figure potion 16x20 light=top-left outline=k
  part flask  ellipse at=8,13 r=6 ramp=glass
  part liquid rect at=0,12 size=16x8 ramp=violet in=flask
  part arm    capsule from=9,19 to=8,24 r=2.6,2.2 ramp=steel mirror=16
  part roof   polygon 2,20 10,5 30,5 38,20 ramp=red bevel=3
  part strap  line from=3,4 to=9,8 key=m
  pixels glint at=5,10
    .w
    w.
```

- A part has `ramp=NAME`, shaded by the light, or `key=K`, flat. A transparent key
  cuts away what is below.
- `tone=N` shifts its shading; `in=PART` paints only where that part shows;
  `mirror=X` repeats it across the vertical line at `X`; `shadow=no` casts nothing on
  the parts below; `outline=` is `auto` (the darkest shade of each part), `none` or a
  key, for the figure or a part.
- `light=` is `top-left`, `top`, `top-right`, `left`, `right` or `front`.
  `outline=none` on every part leaves the figure without any outline: the figure's own
  `outline=` is only what its parts use when they do not say.
- `pixels` go on top of every part; their transparent keys show what is below. They get
  no outline, and take no `in=`: draw the outline of what sticks out in their rows.

## Isometric solids

`x` runs down to the right, `y` down to the left, `z` up; `origin` is where `0,0,0`
is drawn. One texel of a texture is about one pixel, and columns stay whole. The
right faces are drawn a shade darker, along the palette's ramps.

```text
iso cottage 72x72 origin=36,38 outline=k
  shadow ground at=16,16,0 r=20
  box walls at=3,3,0 size=26x26x17 top=plaster left=wall_door right=wall_window
  roof top at=0,0,16 size=32x32x19 ridge=x slope=shingles end=plaster
  column chimney at=22,8,24 r=3,2.5 height=12 ramp=steel
  ball bush at=2,30,0 r=5 ramp=leaf
  sprite sign sign_sprite at=30,16,0
```

Written order is drawing order: the far and the low first. `box` and `roof` take
`ramp=NAME` for all faces, or a sprite for each (`top left right`, `slope end`).
`ridge=` is `x`, `y` or `point`. A `column` of `r=8,0` is a cone.

```text
isomap village tile=32x16
  legend
    g grass@0,10
    H grass@0,10 cottage@0,1
    . empty
  map
    gggg
    ggHg
```

Each sprite of a cell stands with the middle of its bottom edge on the tile's near
corner, shifted by `@DX,DY`. A building of 2×2 tiles goes on its nearest cell.

## Looking, sheets and GIFs

`spritebox look` draws sprites at 1× and enlarged on dark, on light, as a silhouette
and in greys. `spritebox sheet` writes equal cells, one animation a row, with flips
applied, and JSON in Aseprite's array format beside it. `spritebox gif` writes one
animation; colors past 255 are an error.
