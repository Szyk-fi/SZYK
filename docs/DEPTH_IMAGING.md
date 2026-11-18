# Depth imaging with two TMF8828 sensors

What 3D imaging the Rove can really do with two ams OSRAM TMF8828 multizone time-of-flight sensors, what it cannot, and
what has to exist before any of it works on the device. Written for the owner and for whoever writes the firmware driver.

**Status today (read this first).** Nothing here runs on a Rove. The firmware gives the apps one closeness number per sensor
(`Input::hands`). The simulator has a clearly labelled **sensor model** (`src/zone_sim.rs`) that produces the zone grids a
TMF8828 would give, and the apps (`chisel`, and `vantage` in its depth mode) are built and tested on that model. Every
picture says `SIMULATED SENSOR MODEL` while it is on model data. Nothing was heard by ear, nothing was run on hardware,
the device's CPU was not measured, and the sensor model's noise and dropouts are an estimate from the datasheet, not a
measurement of a real part behind a real window.

The earlier plan (two ST VL53L1CX with a firmware that scans a region of interest) is replaced by this one. **No
firmware ROI scanning is needed any more**: the TMF8828 measures its own grid. What the firmware does need is a driver
(see "What the firmware has to do").

## The part

| | TMF8828 | Source |
|---|---|---|
| Zone grids | 3x3, 4x4, 3x6, 8x8 (the TMF8820 does 3x3 only, the TMF8821 3x3, 4x4, 3x6) | datasheet DS000693 v5-00, sec. 1, 7.4.1 |
| How 8x8 works | four time-multiplexed 4x4 measurements; the host reads four results per frame; needs its own firmware image | datasheet 1, 7.2, 8.4.1 |
| Field of view | 3x3: 33 x 32 degrees; 4x4 and 8x8: 41 x 52 (63 diagonal); 3x6: 33 x 60 (66 diagonal); per-zone angles are not tabulated (they follow from the SPAD optics) | datasheet 1.1, 7.4.1, 7.5.2 |
| Range | 10 mm to 5000 mm (3x3, grey 18 % in the middle 5000 mm at 350 lux; edge 4500, corner 4000); 8x8 grey 18 % in the middle: 2000 mm at 350 lux | datasheet 1.1, 7.4.2, fig. 34, 38 |
| Accuracy (long range, default, 550k pulses) | +-19 mm at 10 to 20 mm, +-10 mm at 20 to 50 mm, +-15 mm at 50 to 250 mm, +-10 mm at 250 to 333 mm, +-3 % beyond | datasheet 7.4.6 |
| Precision | +-(2 mm + 0.5 %) at 2 sigma, 350 lux | datasheet 7.4.5 |
| Short range mode | up to 1000 mm: +-10 mm at 10 to 20 mm, +-5 mm at 20 to 200 mm, +-2 % at 200 to 1000 mm (+-2.5 % in the corner zones); the maximum range drops by about half; needs a calibration per SPAD map | datasheet 7.4.5 |
| Frame time | 3x3: 6.1 / 32.2 / 230 ms at 50k / 550k / 4000k pulses; 3x6 and 4x4: 13 / 65 / 460 ms; 8x8: 26 / 129 / 920 ms. Default measurement period 33 ms, so 3x3 is 30 Hz and 4x4 is 15 Hz at the default. The datasheet gives 15 Hz as the 8x8 maximum, at 125k pulses | datasheet 6, 7.4.2 to 7.4.4, 8.5.1, fig. 28 |
| What a zone reports | the distance of the closest object and of the second closest, in 1 mm steps, with an 8-bit confidence; photon count, reference count, ambient and temperature; raw 24-bit histograms are available (HIST_DUMP) | datasheet 7.1, 7.4.7, 8.4 |
| Interface | I2C only: 100 kHz, 400 kHz or 1 MHz; default 7-bit address 0x41, changeable with CMD_I2C_SLAVE_ADDRESS (0x21). No SPI | datasheet 7.6, 8.2 |
| Enable and reset | EN (pin 9), active high; low forces shutdown and erases the sensor's memory. No separate reset pin; CMD_RESET (0xFE) is a software reset | datasheet 3.2, 8.2.3, 8.3.7 |
| Interrupt | INT (pin 4), open drain, active low; sources include a result ready and a histogram ready; wire to ground if unused | datasheet 3.2, 8.2.4 |
| Firmware at boot | the host downloads the sensor's firmware over I2C every power-up: 100 ms for the TMF8828 at 1 MHz; cold start to the first measurement 190 ms, warm start 60 ms. Application id 0x03, bootloader id 0x80. Calibration data must be loaded again after every power-up or reset | datasheet 5, 7.3, 7.4, 8.2 |
| Supply | VDD, VDDV and VDDC 2.7 to 3.3 V (3.0 V nominal); VIO 1.62 to 3.3 V; -30 to 70 degrees C | datasheet 3.2, 5 |
| Current | power down 2 uA, standby 8 uA, active ranging with the laser on 57 mA; 141 mW average at 3x3, 550k pulses, 30 Hz; 19 mW in low-power mode (50k pulses) | datasheet 5, 6 |
| Package | 12 pin OLGA, 2.0 x 4.6 x 1.4 mm; terminal pitch 0.82 mm, pad 0.5 x 0.35 mm; MSL 3; three reflow passes at most; peak 260 degrees C | datasheet 9.4, 10, 12.1 |
| Laser | Class 1, 940 nm class (the optical filter is 92 nm wide, centred on 940 nm); the system must not add lenses that concentrate the light | datasheet 5, 7.5, laser safety |
| Ambient light | 92 nm filter; ranges drop under halogen light (grey target in the middle: 3000 / 2000 / 1500 mm under 140 / 700 / 1400 lux, which is 1k / 5k / 10k lux of sunlight); the datasheet recommends the checkerboard SPAD maps (ids 11, 12) for bright light | datasheet 6, 7.4.2, 7.5.2 |

Per-zone footprint (my arithmetic from the fields above, not a datasheet figure): an 8x8 grid divides 52 x 41 degrees into zones about 6.5 x 5.1
degrees, which is **2.8 cm across at 25 cm and 5.7 cm across at 50 cm**; a 3x3 zone is about 11 degrees, 4.9 cm at 25 cm.

### Comparison in one line each

* **VL53L1CX with firmware ROI scanning (the earlier plan).** One 16 x 16 SPAD array, 27 degrees diagonal, one zone ranged at
  a time with the region of interest moved by the firmware: a 4x4 grid at 15 ms is about 3.5 scans a second and a 5x5 grid
  about 1.8, and a moving hand is torn across the scan. Cheaper in power and in the part, but it needs firmware that does not
  exist and it gives a far coarser, slower picture. Sources: ST UM2555, UM2510, the ST community thread on 3D topology.
* **ST VL53L8CX.** Native 4x4 or 8x8 zones, 65 degrees diagonal, up to 400 cm, up to 60 Hz (ST's page does not say in which
  mode; I did not verify the 8x8 rate), 6.4 x 3.0 x 1.75 mm. A real alternative to the TMF8828 with a wider field of view; not
  chosen. Source: ST product page.
* **TMF8828 x2 (the choice).** 8x8 at about 8 to 15 Hz per sensor, 52 x 41 degrees, a whole frame from one sensor
  with no firmware scanning, second-target output, short range mode that is more accurate in the 5 to 50 cm where a
  hand is. The cost: a 100 ms firmware download at boot per sensor, an I2C driver, 57 mA of laser current per sensor, and a
  cover window that must be calibrated for.

## What two of them give

Two sensors 16 cm apart (the owner's figure, not measured) at the left and right of the screen, each looking up out of the
device face. **They are not a stereo pair.** A time-of-flight sensor measures distance directly, so two of them do not
triangulate; they are two windows onto the space above the device.

* With the 52 degree axis along the line between them (an assumption: which way the part is turned decides this), each
  8x8 window is 11.7 cm wide at 12 cm height and 24 cm wide at 25 cm; the two windows touch at about **16 cm** height and
  overlap above it. Under about 16 cm there is a gap in the middle that neither sensor sees: a small hand centred exactly
  between them and very low can be invisible. (The old single-zone sensors needed 48 cm.) With the 41 degree axis along it,
  they touch at about 21 cm.
* Together they see roughly 16 columns by 8 rows above 16 cm, which is a **coarse depth image of the space over the device**,
  not of the room.
* Both light the same band at 940 nm; with overlapping windows each can see the other's laser. The part has a SYNC pin that
  switches the laser off within about 10 microseconds (datasheet 9.1.1), so time-multiplexing the two sensors is possible; nobody
  has tried it. Until someone measures it, treat interference above 16 cm as an unknown. The model does not model it.

## Ideas rated

"Now" would mean with the part and a driver. Nothing runs today. "Driver" means it needs the firmware work below. "Hardware" means
it needs something the board does not have.

| Idea | Verdict | Why |
|---|---|---|
| Hand height from many zones (steadier than one number) | **Driver** | median of the zones the hand fills; also gives presence with much less false triggering than a single beam |
| Hand tilt (roll and pitch) from a plane fitted to the zones | **Driver** | a flat hand fills 6 to 20 zones at 15 to 25 cm; the fit is good to a few degrees in the model; fingers and the thumb add scatter |
| Open against closed hand | **Driver**, as a proxy only | width of what is seen plus how rough the surface is; not a finger count. A fist hides in the gap if low and centred. Tuned on the model, unproven on skin |
| Sweep, push and pull gestures | **Driver** | velocity of the hand's centre over 3 or more frames at 8 to 15 Hz; a quick gesture lasts 0.3 s, so it is 3 to 5 frames |
| A relief of the hand as a spectrum (Chisel's SCULPT) | **Driver** | the silhouette across 16 columns by 8 rows is a real if coarse shape |
| A live 3D mesh, wireframe, point cloud, height map, contour map | **Driver** | these are pictures of the zones; nothing in them is invented, and the views mark zones with no return |
| Individual fingers | **No** | a 2.8 cm zone at 25 cm against fingers 1.5 to 2 cm wide: at best a gap between spread fingers shows as a dip; nothing tracks a finger |
| Two hands at once | **Driver** | each window holds one, as Vantage does; two hands in one window merge into one blob |
| Object outline by moving the object through the field | **Driver** | the SCAN view accumulates coarse cells while a thing passes; it is a smear, not a model |
| Scanning an object or a room by sweeping the device | **Hardware** | needs the device's own motion (an IMU) and there is none on the schematic (searched for LSM, ICM, BMI, MPU, LIS, ADXL and the like: nothing) |
| Room mapping, SLAM | **No** | 2 m reach on a grey wall at 8x8, no pose, and the lasers see one window each |
| Camera and depth fusion | **No**, there is no camera | `Rove_Mainboard/revb/README.md` lists the camera as dropped; the notes say the camera was scrapped |
| True stereo or disparity | **No** | the sensors measure range directly; the baseline adds nothing |
| Second target per zone (a hand over a table) | **Driver** | the part reports two distances per zone; the apps use the nearest only today |
| Raw histograms | **Driver**, heavy | 24-bit histograms exist (HIST_DUMP) but read slowly over I2C; no app needs them |

## What goes wrong (the limits, bluntly)

* **Minimum range.** 10 mm, with accuracy only +-19 mm below 20 mm. A hand on the glass is not measured.
* **Cover window and crosstalk.** The laser light reflected by the window leaks into the receiver. The ams optical design guide
  (PD001042) gives the limit for the 8x8 part as a system crosstalk between 320 and 6360 counts at 550k pulses, measured with
  nothing within 40 cm, and shows the crosstalk rising fast with glass thickness and air gap: 0.55 mm glass worked on their
  board, a 0.75 mm window with a 0.6 mm gap was predicted to fit, a 1.0 mm window was predicted to exceed the limit, and 0.7
  and 0.8 mm gaps with 0.75 mm glass exceeded it in zone 4. A rubber boot that is IR absorbing and not shiny is recommended.
  The part must be calibrated behind the **final** cover at 4M pulses with nothing near, and the calibration data loaded at every
  power-up. The model has a window return with a small residual when calibrated and a large one when not; both are estimates.
* **Ambient light.** Sunlight cuts the reach to 30 % (grey target) at 10k lux and raises the noise. For hands at 5 to 50 cm the
  reach is not the problem; the noise and the dropouts are, outdoors.
* **Reflectivity.** Dark sleeves, black gloves and dark skin return less. The model uses a reflectance of 0.45 for skin at 940 nm,
  an assumption.
* **Multipath.** A surface behind the hand, a shiny table or the glass can pull a reading. The part reports two targets per zone;
  the model reports one and blends surfaces within 30 mm of each other.
* **Edges.** The corner zones see less (grey target in the middle 5000 mm, edge 4500, corner 4000 mm) and are less accurate in
  short range mode.
* **8x8 tearing.** A hand that moves during one 8x8 frame is seen at four slightly different places (four captures). The model tears
  it the same way; which zones belong to which capture is my assumption.
* **Frame rate.** About 8 Hz for a full 8x8 at the default 550k pulses, up to 15 Hz at lower pulse counts and more noise. A 4x4 grid is 15 Hz and a
  3x3 30 Hz. A quick gesture is a handful of frames.
* **Power.** About 57 mA per sensor while the laser is on. Two sensors at 15 Hz are a real load on a handheld; the part's low-power mode
  exists. The device's own measurements are missing.
* **Orientation.** The datasheet's 41 x 52 and 33 x 60 degree fields have a long axis; which way it lies over the device depends on how the
  part is turned on the board. The model puts the long axis along the line between the sensors.

## What the firmware has to do

1. Power: both sensors on 3.0 to 3.3 V, VIO as the board uses; EN of each on its own GPIO (the schematic already has TOF1_XSHUT and
   TOF2_XSHUT nets).
2. Boot: hold both EN low, then for each in turn raise EN, download the firmware (about 100 ms at 1 MHz), load the calibration data,
   and give it a new I2C address (default 0x41), as the datasheet 9.1.1 describes. Both parts share the default address, so they
   must be brought up one at a time.
3. Measure: choose the grid (8x8 needs its own firmware image) and the number of pulses; start; on INT read the result (the 8x8 mode needs
   four reads per frame; the lower 2 bits of the result counter say which capture).
4. Hand over: build a `ZoneReading` (`src/zones.rs`: grid, mode, pulses, frame time, a sequence number that changes with every
   frame, a distance, a status and a confidence for each zone) and call `ControllerState::set_zones(side, Some(reading))`; call it with `None` if a sensor
   stops answering. `play_surface_input` already puts the readings into `Input::zones`, and the apps use them from there. No change to any app.
5. Keep sending the single number (`Input::hands`) as today, for the apps that use it.

## What was built on the model

* `src/zones.rs`: the grids, zone angles, frame time, the `ZoneReading` type and the geometry from a zone and a distance to a point.
* `src/zone_sim.rs`: the sensor model: a virtual hand (palm, four fingers, thumb), ball, cup and block, ray-cast through each zone's
  angles from each sensor, with the frame clock, range limit, ambient light, noise, a fixed per-zone offset, dropouts and the window
  crosstalk described above. 17 tests (geometry, the zone-to-side order, frame rate per grid, tearing in 8x8 only, noise, range,
  dropouts, the window, minimum range, determinism).
* `src/apps/chisel/`: the new app (see `docs/CHISEL.md`).
* `src/apps/vantage/`: Vantage uses the zone grids when they exist (`docs/VANTAGE.md`).

## Sources

* ams OSRAM, TMF8820/TMF8821/TMF8828 datasheet DS000693 v5-00 (SparkFun's copy: https://cdn.sparkfun.com/assets/0/d/8/3/a/TMF8828_datasheet.pdf). The sections
  cited above are its own. The pad layout figure (9.4, figure 151) is a picture and was not read here; check it before drawing the footprint.
* ams OSRAM, TMF882X optical design guide PD001042 4-00 (https://ams-osram.com/documents/20143/6015057/TMF882X_ODG_PD001042_4-00.pdf): the crosstalk limits and the glass and gap simulations
  (cited by slide).
* ams OSRAM, TMF882X host driver communication AN001015 and the TMF882X driver user guide: the command set (not re-read in full here).
* element14 community, "Time-of-flight imaging with the TMF8828 and a Pi Pico": one author's experience (good confidence on person-sized objects out to about 2.5 m; no frame rate quoted).
* ST, VL53L8CX product page, UM2555 (VL53L1X multiple zones), UM2510 (VL53L1X ULD driver), AN5231 (cover windows) and the ST community thread on 3D topology (the
  comparison lines about the earlier plan).
* In this repository: the KiCad schematics (the sensor nets and the absence of an IMU), `Rove_Mainboard/revb/README.md` (camera dropped).

## Figures to check on the first real hardware

The model's noise, dropout rate, the signal law, the per-zone offset, the 8x8 capture pattern, the orientation of the long axis, the 4x4 and 3x6 reach (only the 3x3 and
8x8 reaches are in the datasheet text I read), the open-hand proxy and the gesture thresholds are estimates. Replace them with measurements first.
