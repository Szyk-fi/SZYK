#!/usr/bin/env python3
"""Writes assets/presets/trellis.json. Every preset names only what it sets; the rest is the bank's init (the
control defaults). Run: python3 tools/gen_trellis.py assets/presets/trellis.json"""
import json, math, sys
ENG = {"A": 0.0, "F": 0.5, "R": 1.0}
KEYS = {  # short key -> (label, kind)   kind: c continuous, s(steps) stepped
 "e": ("Engine", "E"), "co": ("Cutoff", "c"), "re": ("Resonance", "c"), "at": ("Attack", "c"), "de": ("Decay", "c"),
 "su": ("Sustain", "c"), "rl": ("Release", "c"), "fe": ("Filter Env", "c"), "ti": ("Timbre", "c"), "dt": ("Detune", "c"),
 "sb": ("Sub", "c"), "tx": ("Texture", "c"), "lr": ("LFO Rate", "c"), "vb": ("Vibrato", "c"), "lf": ("LFO Filter", "c"),
 "rev": ("Reverb", "c"), "dly": ("Delay", "c"), "cho": ("Chorus", "c"), "pha": ("Phaser", "c"), "fla": ("Flanger", "c"),
 "drv": ("Drive", "c"), "trm": ("Tremolo", "c"), "ens": ("Ensemble", "c"),
 "pm": ("Play Mode", 8), "pa": ("Play Amount", "c"), "vo": ("Voicing", 7), "st": ("Chord Style", 3), "si": ("Single Notes", 3),
 "bo": ("Bass", 2), "bl": ("Bass Level", "c"), "bv": ("Bass Octave", 5), "bm": ("Bass Mode", 4), "bs": ("Bass Sound", 4),
 "ar": ("Arp Rate", 8), "ag": ("Arp Gate", "c"), "sw": ("Swing", "c"), "sd": ("Strum Direction", 3),
}
def strum(ms): return math.log(ms / 4.0) / math.log(30.0)
def o(i): return (i + 0.5) / 13.0   # arp order index
def pt(i): return (i + 0.5) / 8.0   # pattern index
def hr(i): return (i + 0.5) / 3.0   # harp rate index
PM = {"pad": 0, "strum": 1, "strum2": 2, "slop": 3, "arp": 4, "arp2": 5, "pat": 6, "harp": 7}
def conv(k, v):
    label, kind = KEYS[k]
    if kind == "E": return ENG[v]
    if k == "pm": return PM[v] / 7.0
    if k == "vo": return (v + 3) / 6.0            # inversion -3..+3
    if k == "bv": return (v + 2) / 4.0            # octave -2..+2
    if isinstance(kind, int): return v / (kind - 1)
    return float(v)
CATS = ["Pad", "Strings", "Keys", "Pluck", "Bells", "Organ", "Brass & Reeds", "Arp", "Strum & Harp", "Rhythm", "Bass Band", "Texture", "Genre", "Utility"]
P = []
def p(name, cat, char, purpose, **kw):
    assert cat in CATS, cat
    vals = {}
    for k, v in kw.items():
        label, _ = KEYS[k]
        x = round(conv(k, v), 6); assert 0 <= x <= 1, (name, k, x); vals[label] = x
    P.append({"name": name, "category": cat, "character": char, "purpose": purpose, "values": vals})

# ---------------- Pad (12)
p("Velvet Hour","Pad","warm","Slow warm analog pad that sits under a ballad or soul vocal without crowding it.",e="A",co=.5,at=.5,rl=.65,ti=.2,dt=.5,sb=.2,cho=.4,rev=.35,bo=0)
p("Cloud Bed","Pad","airy","Wide, soft pad for ambient beds: long attack, heavy ensemble, no bass.",e="A",co=.45,at=.7,de=.6,su=.8,rl=.8,ti=.1,dt=.7,ens=.6,rev=.55,bo=0)
p("Glass Hall","Pad","glassy","FM pad with bell-like overtones for film cues and slow harmonic changes.",e="F",co=.65,at=.55,de=.7,su=.8,rl=.75,ti=.35,tx=.3,dt=.6,vb=.12,rev=.6,bo=0)
p("Sunrise Drift","Pad","bright","Open, bright swell that opens the filter over the first bar: for intros and builds.",e="A",co=.3,re=.2,at=.6,fe=.7,de=.8,su=.7,rl=.7,ti=.4,dt=.55,lf=.15,lr=.12,cho=.3,rev=.5,bo=0)
p("Dark Water","Pad","dark","Low, dim pad with a slow filter wobble: tension under minor progressions.",e="A",co=.25,re=.3,at=.45,su=.8,rl=.7,ti=.0,dt=.4,sb=.5,lf=.3,lr=.08,pha=.3,rev=.5,bl=.4)
p("Tape Choir Pad","Pad","wobbly","Reed pad with tape-style wobble: a lo-fi bed for beat tapes.",e="R",co=.5,at=.4,de=.5,su=.7,rl=.6,ti=.2,dt=.8,tx=.5,vb=.3,lr=.4,cho=.4,drv=.15,rev=.3,bo=0)
p("Prism Wash","Pad","shimmer","Phased FM wash with a fast attack for chords that should bloom, not swell.",e="F",co=.75,at=.25,de=.65,su=.75,rl=.6,ti=.6,tx=.4,dt=.7,pha=.45,ens=.3,rev=.5,bo=0)
p("Slow Tide","Pad","moving","Flanged analog pad with a deep, slow filter sweep for long ambient sections.",e="A",co=.35,re=.35,at=.6,fe=.5,de=.75,su=.6,rl=.75,dt=.5,lf=.5,lr=.06,fla=.35,rev=.45,bo=0)
p("Quiet Room","Pad","intimate","Close, dry pad that stays out of the reverb: for sparse arrangements.",e="R",co=.4,at=.5,de=.55,su=.7,rl=.45,ti=.1,dt=.25,tx=.2,cho=.15,rev=.08,bo=0)
p("Aurora Stack","Pad","huge","Detuned full-width pad for the big chord in a chorus.",e="A",co=.6,at=.4,su=.85,rl=.7,ti=.5,dt=.9,sb=.3,cho=.45,ens=.4,rev=.45,bl=.5)
p("Sleep Machine","Pad","drone-like","Near-static pad with almost no movement: a bed for meditation and sleep loops.",e="A",co=.3,at=.8,de=.9,su=.9,rl=.9,ti=.0,dt=.2,sb=.4,rev=.6,bo=0)
p("Neon Haze","Pad","synthwave","Chorused saw pad with a gated tremolo for retro night-drive progressions.",e="A",co=.55,re=.15,at=.3,su=.8,rl=.5,ti=.35,dt=.65,sb=.35,cho=.5,trm=.25,dly=.25,rev=.35,bl=.45)
# ---------------- Strings (8)
p("Copper Section","Strings","rich","String-section chords with ensemble and slow vibrato for cinematic movement.",e="A",co=.6,at=.5,rl=.5,ti=.0,dt=.75,vb=.22,lr=.42,ens=.7,rev=.3,bo=0)
p("Chamber Five","Strings","small","Smaller, drier string group for intimate chamber-style writing.",e="A",co=.55,at=.5,de=.5,su=.7,rl=.4,ti=.0,dt=.45,vb=.18,lr=.4,ens=.4,rev=.18,bo=0)
p("Solo Viola Chords","Strings","woody","Warm, narrow string tone with a light vibrato for solo-feel double stops.",e="A",co=.45,at=.2,su=.75,rl=.35,ti=.0,dt=.2,vb=.28,lr=.45,ens=.15,rev=.2,vo=-1,bo=0)
p("Frozen Strings","Strings","icy","Bright, thin string pad with an icy edge for suspended, high chords.",e="A",co=.8,at=.45,rl=.65,ti=.7,dt=.8,vb=.1,pha=.25,ens=.5,rev=.5,vo=1,bo=0)
p("Ballad Swell","Strings","emotional","Slow-bowing strings whose attack lets a held chord crescendo on its own.",e="A",co=.5,at=.65,de=.6,su=.9,rl=.6,dt=.65,vb=.25,lr=.35,ens=.55,rev=.4,bo=0)
p("Pizzicato Hall","Pluck","plucky","Short, plucked string chords with a long hall tail for staccato punctuation.",e="A",co=.45,re=.1,fe=.6,at=.0,de=.25,su=.0,rl=.3,ti=.0,dt=.3,ens=.3,rev=.55,bo=0)
p("Warm Quartet","Strings","blended","Reed-voiced string blend with a mellow edge for pop verses.",e="R",co=.55,at=.45,de=.6,su=.7,rl=.5,ti=.35,dt=.5,tx=.2,vb=.2,lr=.4,ens=.5,rev=.3,bo=0)
p("Tremolo Tension","Strings","nervous","Fast shimmering tremolo strings for suspense and chase underscores.",e="A",co=.6,at=.5,su=.8,rl=.35,ti=.3,dt=.6,trm=.7,ens=.3,rev=.35,vo=1,bo=0)
# ---------------- Keys (10)
p("Lantern Keys","Keys","glowing","Soft electric keys with a short decay and gentle chorus for slow songs.",e="A",co=.5,fe=.5,at=.0,de=.4,su=.2,rl=.35,ti=.7,sb=.3,cho=.3,dly=.25,rev=.3,bo=0)
p("Rubber Tine","Keys","barky","FM tine keys with a hard-hit bark: pop and funk comping.",e="F",co=.75,at=.0,de=.45,su=.15,rl=.3,ti=.2,tx=.55,dt=.1,sb=.3,cho=.3,trm=.2,rev=.25,bo=0)
p("Reed Room","Keys","classic","Reed electric piano with a gentle tremolo: the all-round comping sound.",e="R",co=.7,at=.0,de=.5,su=.3,rl=.3,ti=.5,dt=.4,tx=.3,cho=.2,trm=.25,rev=.25,bo=0)
p("Dusty Tine Dream","Keys","dusty","Dim, drive-warmed reed keys with phaser: lo-fi hip hop chords.",e="R",co=.55,re=.1,at=.0,de=.45,su=.25,rl=.3,ti=.7,dt=.55,tx=.55,drv=.25,pha=.2,rev=.2,bo=0)
p("Reed Bite","Keys","aggressive","Hard, driven reed keys with edge: rock and blues stabs.",e="R",co=.8,at=.0,de=.4,su=.3,rl=.25,ti=.8,dt=.3,tx=.7,drv=.45,rev=.15,bo=0)
p("Studio Tine","Keys","clean","Dry, clean FM tine for tracking: sits in a mix without effects.",e="F",co=.7,at=.0,de=.4,su=.2,rl=.28,ti=.3,tx=.4,dt=.05,rev=.1,bo=0)
p("Midnight Tines","Keys","moody","Slow chorus, deep tremolo and a soft hit: late-night jazz voicings.",e="R",co=.5,at=.02,de=.55,su=.4,rl=.45,ti=.15,dt=.2,tx=.15,sb=.4,cho=.4,trm=.35,rev=.4,st=1,bo=0)
p("Chime Piano","Keys","sparkling","FM keys with a chime on the top: bright, clear sparkle for pop hooks.",e="F",co=.9,at=.0,de=.35,su=.1,rl=.4,ti=.85,tx=.6,dt=.3,cho=.2,dly=.2,rev=.35,bo=0)
p("Felt Soft","Keys","felt","Very soft, rounded keys with a slow filter: late-evening practice sound.",e="R",co=.35,at=.04,de=.6,su=.35,rl=.5,ti=.05,dt=.15,tx=.05,rev=.3,bo=0)
p("Gospel Keys","Keys","soulful","Stacked ninth voicings on a warm reed tone with a full bass: gospel and neo-soul.",e="R",co=.65,at=.0,de=.55,su=.5,rl=.4,ti=.45,dt=.35,tx=.3,cho=.25,rev=.3,st=1,bl=.55)
# ---------------- Pluck (9)
p("Tide Pluck","Pluck","round","Round filtered pluck with a ping-pong delay: melodic stabs and short hooks.",e="A",co=.28,re=.3,fe=.65,at=.0,de=.3,su=.0,rl=.3,ti=.3,dly=.4,rev=.25,bo=0)
p("Glass Pluck","Pluck","bright","Short FM pluck with a bright click: top-line comping in dance music.",e="F",co=.85,at=.0,de=.22,su=.0,rl=.25,ti=.8,tx=.5,dly=.3,rev=.2,bo=0)
p("Wood Pluck","Pluck","hollow","Hollow, low-passed pluck: a marimba-ish bed for percussive harmony.",e="A",co=.3,re=.15,fe=.5,at=.0,de=.2,su=.0,rl=.2,ti=.0,dt=.1,rev=.2,bo=0)
p("Harp String","Pluck","airy","Soft plucked strings with a long ring: gentle arpeggiated support.",e="A",co=.55,fe=.5,at=.0,de=.5,su=.0,rl=.55,ti=.1,dt=.25,cho=.2,rev=.5,bo=0)
p("Sub Pluck","Pluck","deep","Low pluck with a thick sub for bass-leaning chords.",e="A",co=.2,re=.2,fe=.6,at=.0,de=.3,su=.0,rl=.2,sb=.7,dt=.15,rev=.1,bl=.4,bs=2)
p("Pop Stab","Pluck","punchy","Short chord stab with a tight release for dance floor accents.",e="A",co=.45,re=.2,fe=.75,at=.0,de=.18,su=.0,rl=.15,ti=.5,dt=.4,cho=.25,rev=.15,bo=0)
p("Kalimba Chords","Pluck","metallic","Bright, small plucks with a metallic ring: music-box style harmony.",e="F",co=.75,at=.0,de=.25,su=.0,rl=.35,ti=.7,tx=.65,dt=.2,dly=.3,rev=.45,bo=0)
p("Nylon Pluck","Pluck","soft","Soft, mellow, round plucks: gentle fingerstyle-style comping.",e="R",co=.4,at=.0,de=.35,su=.05,rl=.3,ti=.0,dt=.15,tx=.1,rev=.25,bo=0)
p("Rubber Band","Pluck","bouncy","Squelchy, resonant pluck with bouncy filter movement: funk chops.",e="A",co=.22,re=.5,fe=.8,at=.0,de=.2,su=.0,rl=.15,ti=.4,drv=.15,rev=.1,bo=0)
# ---------------- Bells (9)
p("Crystal Bells","Bells","clear","Classic FM bells with a long tail: sparkle on top of any progression.",e="F",co=.9,at=.0,de=.6,su=.0,rl=.55,ti=.75,tx=.5,dt=.3,rev=.5,dly=.2,bo=0)
p("Spark Bell","Bells","tinkling","Short, bright bells with a delay for twinkling harp-mode runs.",e="F",co=.95,at=.0,de=.35,su=.0,rl=.4,ti=.9,tx=.7,dly=.45,rev=.4,pm="harp",pa=hr(1),bo=0)
p("Neon Marimba","Bells","woody","FM marimba on a repeating pattern: a bouncing, tuned-percussion bed.",e="F",co=.7,at=.0,de=.25,su=.0,rl=.2,ti=.55,tx=.4,dly=.35,rev=.25,pm="pat",pa=pt(3),bo=0)
p("Gamelan Cloud","Bells","inharmonic","Inharmonic bells with a long wash: layered, shimmering tuned metal.",e="F",co=.8,at=.0,de=.7,su=.0,rl=.7,ti=.9,tx=.85,dt=.7,rev=.6,dly=.3,bo=0)
p("Celesta","Bells","delicate","Delicate, high, soft celesta tone for lullaby voicings.",e="F",co=.85,at=.0,de=.4,su=.0,rl=.45,ti=.6,tx=.45,dt=.15,rev=.4,vo=1,bo=0)
p("Music Box Loop","Bells","wistful","Thin, plinky bells with a gentle arpeggio: a nostalgic music-box figure.",e="F",co=.8,at=.0,de=.3,su=.0,rl=.3,ti=.7,tx=.5,rev=.35,pm="arp",pa=o(0),ar=5,ag=.35,bo=0)
p("Vibraphone Pad","Bells","mellow","Mallet-like tone with a soft tremolo: jazz harmony with a gentle shimmer.",e="F",co=.65,at=.0,de=.6,su=.2,rl=.55,ti=.35,tx=.3,dt=.15,trm=.45,rev=.4,bo=0)
p("Tubular Hit","Bells","big","Big, low, long-ringing bells: cinematic hits and ceremonial chords.",e="F",co=.7,at=.0,de=.75,su=.0,rl=.8,ti=.5,tx=.8,dt=.4,rev=.65,bl=.4)
p("Ice Chimes","Bells","glittering","Very bright, short chimes with chorus: sparkle for the very top.",e="F",co=1.0,at=.0,de=.3,su=.0,rl=.35,ti=.95,tx=.9,cho=.3,rev=.45,vo=3,bo=0)
# ---------------- Organ (7)
p("Dust Organ","Organ","gritty","Gritty drawbar-style organ with tremolo: rock and soul sustained chords.",e="A",co=.8,at=.0,su=1.0,rl=.1,ti=1.0,dt=.1,sb=.8,tx=.12,trm=.3,drv=.2,rev=.2,bo=0)
p("Chapel Pipes","Organ","stately","Smooth, pipe-like organ with a hall reverb: hymns and church chords.",e="A",co=.7,at=.08,su=1.0,rl=.2,ti=.6,dt=.05,sb=.6,rev=.6,bo=1,bl=.5,bs=0)
p("Gospel Shout","Organ","soulful","Overdriven organ with fast phasing: gospel shout choruses.",e="A",co=.85,at=.0,su=1.0,rl=.08,ti=.9,dt=.15,sb=.7,tx=.2,drv=.35,pha=.4,trm=.15,rev=.25,bo=0)
p("Combo Organ","Organ","reedy","Thin, buzzy combo organ for garage and ska stabs.",e="A",co=.9,at=.0,su=.9,rl=.08,ti=1.0,dt=.35,sb=.2,tx=.1,drv=.15,rev=.15,bo=0)
p("Soft Drawbars","Organ","gentle","Rounded, quiet organ with a slow tremolo: warm bed under a vocal.",e="A",co=.55,at=.0,su=1.0,rl=.15,ti=.4,dt=.05,sb=.7,trm=.2,rev=.3,bo=0)
p("Reed Organ","Organ","vintage","Reedy, breathy harmonium-style tone with vibrato: folk and old-time chords.",e="R",co=.55,at=.05,su=.8,rl=.15,ti=.55,dt=.4,tx=.45,vb=.25,lr=.45,rev=.2,bo=0)
p("Theatre Sweep","Organ","sweeping","Rotating-speaker feel from phaser and tremolo: sweeping slow chord swells.",e="A",co=.7,at=.12,su=1.0,rl=.2,ti=.7,dt=.3,sb=.5,pha=.55,trm=.4,rev=.35,bo=0)
# ---------------- Brass & Reeds (6)
p("Soft Brass","Brass & Reeds","mellow","Mellow brass with a soft attack: a horn section behind a ballad.",e="A",co=.4,re=.15,fe=.55,at=.3,de=.45,su=.65,rl=.25,ti=.1,dt=.25,cho=.25,rev=.2,bo=0)
p("Stab Horns","Brass & Reeds","punchy","Short, bright horn stabs with a bark: funk and ska hits.",e="A",co=.4,re=.2,fe=.8,at=.05,de=.25,su=.3,rl=.12,ti=.5,dt=.3,drv=.25,rev=.15,bo=0)
p("Swell Horns","Brass & Reeds","dramatic","Slow brass swells that open the filter: film-style fanfare builds.",e="A",co=.3,re=.2,fe=.8,at=.45,de=.6,su=.8,rl=.4,ti=.3,dt=.35,rev=.35,bl=.4)
p("Wooden Reed","Brass & Reeds","nasal","Breathy reed chords with a pulse of vibrato: oboe and clarinet-like harmony.",e="R",co=.5,at=.08,de=.5,su=.6,rl=.25,ti=.6,dt=.3,tx=.5,vb=.3,lr=.5,rev=.25,bo=0)
p("Accordion Chords","Brass & Reeds","folksy","Detuned reed pair with a slow tremolo: accordion-like folk waltz chords.",e="R",co=.6,at=.03,de=.5,su=.8,rl=.15,ti=.7,dt=.85,tx=.35,trm=.2,rev=.2,bo=0)
p("Synth Brass","Brass & Reeds","bold","Classic saw-brass with filter envelope: bold 80s section stabs.",e="A",co=.3,re=.1,fe=.85,at=.1,de=.4,su=.6,rl=.2,ti=.6,dt=.55,cho=.35,rev=.2,bo=0)
# ---------------- Arp (12)
p("Night Drive Arp","Arp","driving","Steady up-arp over a chorused saw: the straight-ahead synth arpeggio.",e="A",co=.45,re=.25,fe=.35,at=.02,de=.25,su=.25,rl=.3,dt=.6,sb=.4,cho=.25,dly=.15,rev=.2,pm="arp",pa=o(0),ar=5,ag=.4,bl=.3,bs=2)
p("Pendulum","Arp","swinging","Up-down arp with a soft pluck: a pendulum figure for 1/8 chords.",e="A",co=.35,re=.3,fe=.6,at=.0,de=.3,su=.2,rl=.25,dly=.3,rev=.3,pm="arp",pa=o(2),ar=3,ag=.5,bo=0)
p("Converge","Arp","focusing","Converging arp that closes in on the middle: tension builder at 1/16.",e="F",co=.7,at=.0,de=.3,su=.0,rl=.3,ti=.5,tx=.3,dly=.25,rev=.3,pm="arp",pa=o(8),ar=5,ag=.4,bo=0)
p("Diverge","Arp","opening","Diverging arp that opens outward: release figure for the end of a phrase.",e="F",co=.75,at=.0,de=.3,su=.0,rl=.35,ti=.55,tx=.3,dly=.25,rev=.35,pm="arp",pa=o(9),ar=5,ag=.4,bo=0)
p("Thumb Walk","Arp","pulsing","Thumb-and-fingers arp: a bass note alternating with chord tones.",e="R",co=.55,at=.0,de=.4,su=.1,rl=.2,ti=.3,tx=.3,cho=.2,rev=.2,pm="arp",pa=o(10),ar=3,ag=.5,bo=0)
p("Two-Octave Rise","Arp","rising","Up arp across two octaves: a long climbing line at 1/16.",e="A",co=.5,re=.2,fe=.5,at=.0,de=.3,su=.2,rl=.25,dt=.4,dly=.3,rev=.3,pm="arp2",pa=o(0),ar=5,ag=.45,bo=0)
p("Triplet Roll","Arp","rolling","Triplet-feel arp at 1/8T: a rolling, circular figure for waltzes and 6/8.",e="A",co=.4,re=.25,fe=.5,at=.0,de=.3,su=.25,rl=.25,dly=.25,rev=.3,pm="arp",pa=o(2),ar=4,ag=.5,bo=0)
p("Random Fountain","Arp","scattered","Random-order arp at 1/16: unpredictable sparkling runs over a held chord.",e="F",co=.8,at=.0,de=.25,su=.0,rl=.3,ti=.6,tx=.4,dly=.3,rev=.4,pm="arp",pa=o(5),ar=5,ag=.35,bo=0)
p("Pinky Run","Arp","tumbling","Top-note-first arp that tumbles down: a falling figure for descending lines.",e="A",co=.5,re=.2,fe=.5,at=.0,de=.3,su=.15,rl=.25,dt=.3,cho=.2,rev=.3,pm="arp",pa=o(11),ar=5,ag=.5,bo=0)
p("Slow Down Arp","Arp","gentle","Downward 1/8 arp with a long gate: a calm, falling lullaby figure.",e="R",co=.5,at=.01,de=.4,su=.1,rl=.3,ti=.3,tx=.2,cho=.2,rev=.4,pm="arp",pa=o(1),ar=3,ag=.55,bo=0)
p("Thirty-Second Spark","Arp","fast","1/32 up arp with a very short gate: a fast sparkle, like a sequencer running.",e="F",co=.85,at=.0,de=.2,su=.0,rl=.2,ti=.7,tx=.5,dly=.2,rev=.25,pm="arp",pa=o(0),ar=7,ag=.25,bo=0)
p("Bass Chord Alt","Arp","bouncy","Arp played as written with the chord on a pulse and bass underneath.",e="A",co=.4,re=.2,fe=.5,at=.0,de=.3,su=.2,rl=.2,rev=.2,pm="arp",pa=o(6),ar=3,ag=.4,bl=.4,bs=2)
# ---------------- Strum & Harp (9)
p("Soft Strum","Strum & Harp","gentle","A slow downstroke strum across a soft pad: acoustic-style chord entry.",e="A",co=.5,at=.05,de=.5,su=.5,rl=.4,dt=.2,cho=.2,rev=.3,pm="strum",pa=strum(70),sd=1,bo=0)
p("Up Strum Pluck","Strum & Harp","quick","Quick up-strum on a short pluck: rhythmic chord punctuation.",e="A",co=.4,re=.2,fe=.6,at=.0,de=.3,su=.0,rl=.25,dly=.2,rev=.2,pm="strum",pa=strum(30),sd=0,bo=0)
p("Alternate Strum","Strum & Harp","strummed","Alternating strum on a nylon-like tone: acoustic folk rhythm.",e="R",co=.45,at=.0,de=.4,su=.1,rl=.3,ti=.1,dt=.15,rev=.25,pm="strum",pa=strum(45),sd=2,bo=0)
p("Wide Strum","Strum & Harp","sweeping","Two-octave strum that rolls out slowly: a big harp-like gesture.",e="A",co=.5,fe=.4,at=.02,de=.5,su=.2,rl=.5,dt=.3,cho=.2,rev=.5,pm="strum2",pa=strum(110),sd=0,bo=0)
p("Slop Chords","Strum & Harp","loose","Notes land a little scattered, like a loose, human chord hit.",e="R",co=.55,at=.0,de=.5,su=.3,rl=.35,ti=.4,dt=.3,tx=.3,cho=.2,rev=.3,pm="slop",pa=.55,bo=0)
p("Tight Slop","Strum & Harp","human","Barely-off timing for a played-by-hand feel on keys.",e="R",co=.65,at=.0,de=.5,su=.3,rl=.3,ti=.5,dt=.3,tx=.3,cho=.2,rev=.25,pm="slop",pa=.2,bo=0)
p("Harp Glissando","Strum & Harp","flowing","Harp mode with a long reverb: a rippling run through the chord notes.",e="A",co=.6,fe=.3,at=.0,de=.4,su=.0,rl=.55,ti=.15,dt=.2,cho=.15,rev=.6,pm="harp",pa=hr(0),bo=0)
p("Fast Harp","Strum & Harp","glittering","Faster harp mode at 1/32 on FM bells: dense rippling shimmer.",e="F",co=.85,at=.0,de=.35,su=.0,rl=.4,ti=.75,tx=.5,rev=.5,dly=.2,pm="harp",pa=hr(2),bo=0)
p("Lute Strum","Strum & Harp","medieval","Plucked, narrow tone with a slow strum: a lute-like chord entry.",e="A",co=.35,re=.1,fe=.5,at=.0,de=.35,su=.0,rl=.3,ti=.0,dt=.1,rev=.35,pm="strum",pa=strum(90),sd=0,bo=0)
# ---------------- Rhythm (8)
p("Four On Floor","Rhythm","pumping","Chord hits on every beat: a steady pulse for house and disco chords.",e="A",co=.5,re=.2,fe=.6,at=.0,de=.2,su=.0,rl=.15,dt=.5,cho=.2,rev=.15,pm="pat",pa=pt(0),bl=.5,bs=1)
p("Off-Beat Skank","Rhythm","skanking","Off-beat chord chops: reggae and ska upbeat accents.",e="R",co=.6,at=.0,de=.3,su=.1,rl=.15,ti=.5,tx=.4,dly=.3,rev=.2,pm="pat",pa=pt(1),bo=0)
p("Push Stabs","Rhythm","syncopated","Anticipated stabs just ahead of the beat: pushing a groove forward.",e="A",co=.45,re=.2,fe=.7,at=.0,de=.2,su=.0,rl=.15,dt=.4,rev=.15,pm="pat",pa=pt(2),bo=0)
p("Gallop","Rhythm","galloping","Galloping eighth-sixteenths: urgent chords with a forward lean.",e="A",co=.5,re=.2,fe=.6,at=.0,de=.2,su=.1,rl=.15,dt=.4,drv=.15,rev=.15,pm="pat",pa=pt(3),bl=.4,bs=2)
p("Short Stabs","Rhythm","tight","Short accents with ghost stabs: a dry, tight Latin-style comp.",e="R",co=.65,at=.0,de=.25,su=.0,rl=.12,ti=.4,tx=.4,rev=.1,pm="pat",pa=pt(4),bo=0)
p("Sync Pulse","Rhythm","syncopated","Syncopated pulse hits: a broken, dance-floor rhythm under a progression.",e="A",co=.5,re=.2,fe=.6,at=.0,de=.2,su=.0,rl=.15,dt=.45,cho=.25,dly=.25,rev=.2,pm="pat",pa=pt(5),bl=.4,bs=2)
p("Sixteenth Steady","Rhythm","relentless","Straight sixteenths: a steady rhythmic engine, like a sequenced chord riff.",e="A",co=.4,re=.3,fe=.6,at=.0,de=.15,su=.0,rl=.1,dt=.3,rev=.1,pm="pat",pa=pt(6),ag=.4,bo=0)
p("Ratchet Roll","Rhythm","stuttering","Chords with ratchet rolls at the end: a stuttering fill pattern.",e="F",co=.7,at=.0,de=.2,su=.0,rl=.2,ti=.6,tx=.4,dly=.3,rev=.2,pm="pat",pa=pt(7),bo=0)
# ---------------- Bass Band (8)
p("Full Band Root","Bass Band","solid","Chords with a root-note sub bass underneath: a complete band in one hand.",e="A",co=.5,at=.02,de=.4,su=.6,rl=.3,ti=.3,dt=.4,cho=.2,rev=.25,bo=1,bl=.7,bs=0,bm=0)
p("Octave Bass Band","Bass Band","driving","Chords with an octave-jumping bass: disco and dance-pop energy.",e="A",co=.5,at=.01,de=.3,su=.5,rl=.2,dt=.4,cho=.25,rev=.2,pm="pat",pa=pt(0),bo=1,bl=.65,bs=3,bm=2)
p("Key Bass Band","Bass Band","grounded","Chords with the bass playing the scale-key note: a modal, grounded feel.",e="R",co=.6,at=.0,de=.5,su=.4,rl=.3,ti=.4,tx=.3,cho=.2,rev=.25,bo=1,bl=.65,bs=1,bm=1)
p("Solo Bass Lines","Bass Band","melodic","The bass plays its own line over the chords: a moving bass for pop and jazz.",e="A",co=.55,at=.0,de=.4,su=.5,rl=.3,ti=.3,dt=.4,cho=.2,rev=.25,bo=1,bl=.7,bs=2,bm=3)
p("Pluck Bass Chords","Bass Band","tight","A plucked bass under short plucked chords: funk-pop rhythm section.",e="A",co=.45,re=.2,fe=.6,at=.0,de=.2,su=.0,rl=.2,dt=.35,rev=.15,bo=1,bl=.7,bs=2,bm=0)
p("Fat Bass Pads","Bass Band","heavy","A thick fat bass under a big pad: a wall of low-end for slow songs.",e="A",co=.45,at=.35,su=.85,rl=.5,dt=.6,sb=.4,cho=.3,rev=.35,bo=1,bl=.75,bs=3,bm=0)
p("Low Octave Piano","Bass Band","deep","A bass an octave lower than normal under reed keys: ballad left hand.",e="R",co=.55,at=.0,de=.5,su=.3,rl=.35,ti=.4,tx=.3,rev=.3,bo=1,bl=.6,bv=-1,bs=0,bm=0)
p("High Octave Bass","Bass Band","bright","A bass one octave higher under chords: lighter bass for acoustic-style tracks.",e="A",co=.55,at=.0,de=.4,su=.5,rl=.3,dt=.35,rev=.2,bo=1,bl=.55,bv=1,bs=2,bm=0)
# ---------------- Texture (8)
p("Frozen Lake","Texture","still","Cold, very slow FM drone with long reverb: stillness for ambient scenes.",e="F",co=.35,re=.2,at=.8,de=.9,su=.85,rl=.78,ti=.0,tx=.6,dt=.5,sb=.4,rev=.6,bo=0)
p("Fog Machine","Texture","breathing","Slowly breathing filter on a dark saw bed: a moving, ominous drone.",e="A",co=.25,re=.4,at=.7,su=.9,rl=.8,dt=.6,sb=.6,lf=.6,lr=.05,fla=.3,rev=.55,bo=0)
p("Deep Lake","Texture","deep","Sub-heavy FM bed with flanger: a deep, rolling underwater wash.",e="F",co=.4,re=.2,at=.35,de=.8,su=.6,rl=.75,ti=.0,tx=.6,sb=.5,fla=.3,rev=.6,bl=.4)
p("Distant Choir","Texture","distant","Soft, far-away choir tones in a big reverb: a halo behind other parts.",e="R",at=.6,de=.7,su=.7,rl=.8,ti=.1,dt=.5,tx=.4,vb=.15,ens=.4,rev=.7,co=.4,bo=0)
p("Radio Static Bed","Texture","grainy","Noisy, textured bed with high Texture and drive: lo-fi radio-like grit.",e="R",co=.6,at=.3,su=.8,rl=.4,ti=.6,dt=.7,tx=.9,drv=.3,rev=.25,bo=0)
p("Machine Hum","Texture","industrial","Low, buzzing drone with a bass pulse: a motor-like industrial bed.",e="A",co=.3,re=.35,at=.2,su=.95,rl=.4,ti=.8,dt=.2,sb=.8,drv=.35,trm=.4,rev=.15,bl=.5)
p("Slow Motion Bells","Texture","dreamlike","Bells slowed to a smeared wash: a dream-like background.",e="F",co=.6,at=.55,de=.8,su=.7,rl=.85,ti=.6,tx=.8,dt=.6,ens=.4,rev=.7,bo=0)
p("Orbit","Texture","circular","A pad with a moving phaser and tremolo: a slow, circling movement.",e="A",co=.5,re=.3,at=.5,su=.85,rl=.6,dt=.6,lf=.3,lr=.15,pha=.5,trm=.3,rev=.45,bo=0)
# ---------------- Genre (10)
p("Lo-fi Late Night","Genre","lo-fi","Dusty reed chords with tape wobble: the lo-fi hip hop starter.",e="R",co=.45,re=.1,at=.0,de=.5,su=.25,rl=.3,ti=.6,dt=.7,tx=.55,vb=.2,lr=.35,drv=.3,rev=.25,bo=1,bl=.5,bs=0,st=1)
p("Synthwave Cruise","Genre","retro","Chorused saws, gated feel and an octave bass: the night-drive starter.",e="A",co=.55,at=.1,su=.8,rl=.4,ti=.4,dt=.65,cho=.45,dly=.3,rev=.35,pm="pat",pa=pt(3),bo=1,bl=.6,bs=1,bm=2)
p("Neo-Soul Smoke","Genre","smooth","Smooth reed keys with extended voicings and slow chorus: late-night neo-soul.",e="R",co=.5,at=.0,de=.55,su=.4,rl=.45,ti=.3,dt=.3,tx=.2,cho=.35,trm=.2,rev=.35,st=1,bo=1,bl=.55,bs=0)
p("House Piano Stabs","Genre","bouncy","Short, bright piano-like stabs on the off-beat with a sub: classic house chords.",e="F",co=.8,at=.0,de=.25,su=.0,rl=.2,ti=.5,tx=.35,rev=.2,pm="pat",pa=pt(1),bo=1,bl=.6,bs=0)
p("Ambient Wash","Genre","floating","Long attack, long release and heavy reverb: a one-pad ambient starter.",e="A",co=.4,at=.75,de=.8,su=.85,rl=.85,dt=.6,ens=.5,rev=.7,bo=0)
p("Cinematic Rise","Genre","tense","A swelling filter, slow strings and a deep bass pulse for a trailer-style build.",e="A",co=.25,re=.25,fe=.85,at=.7,su=.9,rl=.6,dt=.7,ens=.5,rev=.5,bl=.5,bs=3)
p("Pop Chorus Piano","Genre","pop","Clean, bright FM keys with a soft bass: the ready pop-chorus chord sound.",e="F",co=.8,at=.0,de=.45,su=.3,rl=.35,ti=.4,tx=.4,cho=.25,rev=.3,bo=1,bl=.5,bs=0)
p("Gospel Church","Genre","uplifting","Big organ, full bass and ninths: a gospel-style church starter.",e="A",co=.85,at=.0,su=1.0,rl=.1,ti=.9,sb=.7,drv=.25,pha=.3,rev=.4,st=1,bo=1,bl=.6,bs=0)
p("Reggae Upstroke","Genre","skanking","Off-beat reed stabs with a deep sub: a reggae chord-and-bass starter.",e="R",co=.55,at=.0,de=.3,su=.1,rl=.15,ti=.5,tx=.4,dly=.35,rev=.2,pm="pat",pa=pt(1),bo=1,bl=.75,bv=-1,bs=0)
p("Jazz Comp","Genre","jazz","Mellow ninth chords on soft tines with a walking solo bass: a small-combo starter.",e="R",co=.5,at=.0,de=.5,su=.3,rl=.4,ti=.2,dt=.2,tx=.2,cho=.2,rev=.3,st=1,bo=1,bl=.6,bs=2,bm=3)
# ---------------- Utility (5)
p("Clean Sine Pad","Utility","pure","Plain, soft pad with no effects at all: a neutral base for layering.",e="A",co=.3,at=.2,su=.8,rl=.35,ti=.0,dt=.0,sb=.0,tx=.0,rev=.0,bo=0)
p("Dry Chords","Utility","dry","Short, dry chord hits with no reverb: for tracking on top of other parts.",e="A",co=.55,at=.0,de=.3,su=.3,rl=.2,ti=.4,dt=.3,rev=.0,bo=0)
p("Sub Anchor","Utility","low","Only the bass played, with a very soft chord on top: a low-end anchor.",e="A",co=.15,at=.0,su=.5,rl=.3,ti=.0,sb=.0,rev=.0,bo=1,bl=1.0,bs=0,bm=0)
p("Click Chord","Utility","tick","A very short, clicky chord for use as a rhythm or trigger source.",e="F",co=.9,at=.0,de=.1,su=.0,rl=.08,ti=.7,tx=.6,rev=.0,bo=0)
p("Hold Test Tone","Utility","steady","Flat sustained chord with no movement: for checking levels and tuning other gear.",e="A",co=.5,at=.0,su=1.0,rl=.1,ti=.0,dt=.0,sb=.0,tx=.0,rev=.0,bo=0)
seen=set()
for x in P:
    assert x["name"] not in seen, x["name"]; seen.add(x["name"]); assert len(x["name"])<=24, x["name"]
DEF = {"Engine":0.0,"Cutoff":.7,"Resonance":.1,"Attack":.1,"Decay":.4,"Sustain":.7,"Release":.35,"Filter Env":.3,"Timbre":.3,"Detune":.3,"Sub":.2,"Texture":.1,"LFO Rate":.3,"Vibrato":0.0,"LFO Filter":0.0,"Reverb":.2,"Delay":0.0,"Chorus":0.0,"Phaser":0.0,"Flanger":0.0,"Drive":0.0,"Tremolo":0.0,"Ensemble":0.0,"Play Mode":0.0,"Play Amount":.3,"Voicing":.5,"Chord Style":.5,"Single Notes":0.0,"Bass":1.0,"Bass Level":.6,"Bass Octave":.5,"Bass Mode":0.0,"Bass Sound":0.0,"Arp Rate":5/7,"Arp Gate":.5,"Swing":0.0,"Strum Direction":0.0}
used = sorted({l for x in P for l in x["values"]})
init = {l: round(DEF[l], 6) for l in used}
doc = {"app": "trellis", "categories": CATS, "init": init, "presets": P}
json.dump(doc, open(sys.argv[1], "w"), indent=1)
from collections import Counter
print(len(P), dict(Counter(x["category"] for x in P)))
