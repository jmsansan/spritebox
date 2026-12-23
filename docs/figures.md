# Figures, rigs and isometric art

All of these make ordinary sprites, which take modifiers, go in animations, screens
and atlases, and are drawn with one palette. Lengths may have up to two decimals,
except the ends of a `line`, which are whole pixels.
Pixel `(x, y)` covers `x..x+1`, so the middle of a 32-pixel canvas is `16`.

Which to use: a **figure** for creatures, characters, plants and props from about 24
pixels up, with a **motion** to move it, and rows of keys on top for the face; a
**character** for people, from a body and clothes. Draw
**rows of keys** for icons, tiles, letters and anything smaller. Use a **rig** to pose
what is drawn in rows, and **iso** for rooms, furniture and buildings.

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
  `keys=i:blue@1` draws their `i` with another key.
- Wherever a key goes, **`RAMP@N`** is a shade of a ramp: `@0` the darkest, `@-1` the
  lightest.
- **`mirror=yes`** on the figure draws it the other way round, under the same light.

### Bodies, webs and skins

```text
figure koi 76x52 palette=atelier
  part tail   fin  14,24 15,28 tips=5,8/1,16/7,25/1,34 ramp=pearl rays=7 notch=2
  part body   blob 69,27 54,15 28,17 13,27 29,35 58,36 ramp=pearl scales=4 rim=1 edge=auto
  part patch  blob 20,20 34,15 28,26 ramp=red scales=4 in=body
  part tongue tube 67,31,0.7 70,35,0.7 69,40,0.5 ramp=gold
```

- **`tube X,Y,R X,Y,R ...`**: a body along a smooth curve, with its radius at each
  point: tails, necks, arms, tentacles, horns. Write it from left to right, so that its
  underside is below.
- **`blob X,Y X,Y ...`**: a smooth closed curve, puffed up: heads, bodies, leaves, hair.
- **`fin X,Y ... tips=X,Y/X,Y/...`**: a web from its base to its tips, with `rays=N`
  across it and `notch=N` pixels cut between them: fins, wings, crests, skirts, fir trees.
- **`edge=auto|KEY`** draws the part's dark line over what is behind it. **`rim=1`**
  lights its dark side again, as light sent back from around.
- Skins follow the shape: **`scales=SIZE`**; **`belly=RAMP,FROM[,RIBS]`**, another ramp
  below `FROM`, -1 to 1 across the part; **`stripes=RAMP,EVERY,WIDE[,LEAN]`**;
  **`spots=RAMP,SIZE,PERCENT[,SEED]`**.
- **`hide=yes`** on a part or a block of pixels: seen only when a motion shows it.

### Drawn parts

Shapes are quick, and look it: round. Draw by hand what people look at, a head or a coat,
and let it move with the rest:

```text
figure clerk 24x32 palette=atelier outline=0
  part leg_b tube 14,22,2 14,29,1.8 ramp=blue shade=flat
  part leg tube 9,22,2 9,29,1.8 ramp=blue shade=flat edge=auto
  part head art at=7,8 stiff=11,20 keys=o:skin@0,b:skin@-2,c:skin@-1,h:umber@1,H:umber@3
    ..hhhh..
    .hHHhhh.
    hHhhhhhh
    hhccchch
    hbc0cc0b
    .bccccb.
    ..obbo..
```

- **`part NAME art at=X,Y`** has rows of keys under it, all as long, and is drawn in its
  place among the parts, where `pixels` go over them all. `keys=`, `in=`, `edge=`,
  `mirror=`, `drag=` and `hide=` are as in the others; it has the outline you draw.
- It goes by whole pixels. When it leans, each row goes as far as it should; turned by
  more than about 30 degrees, or stretched, its pixels are drawn again.
- **`stiff=X,Y`** keeps it upright and whole, going as that point does: the same head in every
  frame. **`hem=Y`** hangs what is below that height from there, as a coat does from the hips.
- **`shade=flat`** on another part gives it the middle shade of its ramp, with a band of light
  on one side and of shadow on the other: arms and legs that go with drawn clothes.

### Motions

```text
motion koi_swim koi frames=8 ticks=6 rise=4,80,60
  swing tail 10 40
  move bubbles 0,-3
  show shut 6
```

The figure is bent and drawn again for each frame, so its pixels stay clean. This makes
the sprites `koi_swim.1` to `koi_swim.8` and a looping animation `koi_swim`.

- **`rise=FAR,LENGTH,HELD`**: points go up and down as a wave `LENGTH` pixels long, by up
  to `FAR`, more the farther they are from the column `HELD`. **`sway=`** is the same,
  sideways, from a row. **`bob=FAR`** moves it all up and down.
- **`swing PART DEGREES [LATER]`** turns a part each way around where it is held: the
  thick end of a tube, the base of a fin. `LATER` is a delay, in degrees of the cycle.
- **`swing A,B,C DEGREES`** turns several parts together around where the first is held:
  a whole leg. **`bend B,C DEGREES [LATER]`** turns only one way, as a knee does; written
  after the swing that carries it, it follows it.
- **`feet=A,B`** keeps the lowest of those parts on the ground, so that the body rises and
  falls over its steps. **`mirror=yes`** walks the other way under the same light: a
  front and a back make four directions.
- **`turn PART DEGREES`** keeps a part turned, in every frame: a pose. **`at=X,Y`** on
  `swing`, `bend` or `turn` says where it is held.
- **`bob=FAR,TIMES`** bobs more than once in a cycle.
- **`view=front|back|side`** on the motion: from the front or from behind, `swing`, `bend`
  and `turn` go to and fro, nearer and farther. **`raise PART DEGREES`** turns to a side instead,
  as arms do in the air, and is the one that goes to and fro from the `side`.
- **`behind PARTS OTHER [FROM-TO]`** draws those parts before the other, in those frames: a
  hand that goes behind the body. In an action it is for what is seen from behind, where a hand
  in front of the body is out of sight: `behind near_forearm torso 2-12`.
- **`move PART X,Y [LATER]`** drifts a part or a block of pixels.
- **`show PART FROM-TO`** and **`hide PART FROM-TO`**, by frame: blinks.

### Poses from key to key

Waves are for swimming and breathing. A blow, a jump or a fall goes from pose to pose, each
at its frame:

```text
figure guard 72x60 palette=atelier
  part cape blob 25,30 31,30 28,50 15,52 ramp=red drag=4
  part body capsule from=30,34 to=30,50 r=5,6 ramp=blue
  part head ellipse at=30,26 r=6 ramp=skin
  part arm capsule from=31,36 to=38,40 r=2.4,2 ramp=blue
  part blade polygon 37,41 39,38 56,26 57,29 ramp=pearl

motion guard_cut guard once frames=10 ticks=2
  turn body,head,arm,blade,cape 1:0 4:-10 6:14:hit 10:0 at=30,52
  turn arm,blade 1:0 4:-80 6:60:hit 10:0 at=31,36
  stretch all 1:1,1 4:0.95,1.06 6:1.08,0.92:hit 10:1,1
  hold 4 5
  hold 6 6
  trail blade 5-7 ramp=pearl at=31,36
```

- **`turn PARTS FRAME:DEGREES[:WAY] ...`**, **`move PARTS FRAME:X,Y[:WAY] ...`** and
  **`stretch all FRAME:WIDE,TALL[:WAY] ...`**. Before the first key and after the last, the
  value stays. `all` is the whole figure; `stretch`, 0.1 to 8 times, keeps it on the ground.
- **The way** says how a value gets to that key: `ease`, slow at both ends, when it does not
  say; `hit`, late and all at once: a blow; `settle`, at once and then slower: what comes
  after; `over`, past it and back; `even`, at one speed; `hold`, still until then.
- **`once`** after the figure's name: the animation ends. Without it, end each line where it
  began, or the loop jumps.
- **`hold FROM-TO TICKS`** gives those frames their own time. Hold the pose before a blow,
  and the blow itself.
- **`use FROM-TO SPRITE`** shows another sprite in those frames.
- **`drag=LAG[,FALL]`** on a part of the figure: its loose end comes up to `LAG` frames late,
  16 at most, swings past and settles: capes, hair, ribbons, tails. `FALL`, 0 to 1, is how
  much it hangs as it was drawn, whatever carries it. A tube or a fin is held where it
  begins, a blob at its top. What is `in=` it goes with it.
- **`trail PARTS FROM-TO ramp=NAME [rim=KEY] [outline=KEY] [fade=3] [at=X,Y]`**: what the far
  end of the parts leaves in the air, below the figure, and frays for `fade` frames more.
  `at=` is the point it turns around, when it is not where the part is held.

## Effects

```text
effect blow 72x60 palette=atelier frames=8 ticks=2
  slash arc at=36,34 r=30,18 from=160 to=380 wide=10 ramp=pearl during=1-6
  burst star at=48,30 r=14 rays=6 long=26 turn=-35 ramp=gold
  sparks bits at=48,30 r=28 count=9 fall=12 ramp=gold outline=none seed=3
```

This makes the sprites `blow.1` to `blow.8` and an animation that ends, unless the header
says `loop` after the size. Each line is born, grows and frays in its frames, `during=A-B`,
or in all of them.

- **`slash`** `r=RX,RY from= to= wide= rim=KEY`: a crescent, from one angle to the other:
  0 is right and 90 down; past 360 goes on round. **`stab`** `long= wide= turn=`: a thrust.
- **`burst`** `r= rays= turn= long=`: a star where a blow lands; `long=` stretches a pair of
  its rays along `turn=`. **`ring`** `r=RX,RY wide=`: a wave that opens; half as tall as wide,
  it lies on isometric ground.
- **`dust`** `r=RX,RY count= size= rise=`, **`sparks`** `r= count= size= turn= spread= fall=`
  and **`blast`** `r= count=`: puffs along the ground, bits that fly and fall, and a ball of
  fire that turns to smoke.
- Every line takes `ramp=`, and `at=` (the middle), `outline=` and `seed=`.
- What is hit flashes with `:fill(KEY)`; what goes away does with `:fade(PERCENT)`.
- An effect has no form to judge: `critique` leaves it out.

## Characters

A person from a template: a body, what it wears, and what it does. The bodies, clothes
and actions come with spritebox.

```text
import palette.spritebox
import spritebox:people

character pip child palette=atelier outline=0 skin=skin hair=honey line=0 glint=1 iris=c legs=wood shoes=red cloth=aqua trim=red
  wear shirt
  wear shorts
  wear shoes
  wear face
  wear hair_tousled
  wear beanie main=red pom=gold
```

This makes the sprites `pip.se`, `pip.sw`, `pip.nw` and `pip.ne`, lit from one side
whichever way it faces, and the animations `pip.walk.se` to `pip.idle.ne`.

- **Bodies:** `adult`, `child`, `tall`, `strong`, `round` and `elder`. They differ in
  height, width, stance and step; clothes and actions are fitted to each.
- **`wear ITEM`**, one a line. Things of one layer are drawn in the order they are worn.
  `spritebox library people` prints every item, with the colors each takes.
- **Colors** are names that the character gives a ramp or a key: `skin=`, `hair=`,
  `cloth=`, `trim=`, `legs=`, `shoes=`, `leather=`, `tie=`; `line=`, `glint=` and `iris=`
  are keys, for the face. An item may take its own: `wear beanie main=red`. An error says
  which one is missing.
- **`actions=walk,wave`** chooses among `walk`, `idle`, `run`, `sit`, `wave`, `carry` and
  `work`; without it, `walk` and `idle`; `actions=none` draws it still. To fight, `ready` is
  the guard, and `slash`, `backslash`, `thrust`, `slam`, `whirl`, `cast`, `hurt`, `fall` and
  `jump` happen once.
- **Every day:** `chat`, `bow`, `cheer`, `surprise`, `sigh`, `stretch`, `sleep`, `drink` and
  `eat`. No furniture comes with them: put them by yours.
- **`sides=se,nw`** draws the actions from those sides only, of `s`, `se`, `e`, `ne`, `n`, `nw`,
  `w` and `sw`; `sides=all` is the eight, and `sides=s,e,n,w` what a game seen from above needs.
  Without it, the four corners. A fight has many frames: ask for the sides that are seen.
- **Weapons** are worn: `sword`, `dagger`, `axe`, `spear` and `shield`. **`trail=RAMP`** is
  the color that blows leave in the air; without it they leave nothing.
- Long hair, capes, scarves, sashes and skirts come late, by themselves.
- The canvas grows to hold hats and wide gestures. `palette=`, `outline=`, `light=` and
  `lint=` are those of a figure.
- `critique` notes `alike` when two characters have nearly the same silhouette: change the
  body, the hair or a hat, not only the colors.
- With its two usual actions a character takes 68 images, and a file has room for about
  28 of them; write more in another file.

![Twelve characters from six bodies, in silhouette and in color](cast.png)

### Villagers

`import spritebox:villagers` has people drawn pixel by pixel, from every side, who do
the same actions. Start from them when faces matter, or draw your own in their manner.

```text
import palette.spritebox
import spritebox:villagers

character ada villager palette=atelier sides=all actions=walk,idle,drink skin=skin hair=red eyes=green cloth=blue trim=gold belt=umber legs=umber boots=wood
  wear hose
  wear ankle_boots
  wear peacoat
  wear neckscarf cloth=gold
  wear mug clay=red
  wear mara_head
```

- **Bodies:** `villager`, `grandam`, who takes her time, and `tot`, a child of 46 pixels, whose
  face is drawn for that size.
- **Heads**, with their hair: `mara_head`, `ibo_head`, `sena_head` and `pip_head`, the last for
  `tot`. **Clothes:** `peacoat`, `smock`, `long_robe`, `tunic` (for `tot`), `neckscarf`, `hose`
  and `ankle_boots`.
- **`mug`**, **`bowl`** and **`bun`** are seen only while `drink` or `eat` says so.

![Four villagers on a square: two of them talk, one eats and a child walks by](village.gif)

### Bodies, clothes and actions of your own

```text
body giant 60x80 from=strong
  legs tall=1.2 wide=1.4
  torso wide=1.6,1.3,1.2 lean=4
  head wide=0.9 tall=0.9
  pace stride=0.8 time=1.4

item crown main=trim gem=cloth
  hat
    part band polygon 13,9 12,1 16,5 20,0 24,5 28,1 27,9 ramp=main edge=auto
    pixels jewel at=20,6 keys=g:gem@3
      g

action nod frames=8 ticks=6
  turn head 6
  swing head 5
```

- Everything is drawn on one measure, an adult of 40x62 turned a little to the right, and
  moved onto each body. The body `adult` in `spritebox library people` shows where
  everything is.
- **`body NAME WxH [from=BODY]`**: `legs tall= wide= apart=`, `torso tall= wide=N` or
  `wide=SHOULDERS,WAIST,HIPS lean=`, `arms tall= wide= apart= out=`, `head wide= tall= tilt=
  at=X,Y` and `pace stride= swing= time=`. Sizes are times the adult's, 0.3 to 3.
- **Layers**, back to front: `behind`, `far_arm`, `far_forearm`, `far_leg`, `far_shin`,
  `near_leg`, `near_shin`, `torso`, `near_arm`, `near_forearm`, `held`, `over`, `head`, `hat`
  and `raised`, a hand in front of the face. Add `front` or `back` for what is seen from one
  side only; `facing`, `side` or `away` for what an item looks like from `s`, `e` and `n`, instead
  of those two; and `with=head` or
  `with=torso` for what goes with another part, such as long hair in `behind`. Under each,
  `part` and `pixels` as in a figure. A character may have layers of its own.
- A head as `art` goes whole, with the neck; what is drawn on the `torso` leans above the hips
  and hangs below. On other bodies drawn clothes lose or repeat rows, and with `stiff=` keep
  them all. Parts that actions show and hide are found by their name: `eyes`, `shut`, `talk`
  (an open mouth), `prop` and `lifted`.
- **`item NAME [COLOR=DEFAULT]`**: the default is another of the item's colors, one of the
  character's, or a shade of it, `skin@1`.
- **`action NAME [once] frames= ticks= [feet=near_shin,far_shin] [room=SIDE,TOP]`**: `swing`,
  `bend`, `turn` and `raise` a joint, `move`, `show` and `hide`, as in a motion, and its keys,
  `stretch`, `hold` and `trail`. The joint `all` turns the whole body around its feet. `room=`
  widens the canvas for what reaches out.
- **`spin FROM-TO [TURNS]`** in an action goes round in those frames: they are seen from the
  other sides.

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
`edge=KEY` draws a line around an item over what is behind it. `glow NAME at= r=` lights
the ground by a shade, as `shadow` darkens it. `put NAME ISO at=X,Y,Z` places another
iso written before, its origin there: furniture in a room.

### Furniture for a game

```text
iso sofa footprint=3x2 height=34 turns=sw outline=0
  box base at=2,4,3 size=44x26x6 ramp=aqua
  box back at=2,2,3 size=44x8x27 ramp=aqua left=buttons left_back=velvet
  box arm_a at=1,4,3 size=7x26x17 ramp=aqua edge=M
  box arm_b at=40,4,3 size=7x26x17 ramp=aqua edge=M

iso room 408x292 origin=204,76 order=depth outline=0
  box floor at=0,0,-10 size=192x192x10 top=parquet left=brick right=brick
  shadow under at=4,62,0 size=36x60
  put seat sofa.se at=0,64,0
  sprite iris iris_idle at=84,84,0
```

- **`footprint=CxR [tile=N]`**: the tiles it stands on, along `x` and `y`, of `N` units a
  side (16 when it does not say: 32×16 pixels). With `height=N` and no size or `origin=`,
  the canvas is the one that holds that volume, with 4 pixels around it.
- **`turns=se|sw|nw|ne`**, the way it faces as written (`se` for its right faces, `sw`
  for its left ones), draws it from its four sides: the sprites `sofa.se`, `sofa.sw`,
  `sofa.nw` and `sofa.ne`. With `frames=`, those are animations of `sofa.se.1` and on.
  The light stays where it is.
- A box's **`left_back=`** and **`right_back=`** cover the sides opposite `left` and
  `right`, seen when it turns; without them they take `ramp=`, or what the front has.
  **`only=se,sw`** has a line there only when it faces those ways.
- **`order=depth`** draws what is nearer over what is farther, pixel by pixel, whatever
  the order of the lines; `turns=` brings it. Things that touch or share a place go by the
  order written, so a rug or a cloth goes after what it lies on. Write a `shadow` after the
  floor it falls on: it darkens only what lies at its height.
- **`shadow`** and **`glow`** take `size=WxD` from their place on, instead of `r=`.
- **`put`** needs the side: `put seat sofa.se at=...`. `at=` is the far corner of its
  tiles, `16 * column, 16 * row`. Put in an iso with `turns=`, it turns as well.

The game gets each side's `origin`, `footprint` and `facing` in `atlas.iso` of
`spritebox.json`, or from `Document::placements`. With the far corner of tile `(0, 0)` at
`(x, y)`, a thing on tile `(c, r)` is drawn with its top left corner at
`x + (c - r) * tile - origin.x`, `y + (c + r) * tile / 2 - origin.y`. Draw `a` before `b`
when `a` ends where `b` starts, or before, along columns or rows, and `b` does not so with
`a`: `Placement::behind`.

### Animated scenes

With `frames=N [ticks=N]`, up to 128, an iso is an animation: `NAME.*` in it is the frame of a motion,
or of another animated iso, for each of its own, as in `put hearth fireplace.* at=0,20,0`.

- What happens `once`, a blow or an effect, begins at the first frame of its `during=`, goes at
  its own speed, holds included, and stays on its last frame.
- A large floor that does not move is drawn once if it is an iso of its own, `put` in the
  scene. With `order=depth`, bring an effect on the ground in front of what it covers by
  adding the same to its `x` and `y` in `at=`, and that same number to `z`.
- **`during=A-B`** has an item there only in those frames. **`to=X,Y,Z`** takes it from
  `at=` to there meanwhile; for a walk without sliding feet, make it as long as the steps.
- **`slope NAME at= size=WxDxH side=left|right|left_back|right_back ramp=|slope=`** is an awning over a wall.
- **`night NAME steps=N [lights=X,Y,Z,REACH/...]`** darkens what is written before it by
  `N` shades, less near each light, and never lighter than by day. Keys that are in no
  ramp keep their color: use them for lit glass.
- A `box` that is only a band around a wall needs `top=` a transparent sprite, or its top
  covers what is behind.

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

## From pictures

**`spritebox import art.png --out art.spritebox`** turns pixel art into text: to correct
it, animate it or draw more like it. Enlarged art comes back at its own size, also when it
was enlarged by a fraction or saved with loss. It gets a palette with ramps, by hue; a
plain color around it becomes transparent, unless `--keep-background`; and each drawing
apart from the others is a sprite.

- `--cell 32x32 --rows walk,run` cuts a sheet into frames, with an animation a row.
- `--area X,Y,W,H` takes a part of the picture; `--colors N`, up to 128, joins the most
  alike; `--scale N` says how much it was enlarged, when it is not found.
- Two drawings that touch are one sprite: cut them with `--area`. What has the color of the
  background and reaches the edge of a drawing goes with it: keep the background then.
- It says whether every pixel was kept. A file that exists is never written over. It reads
  PNG only.

**`spritebox compare art.spritebox picture.png`** measures how near art is to the look of
a picture, 0 to 100, and says what sets them apart: shadows and highlights, how colorful,
detail, plain areas, outlines, proportions, and the colors that one has and the other does
not. `--out board.png` puts them side by side. It measures style, not whether the drawing
is good. **`spritebox critique --reference picture.png`** lets pass what the picture does
too. Import and compare only what you have the right to use.

In the library: `import_image`, `Reference`, `Document::compare` and
`Document::critique_like`.

## Looking, sheets and GIFs

`spritebox look` draws sprites at 1× and enlarged on dark, on light, as a silhouette
and in greys. `spritebox sheet` writes equal cells, one animation a row, with flips
applied, and JSON in Aseprite's array format beside it. `spritebox gif` writes one
animation; colors past 255 are an error.
