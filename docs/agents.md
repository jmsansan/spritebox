# Drawing with spritebox

For an assistant that draws. The tool places pixels exactly; these steps are what
keeps the art from looking generated.

1. **Decide before drawing.** One palette for the whole game, in ramps of 3 to 5 keys,
   dark to light. One light, from the top left. One outline: a dark key around each
   sprite, or none. One size for each kind of thing. Write it as a comment at the top.
2. **Pick the way to draw.**
   - `figure`: creatures, characters, plants, props. Build them from `tube`, `blob` and
     `fin`, the far parts first; give the main ones `edge=auto` and `rim=1`; then paint
     patches on them with `in=`, and skins such as `scales=` and `belly=`. Finish the
     face with `pixels`: eyes with a glint are what people look at first.
   - `character`: people. A body and what it wears, from `import spritebox:people`; it
     walks four ways, or eight. Read `spritebox library people` for what there is, change the body
     and the hat or hair of each, and add one `item` of your own to those who matter.
   - `motion`: to make a figure swim, breathe, wave, blink or walk, with `feet=`; with keys,
     to make it strike, jump or fall. `effect`: slashes, bursts, rings, dust and sparks.
   - Rows of keys: icons, tiles, panels, faces, and anything under 24 pixels.
   - `rig`: to animate a character, or to put a still one together from pieces, with a
     single pose. Draw its pieces as rows, without an outline.
   - `iso`: rooms, furniture and buildings, with textures drawn flat, put together
     with `put`, and lit with `shadow` and `glow`; `night` with its lamps for the dark.
     Give furniture `footprint=` and `turns=`, and look at its four sides; give rooms
     `order=depth`, and put things on tiles.
   People are the hardest. Do not build a face from circles: draw it.
   - Head and clothes by hand, as `art`, 22 to 25 pixels wide in a person of 60. Arms and legs
     are tubes with `shade=flat`. Start from `import spritebox:villagers`.
   - Flat areas with angular folds, in three close shades; the outline of each thing is a dark
     shade of its own color, not black.
   - Hair in locks with ragged ends. Small face, set low: eyes of 3x3 with a dark lid, a white
     pixel and the iris; the nose is one pixel or none, and the mouth too until they talk.
   - Smaller people get a face of their own, not a shrunk one: at 45 pixels, eyes of 1x3.
   - Draw the head once for each view and never again in a frame: `critique` notes `boil`
     when it changes. Look at a walk and at the eight sides before going on.
   - Nothing they sit or lean on goes in their sprite.
   For a person: three heads tall, narrow shoulders, the face turned a little to one side,
   and one thing nobody else wears. `examples/atelier/cast.spritebox` has twelve from
   templates, and `folk.spritebox` four drawn part by part.
3. **Shape first, then light, then detail.** The silhouette alone should say what it
   is. Then two or three shades for each part, all from one side. Then the few
   pixels that give it character: an eye, a glint, a buckle.
4. **Look.** `spritebox look FILE --sprite NAME --out look.png`, and open the picture.
   Is it clear at 1×? In silhouette? In greys? What looks wrong? Name it, then fix it.
5. **Check.** `spritebox critique FILE` finds shapes without form, noise, light from
   two sides and animations that only slide. `spritebox lint FILE` checks the finish:
   stray pixels, uneven steps. Fix `fix`; weigh the rest. Clean output does not mean
   good art: step 4 decides. When there is a picture whose look is wanted, `spritebox
   compare FILE PICTURE --out board.png` says how the colors, light and detail differ.
   Take its look, not its drawings: what you draw is your own.
6. **Animate with intent.** Anticipate, act, follow through; hold the poses that
   matter longer. For a blow: go back slowly and `hold` it, strike in two or three frames
   with `:hit`, `hold` the blow, and come back with `ease`. What is loose comes late:
   `drag=`. The blow leaves a `trail`, lands with an `effect` and dust, and what it hits
   flashes with `:fill`, squashes with `stretch` and swings to rest. Turn the body, not
   only the arm. In a walk, one foot is always on the ground: give the rig `feet=`
   and `ground=`. Watch it: `spritebox gif FILE --sprite NAME --out a.gif`, or its
   frames side by side with `look`.

Things that give generated art away: every shape a circle or a rectangle, large
areas of one color, a highlight in the middle of everything, more colors than needed,
symmetry everywhere, details of the same size all over, frames that slide a drawing.

A rig in short:

```text
sprite arm 5x6 palette=game
  ...rows...
rig hero 48x48 outline=k feet=leg,far_leg ground=46
  piece far_leg leg:shade(-1) pivot=2.5,0.5 at=26,34
  piece leg     leg           pivot=2.5,0.5 at=22,34 edge=k
  piece torso   torso         pivot=5.5,11  at=24,35 edge=k
  piece arm     arm           pivot=2.5,1   at=21,26 on=torso edge=k
  pose stand
  pose step
    leg turn=-30
    far_leg turn=26
    arm turn=20
animation walk
  hero.step 8
  hero.stand 8
```

To go on from art that exists, `spritebox import ART.png --out FILE` makes text of it.

The full reference: `README.md`, and `docs/figures.md` for rigs and the rest. In the
repository, `examples/atelier` has creatures, people, furniture, a
room, a street, a duel, tiles and an interface.

## Drawing with someone watching

`spritebox live FILE` opens a page that shows the art and follows the file. Run it in
the background and give its address to the person you draw for. They click what they
mean and write what should change; the note names the lines that drew it.

1. `spritebox notes FILE --wait` prints the open notes, or waits for one:

   ```text
   #3 on town, frame town.2, pixel 240,358
     at street.spritebox:541  put van van at=178,140,0
     > Make it blue, and further back
   ```

   The line after `at` is what they mean, not only the pixel; each `within` is what it
   is part of. Its number may have moved since: the text beside it tells.
2. Change the file, and `look` at the result yourself.
3. `spritebox notes FILE --done 3 --reply "Blue, and 8 further back"`. Answer also when
   you did something else, and say why. Then wait again.
