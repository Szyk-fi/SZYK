# Biome

Biome is a small ecosystem that makes music by living. This page is the design of the second version (the first one is in
`docs/USER_MANUAL.md` history): why it was changed, the rules of the world, what each thing the player does does, what the
screen shows, and what is tested. Code: `src/apps/biome.rs` (the app, the panel, saving), `src/apps/biome/ecology.rs` (the
rules, no sound), `src/apps/biome/engine.rs` (the voices), `src/apps/biome/tests.rs`.

## Why it changed

The first Biome had one kind of creature, so every population was a choir of identical singers that grew and shrank. The
only way to play it was to hold a pad and feed what was near it. The idea (inherited, mutating melodies) was there, but
nothing in it depended on anything else, and nothing you did showed. The second version adds the three things an ecology
needs, and makes each of them audible and visible.

## The three roles

| Role | Species | What it does | What it sounds like |
|---|---|---|---|
| Plants | moss, fungus | Grow with the climate and the season, are grazed, bloom when grown, die of age, and sprout where creatures die. | A soft drone on a note of the scale, louder as the plant grows. A bloom rings a small bell. |
| Grazers | finch, songbird (bright, high), elder (soft, long-lived) | Eat the plants, breed when well fed and next to a well fed neighbour. | The melody voices: a sine with five partials whose levels are the creature's timbre genes. |
| Hunters | heron, drummer | Eat grazers when hungry. Breed (alone) only when there is plenty of prey. Stop hunting when two or fewer grazers are left. | The heron holds a bass note; the drummer is a thump with a noise tick. Every hunt is a strike (a sub thump and a burst of noise) on the hunter that made it. |

Seven rules keep it stable (all in `ecology.rs`, all tested over 50 seeds for ten minutes each):

1. Plants gain 0.6 of their size as energy to a grazer per second it grazes, and are never bitten below zero.
2. Grazers breed above 0.95 energy with a mate above 0.7 within a short distance, only while the year is fertile, and never
   past 9 grazers (the player may call more, up to the 14 slots).
3. Hunters hunt only when hungry (energy under 1.3, not just fed), only when more than 2 grazers live, and slower in winter.
4. A hunter breeds only with 6 or more grazers about, up to the Hunters setting (0 to 4 hunters), and drifts away (oldest
   first) if the setting is turned down.
5. When nobody is alive, a newcomer arrives at once; when there are no grazers, one arrives in 1.5 seconds; hunters wander
   back in about every 18 seconds when there is prey; plants come back if fewer than two are left.
6. Everything dies of age or hunger, and what dies sows a plant (most likely in spring and summer, least in winter).
7. The season changes the numbers (fertility, how keen the hunters are, how likely a seed is to take), so the population
   swells and thins by itself.

## Genes and inheritance

A genome is a four-step melody (steps are degrees of the Scale row, ten per scale, or a rest), a pace (how often it sings,
in beats of the project tempo), an octave, and three timbre genes (bright, hollow, soft). A child takes every gene from
one parent or the other (an even coin per gene). Then each gene mutates with a probability that is half the Mutation
setting (half again as likely in spring): a melody step moves one degree or becomes a rest, pace and octave move one
place, timbre genes shift by up to a quarter. A melody is then repaired so that no two neighbouring sung steps are a
semitone apart (the Hirajoshi scale has such a pair), so a mutated melody cannot clash in any scale. A child is in its
first parent's family (one of four), which is the colour of its line on the screen. A hunter breeds alone, so its child is
its own genes, mutated.

## Key lock and loudness

Every pitched sound is `key + SCALES[scale][degree]` (plus an octave for a grazer). Nothing else is pitched: not a bell
(a degree of the scale two octaves up), not a drone (a degree of the first five, an octave down), not the sub thump of a
strike (the key an octave down). The key is the Root setting, moved by a fifth up or down (60/40) each year and kept
within a tritone of the root. A test plays all five scales, with pads, the hand and routed notes in use, and checks that
every note that sounded is a note of the scale above the key.

At most 10 notes ring at once; a further step is skipped, so a crowd cannot pile up. The choir's gain eases down as the
population grows (twelve singers are fuller than three, not four times as loud), and the output ends in a soft
saturator, so it is always finite and inside +-1 (a test runs 90 s of a full world and checks peak and RMS).

## What the player does

| You | Effect | Where it shows |
|---|---|---|
| Stick | Moves the hand: its position is the stick's, its strength grows with how far you push. | A soft glow, whose colour is the Hand mode: green FEED, rose SCARE, ice SHELTER, gold HERD. |
| Hand = FEED | Grazers and plants near it gain energy and are drawn to it. | Creatures gather; plants swell. |
| Hand = SCARE | Whatever is near it is pushed away and stressed. | They clear a space. |
| Hand = SHELTER | A grazer under it cannot be hunted and spends half as much energy. | A hunter next to a sheltered finch goes elsewhere (tested). |
| Hand = HERD | Grazers are drawn hard to it; hunters are not. | The flock follows the stick. |
| Pad | Calls or plants one species at the hand (or near the middle if the stick is at rest). Top row: songbird, fungus, drummer, elder (once discovered). Then moss, a heron, a finch. The column picks the first note of its song (a finch: the 1st, 3rd, 5th, 7th degree). A held pad calls once. | A birth ripple; the new creature sings at once, even in a stopped world. |
| L1 | Holds the world: no births, deaths or ageing; whatever sings goes on. | |
| Stick click | A frost: the weaker half dies and the plants are cut back. | An ice-blue wave across the world and a low boom. |
| A routed note, Trig | A grazer whose melody starts on that note, at once. V/Oct moves the key. | |
| Climate | Energy the world gives (fertility scales it by season). | |
| Mutation | How readily genes change. | White glows on the mutants. |
| Year | Two to twenty minutes per year. | |
| Hunters | 0 to 4 hunters allowed. | |
| Scale | Minor pentatonic, major pentatonic, Dorian, Lydian, Hirajoshi. | |
| Seed | OPEN keeps the world the app opened with; 1 to 99 starts the same world every time for that number, so a world can be shared by its number. | |

## The seasons

The year is 0 to 1 and the quarters are spring, summer, autumn, winter. The song follows:

| | Spring | Summer | Autumn | Winter |
|---|---|---|---|---|
| A step is sung | 90% | 100% | 72% | 42% |
| Beat | normal | 20% faster | 10% slower | 50% slower |
| Notes ring | normal | 20% longer | shorter | 80% longer (long and sparse) |
| Loudness | 0.95 | 1.0 | 0.85 | 0.70 |
| Timbre | brighter | slightly | slightly duller | much darker |
| Life | breeding; mutation 50% likelier | densest | hunters keenest; the population thins | sparse; hunters sluggish |

A test holds a world still in each season and counts the notes in two minutes: summer is more than spring, spring more than
autumn, autumn more than winter, and winter is less than half of summer. On the screen a wide soft wash over the whole
world is spring green, summer gold, autumn orange or winter ice, and the next season's colour comes in over the last
third of the quarter.

## What the screen shows

- A sung note is a soft ripple at the creature (it swells and dies away, so there is no edge to pop). A hunt is a rose
  ripple where the prey was. A bloom is a green ripple. A birth is a ripple, a mutation a white glow on the child for
  eight seconds. A frost is an ice-blue wave. A discovery is a gold wave and a bell.
- Family lines: a thin line from every creature to its living parent, in the colour of its family (gold, teal, rose, violet).
  Inheritance is how those lines run.
- A grazer's body is its timbre (a spiky star: bright is spiky, hollow has every other spoke short); a hunter is a diamond
  (a heron long and narrow, a drummer square on); plants are green glows that grow; the creatures that sing glow.
- The left of the panel is the ecosystem readout: a percentage and a word (THRIVING, HEALTHY, STRAINED, FRAGILE), how many
  grazers, hunters and plants there are, and which discoveries are open. The strip under the picture is that health over the
  last three minutes with a tick at the time of year. The right is the settings the four cards do not show and the world's
  counts (born, eaten, mutations).

Health is a reading and not a score: it is how present each role is (grazers, hunters up to the Hunters setting, grown
plants) and how well grazers and hunters are in proportion. Nothing is won or lost by it and nothing in the app asks for it
to be high.

## Discoveries

Four things you might not mean to do open the rare species (the top row of pads):

| Discovery | Opens |
|---|---|
| First hunt (a hunter eats a grazer) | fungus |
| First bloom (a plant reaches 70%) | songbird |
| A recovery (grazers fell to one or none, and came back to five) | drummer |
| A long line (a creature of the sixth generation) | elder |

A discovery is a gold wave over the world, a bell on the key, and its name on the left of the panel for ten seconds. They
are saved with the world.

## Saving

The world is kept in `saves/biome/world.txt` (per app copy, `util::instance::save_key("biome")`), written every half
minute while the app runs and when it is left, in the text format `biome world 2`: one line per creature (19 numbers: alive,
species, x, y, energy, age, life span, generation, parent, family, four melody steps, pace, octave, bright, hollow, soft),
then the plants (9 each: alive, species, x, y, size, age, life span, degree, bloomed), then the season, the key's shift from
the root, the year count, born, died, eaten, mutations, discoveries, the recovery flag and the seed code. Nothing is trusted
on loading: a number that is not finite, a file of another format or one that is cut off is not a world and the app starts
a new one; every other number is clamped into its range. Worlds from the first version (`biome world 1`) are not read, as
the format has plants and species now; they start a new world.

## What is not done

- The SNAP computer-keyboard input (`src/snap_input.rs`) is not wired: the pads are the world's way in and need the
  position of the stick too, which a keys-only SNAP does not give.
- Nothing here has been listened to or tried on the hardware, and the cost on the Cortex-M7 is not measured. The audio
  per block is 14 voices of at most five partials, six drones, one bell and the room.

## Tests

`src/apps/biome/tests.rs`, in `cargo test --release --lib apps::biome`: the 50-seed ten-minute stability run (never
extinct, grazers never above the cap, hunters never above four, every position and energy finite and inside the square, the
first hunt and the first bloom in nearly every world); a harsh-world run (cold, hot, all hunters, none, fastest mutation);
hunters thin the grazers (mean grazers with and without, and eaten counts); plants sprout where creatures die; inheritance
(every gene is a parent's with no mutation, mutation changes genes at the stated rate, no clashing step in any scale after
500 generations); children keep their parent's family and mutants are marked; determinism for a seed and a seed code; the
effect of each hand mode (FEED and HERD draw grazers in, SCARE drives them off, SHELTER protects); pads call each species and
locked ones wait; the stick moves the hand; frost and hold; discoveries and recovery; key lock in all five scales;
loudness and polyphony cap; the seasons change the song; ripples for notes, hunts, blooms and births; a storm of random
controls at five sample rates; saving, restoring and damaged files; silence at open, sound after a pad, a note or START,
and decay after stop; the panel's seasons, hand and ripples. The shared audits (`sound_audit`, `stop_audit`, `rt_audit`,
registry, manifest, row, port, docs, `app_walk`, instances, defaults, `pad_order`, `glass_controls_audit`) cover it too.
