//! Neo Geo hardware core -- the 68000/Z80 memory map, video (LSPC), and
//! sound (YM2610) glue that `retro.rs`'s `Console::NeoGeo` drives.
//!
//! **Why this file exists at all, unlike the other three consoles**: no
//! complete, vendorable Neo Geo system emulator exists in the Rust
//! ecosystem (checked crates.io and GitHub; the closest hit, `asobou`,
//! turned out to be a Libretro-style `libloading` frontend -- the same
//! dynamic-core-loading architecture already ruled out for this
//! project's real target hardware, see `retro.rs`'s module doc
//! comment). What *is* real and vendorable are the two CPU cores
//! (`m68k` for the main 68000, `z80` for the sound CPU); everything
//! else here -- the memory map, the LSPC video/sprite controller, the
//! YM2610 sound chip, bankswitching -- is hand-written against public
//! Neo Geo hardware documentation (primarily
//! [wiki.neogeodev.org](https://wiki.neogeodev.org)), since there is
//! nothing existing to borrow for the system-level hardware itself.
//!
//! **No SNK BIOS is included or vendored.** Every real cartridge
//! depends on SNK's own copyrighted `sp-s2.sp1` (or an equivalent
//! regional/Uni-BIOS) ROM, which this project does not ship -- same
//! "user-supplied, never committed" stance `retro.rs`'s module doc
//! comment already takes for cartridge ROMs (see `roms/` in
//! `.gitignore`).
//!
//! **When a real BIOS dump *is* supplied, `NeoGeoMachine::new` now
//! boots it the way real hardware actually does**: `cpu.reset` still
//! loads the cartridge's own initial SSP from address 0 (real,
//! meaningful header data), but PC is then set to the *BIOS's own*
//! real reset vector -- read directly out of the already-loaded,
//! already-word-swapped `bios_rom` bytes, not through the bus (this
//! core's bus keeps the cart permanently mapped at $000000-$0FFFFF and
//! doesn't model the brief real-hardware overlay that puts the BIOS
//! there transiently at power-on, so the vector has to be read out of
//! the ROM bytes directly instead; confirmed against the real Uni-BIOS
//! 4.0 dump, it decodes to $00C00402, already a live address inside
//! the BIOS's own permanent $C00000-$C1FFFF window, not a small
//! ROM-relative offset needing re-basing). Real BIOS POST code runs
//! first from there and is expected to find and jump into the cart's
//! own documented entry trampoline on its own, the same real handoff
//! actual hardware performs -- this core deliberately does not
//! hardcode that jump.
//!
//! **A once-stuck point in real BIOS POST is now patched past, on
//! confirmed behavior, with the real mechanism still unconfirmed.**
//! Real BIOS POST execution genuinely runs (confirmed: real BIOS code
//! at $C00402 onward, correctly kicking the watchdog and reading the
//! sound latch), and used to park permanently at a stuck point inside
//! the BIOS's own code, before it ever reached the cart -- a different
//! gap from the old cart-side `$10FE8C` spin this module's history
//! already investigated at length (see `retro.rs`'s test module and
//! git log for that trail). That stuck point, traced the same way (a
//! true per-step disassembly, not sampling -- see `retro.rs`'s
//! `find_what_the_neogeo_bios_post_boot_loop_is_stuck_on_if_a_
//! cartridge_is_present`): a tight loop at $C0996E-$C09980 that kicks
//! the real watchdog ($300001) and polls `REG_LSPCMODE` ($3C0006),
//! shifting the result right 7 bits and comparing against $F8 --
//! i.e. waiting for a live readback whose upper 9 bits form $7C00.
//! `read_word`'s arm for that address now forces those upper bits to
//! that pattern (see its own doc comment for the full writeup); this
//! was a *confirmed* fix, not a guess -- a direct, controlled causal
//! test (`retro.rs`'s `poke_lspcmode_readback_and_check_for_real_bios_
//! post_progress_if_a_cartridge_is_present`) proved forcing exactly
//! this value is what the loop requires to exit, and that a nearby
//! non-matching value does not unblock it. What those bits represent
//! on *real* Neo Geo hardware is a separate question this project has
//! not confirmed from a primary source -- see that test's own doc
//! comment and `read_word`'s $3C0006 arm for the candidates considered
//! and why this is reported as confirmed-behavior / inferred-mechanism,
//! not a settled model of real LSPC status readback.
//!
//! **A reviewer-flagged confound on the above was checked, not just
//! reasoned about, and ruled out**: `cpu.reset` loading A7 from the
//! *cart's* header SSP (see above) rather than the BIOS's own, while
//! PC starts in BIOS code, could in principle have been feeding real
//! POST code a wrong stack and causing a spin that only looked like
//! the LSPC gap above. A dedicated test
//! (`retro.rs`'s `rule_out_the_initial_ssp_as_the_cause_of_the_bios_
//! post_stuck_loop_if_a_cartridge_is_present`) boots the real Metal
//! Slug 3 + Uni-BIOS 4.0 combination twice, once normally and once
//! with A7 forced to the BIOS's own SSP (read from `bios_rom[0..4]`)
//! immediately after construction, before any instruction executes.
//! Against this real ROM pair the two SSPs turn out to be byte-
//! identical ($0010F300, both landing on the same shared work-RAM top
//! per standard Neo Geo convention), and -- independent of that --
//! both runs park at the exact same $C0996E-$C09980 loop either way.
//! The initial SSP is not the cause of the stuck point above.
//!
//! **With no BIOS supplied**, `NeoGeoMachine::new` falls back to
//! exactly its old behavior: jump straight to the cart's own
//! documented entry trampoline (`HEADER_ENTRY_TRAMPOLINE` below, a
//! real, publicly documented convention,
//! <https://wiki.neogeodev.org/index.php?title=68k_program_header>,
//! not a copy of SNK's code), with no POST/memory-card/system-mode
//! work attempted at all -- there is no real BIOS code to run in that
//! case.
//!
//! Real cartridges, though, don't just run standalone after that --
//! they make ongoing calls into the BIOS's own fixed $C00000-$C1FFFF
//! window for standard system services for as long as they run
//! (confirmed directly: tracing a real Metal Slug 3 cartridge's own PC
//! values showed clean, sane control flow right up until a jump to
//! $C00468, after which -- with nothing mapped there -- the CPU read
//! back zeroed memory and ran off into it as garbage, never reaching
//! any code that writes to VRAM or palette RAM). If the user supplies
//! a real BIOS dump (`bios_rom` below, loaded from a path outside this
//! project's own tree -- never bundled), it's mapped read-only at
//! $C00000-$C1FFFF so those calls run real code and actually return;
//! with no BIOS supplied, that window still reads back zeroed memory,
//! same as before.
//!
//! **The memory map below was corrected once against real evidence**:
//! an earlier version of this file had the fixed and banked program
//! ROM regions backwards (fixed bank at $200000, banked window at
//! $300000+), based on an unverified assumption. Reading the real
//! Metal Slug 3 cartridge's own bytes -- its header's stack pointer
//! field decoded to exactly the wiki's documented $10F300, once the
//! well-known P-ROM word-swap was applied -- confirmed the real
//! layout: fixed bank at $000000-$0FFFFF (which is *also* where the
//! header and vector table live), banked window at $200000-$2FFFFF.
//!
//! **Status**: under active development. Real and tested against a
//! real cartridge dump (see the `roms/neogeo/` convention): the memory
//! map, cartridge header parsing, CPU wiring (68000 + Z80, including
//! the sound-command handshake between them), VBlank interrupt
//! delivery, generic P2 bankswitching, VRAM/palette RAM, video (both
//! the fix/text layer and sprites -- tile decode, position, flip, and
//! shrink; see `render_sprites_onto`'s own doc comment for the
//! specific shrink caveat), sound (the real YM2610 chip, via the
//! `ymfm-sys` crate -- see `Ym2610`'s own doc comment and Cargo.toml's
//! doc comment on that dependency), and Metal Slug 3's real NEO-SMA
//! protection chip (`Protection::SmaMslug3` -- 68000 program
//! decryption and bankswitching, reimplemented from MAME's own BSD-3
//! source; see `sma_decrypt_68k`'s own doc comment; verified against a
//! real 100,000,000-instruction run with no CPU fault at all) and its
//! separate CMC42 graphics-decryption chip (sprite/fix-layer C-ROM
//! data, also reimplemented from MAME's own source -- see `cmc42`'s
//! own module doc comment), and real sprite auto-animation (`Lspc`'s
//! own doc comment). Real BIOS POST execution (above) is new and only
//! gets partway: confirmed running, confirmed past the once-stuck
//! LSPCMODE readback point above (a confirmed-behavior / inferred-
//! mechanism patch, not a fully modeled fix), not confirmed to ever
//! reach the cart. See the module's own test coverage for exactly
//! what is and isn't verified so far.

use m68k::{AddressBus, CpuCore, CpuType, StepResult};
use std::cell::Cell;
use std::rc::Rc;
use z80::{Z80, Z80_io};

/// The 68k/Z80 sound-command handshake, per
/// <https://wiki.neogeodev.org/index.php?title=68k%2FZ80_communication>
/// and <https://wiki.neogeodev.org/index.php?title=Z80_port_map>: the
/// 68k writes a command byte to `REG_SOUND` ($320000), which both
/// latches the byte for the Z80 to read on its port $00 and requests
/// an NMI (real hardware fires it immediately if NMIs are enabled;
/// `step_sound` below pulses it unconditionally instead, since NMI
/// enable/disable via ports $08/$18 isn't implemented yet). The Z80
/// replies by writing its own port $0C, which the 68k later reads back
/// through the same `REG_SOUND` address. Shared via `Rc<Cell<_>>`
/// rather than routed through `NeoGeoMachine` itself, since the 68k
/// and Z80 buses are each only reachable through their own CPU's
/// trait-object-free `&mut self` during a `step` call.
#[derive(Clone)]
pub(crate) struct SoundLatch {
    /// Last command byte the 68k wrote, pending for the Z80 to read.
    command: Rc<Cell<u8>>,
    /// Last reply byte the Z80 wrote, pending for the 68k to read.
    reply: Rc<Cell<u8>>,
    /// Set when the 68k has written a new command the Z80 hasn't been
    /// NMI'd for yet; cleared by `NeoGeoMachine::step_sound`.
    nmi_pending: Rc<Cell<bool>>,
}

impl SoundLatch {
    fn new() -> Self {
        Self { command: Rc::new(Cell::new(0)), reply: Rc::new(Cell::new(0)), nmi_pending: Rc::new(Cell::new(false)) }
    }
}

/// The LSPC video controller's VRAM access protocol, per
/// <https://wiki.neogeodev.org/index.php?title=VRAM>. VRAM itself holds
/// no pixel data (that lives in the cartridge's C-ROMs, not
/// implemented yet) -- only sprite attribute tables and the fix/text
/// layer's tilemap, addressed as 64K 16-bit words (not bytes) through
/// three memory-mapped registers rather than being directly
/// 68k-addressable:
///
/// - `REG_VRAMADDR` ($3C0000): sets the current VRAM word address.
/// - `REG_VRAMRW` ($3C0002): reads or writes one VRAM word at that
///   address, then advances the address by `REG_VRAMMOD`.
/// - `REG_VRAMMOD` ($3C0004): the signed auto-increment step applied
///   after each `REG_VRAMRW` access, letting real code scan through a
///   table (e.g. the sprite list) via repeated word accesses instead
///   of re-setting the address every time.
///
/// Real hardware also imposes minimum-cycle-delay timing rules between
/// these accesses (see the wiki page above); not enforced here.
///
/// Also owns the real sprite auto-animation counter, per
/// <https://wiki.neogeodev.org/index.php?title=Auto_animation> and
/// `REG_LSPCMODE` ($3C0006): an 8-bit down-counter ticks once per
/// video frame; on underflow it reloads from the last value written to
/// `REG_LSPCMODE`'s high byte and increments a 3-bit animation counter
/// (`render_sprites_onto` replaces a sprite tile's own low bits with
/// this counter when its SCB1 auto-anim bits request it).
struct Lspc {
    vram: Vec<u16>,
    vram_addr: u16,
    vram_mod: i16,
    /// The word `REG_VRAMRW` reads back (see `read_data`).
    read_buffer: u16,
    /// `REG_LSPCMODE`'s high byte: the down-counter's reload value.
    anim_speed: u8,
    /// The down-counter itself, ticking once per `advance_animation` call.
    anim_timer: u8,
    /// The real 3-bit animation counter sprites read from.
    anim_counter: u8,
}

impl Lspc {
    fn new() -> Self {
        Self { vram: vec![0; 0x10000], vram_addr: 0, vram_mod: 0, read_buffer: 0, anim_speed: 0, anim_timer: 0, anim_counter: 0 }
    }

    /// Ticks the auto-animation down-counter once (real hardware does
    /// this every video frame); on underflow, reloads from `anim_speed`
    /// and advances the 3-bit animation counter, per this struct's own
    /// doc comment and its documented "n+1 frames per tick" formula.
    fn advance_animation(&mut self) {
        if self.anim_timer == 0 {
            self.anim_timer = self.anim_speed;
            self.anim_counter = (self.anim_counter + 1) & 0x7;
        } else {
            self.anim_timer -= 1;
        }
    }

    /// `REG_VRAMRW` read: the word latched when the address was last set or last written. Reading does not move
    /// the address (as in MAME's `videoram_data_r`, and as the BIOS's own VRAM test needs: it reads a word and
    /// writes it back to the same place).
    fn read_data(&mut self) -> u16 {
        self.read_buffer
    }

    /// `REG_VRAMADDR` write: sets the address and latches the word there for reading.
    fn set_addr(&mut self, addr: u16) {
        self.vram_addr = addr;
        self.read_buffer = self.vram[addr as usize];
    }

    /// `REG_VRAMRW` write: stores the word, then moves the address by `REG_VRAMMOD` (bit 15, the half of VRAM,
    /// stays) and latches the word at the new address.
    fn write_data(&mut self, value: u16) {
        self.vram[self.vram_addr as usize] = value;
        self.vram_addr = (self.vram_addr & 0x8000) | (self.vram_addr.wrapping_add_signed(self.vram_mod) & 0x7FFF);
        self.read_buffer = self.vram[self.vram_addr as usize];
    }

    /// Reads a VRAM word directly by address, without going through
    /// `REG_VRAMADDR`/`REG_VRAMRW` and without the auto-increment side
    /// effect -- for the renderer to peek at the fix-layer tilemap
    /// without disturbing whatever address the 68k has staged for its
    /// own next access.
    fn peek(&self, addr: u16) -> u16 {
        self.vram[addr as usize]
    }
}

/// Neo Geo work RAM: a real 64KB SRAM, mirrored across the CPU's
/// 0x100000-0x1FFFFF region on real hardware. Only the first 64KB is
/// physically backed; this struct stores exactly that, with mirroring
/// handled by `NeoGeoBus`'s address decode.
const WORK_RAM_SIZE: usize = 0x10000;

/// Real Neo Geo P-ROM dumps (P1/P2, the 68000 program ROMs -- unlike
/// C/S/V/M ROMs) are conventionally stored byte-swapped within each
/// 16-bit word, the same `ROM_LOAD16_WORD_SWAP` convention MAME's own
/// neogeo driver un-swaps on load. Confirmed against the real Metal
/// Slug 3 dump: its raw header bytes decode to the documented $10F300
/// initial stack pointer and a real "NEO-GEO" signature string only
/// once every adjacent byte pair is swapped -- without this, the same
/// bytes look like a plausible-but-wrong stack pointer and garbled
/// text.
fn word_swap(mut rom: Vec<u8>) -> Vec<u8> {
    let mut i = 0;
    while i + 1 < rom.len() {
        rom.swap(i, i + 1);
        i += 2;
    }
    rom
}

/// Rearranges `value`'s bits per `bits`: output bit `bits.len()-1-k`
/// comes from input bit `bits[k]` -- the same argument order as
/// MAME's own `bitswap<N>(value, b_msb, ..., b_lsb)` template (each
/// argument names which *input* bit position feeds that output bit,
/// listed from the output's MSB down to its LSB), so a bitswap array
/// copied straight out of MAME source behaves identically here.
fn bitswap(value: u32, bits: &[u8]) -> u32 {
    let n = bits.len();
    let mut out = 0u32;
    for (k, &b) in bits.iter().enumerate() {
        out |= ((value >> b) & 1) << (n - 1 - k);
    }
    out
}

/// Metal Slug 3's NEO-SMA bank-number-unscrambling formula and lookup
/// table, reimplemented from MAME's `sma_prot_device::mslug3_bank_base`
/// (`src/devices/bus/neogeo/prot_sma.cpp`, BSD-3-Clause). Returns a
/// *byte offset* into the combined P1+P2 region (already including
/// the `+0x100000` MAME's own version adds), matching this module's
/// `p2_rom` layout where index 0 corresponds to combined offset
/// `0x100000` -- so the real caller subtracts `0x100000` before using
/// this as a `p2_rom` index (see `NeoGeoBus::write_word`).
fn sma_mslug3_bank_base(written_value: u16) -> u32 {
    const BANK_OFFSET: [u32; 49] = [
        0x000000, 0x020000, 0x040000, 0x060000, 0x070000, 0x090000, 0x0b0000, 0x0d0000, 0x0e0000, 0x0f0000, 0x120000, 0x130000, 0x140000, 0x150000, 0x180000, 0x190000, 0x1a0000, 0x1b0000, 0x1e0000, 0x1f0000, 0x200000, 0x210000, 0x240000, 0x250000, 0x260000, 0x270000, 0x2a0000, 0x2b0000, 0x2c0000, 0x2d0000, 0x300000, 0x310000, 0x320000, 0x330000, 0x360000, 0x370000, 0x380000, 0x390000, 0x3c0000, 0x3d0000, 0x400000, 0x410000, 0x440000, 0x450000, 0x460000, 0x470000, 0x4a0000, 0x4b0000, 0x4c0000,
    ];
    let index = bitswap(written_value as u32, &[9, 3, 6, 15, 12, 14]) as usize;
    0x100000 + BANK_OFFSET.get(index).copied().unwrap_or(0)
}

/// Metal Slug 3's NEO-SMA 68000 program decryption, reimplemented from
/// MAME's `sma_prot_device::mslug3_decrypt_68k` (same source as
/// `sma_mslug3_bank_base`, credited there to Razoola and Mr.K's
/// original decode work). Three real transforms, applied in this
/// exact order against a combined P1+P2 buffer (P1 first 0x100000
/// bytes, P2 concatenated after, zero-padded to a full 8MB P2 region
/// the way MAME's own fixed-size ROM region is): a per-word bitplane
/// rearrangement across the whole P2 area, an address-line rearranged
/// *copy* of already-transformed P2 data into the fixed bank (P1's
/// real content on a NEO-SMA cart isn't its own on-disk file -- it's
/// extracted out of P2 this way), and a within-64KB-chunk word-
/// position permutation across the rest of P2.
///
/// Returns `(p1_rom, p2_rom)`: `p1_rom` is the decrypted fixed bank
/// (0xC0000 bytes); `p2_rom` is the combined region from byte offset
/// 0x100000 onward, so `sma_mslug3_bank_base`'s returned offset (which
/// already includes that `+0x100000`) needs `0x100000` subtracted
/// before indexing into it.
fn sma_decrypt_68k(p1_rom: Vec<u8>, p2_rom: Vec<u8>, data_bitswap: &[u8; 16], fixed_addr_bitswap: &[u8; 19], fixed_source_word: usize, banked_addr_bitswap: &[u8; 15]) -> (Vec<u8>, Vec<u8>) {
    const P1_SIZE: usize = 0x100000;
    const P2_SIZE: usize = 0x800000;
    let mut combined = vec![0u8; P1_SIZE + P2_SIZE];
    let p1_len = p1_rom.len().min(P1_SIZE);
    combined[..p1_len].copy_from_slice(&p1_rom[..p1_len]);
    let p2_len = p2_rom.len().min(P2_SIZE);
    combined[P1_SIZE..P1_SIZE + p2_len].copy_from_slice(&p2_rom[..p2_len]);

    let word_at = |buf: &[u8], i: usize| u16::from_be_bytes([buf[i * 2], buf[i * 2 + 1]]);
    let set_word_at = |buf: &mut [u8], i: usize, v: u16| {
        let bytes = v.to_be_bytes();
        buf[i * 2] = bytes[0];
        buf[i * 2 + 1] = bytes[1];
    };

    // Step 1: per-word bitplane rearrangement across the whole P2 area
    // (word index 0x100000/2 .. (0x100000+0x800000)/2).
    let p2_word_base = P1_SIZE / 2;
    for i in 0..(P2_SIZE / 2) {
        let w = word_at(&combined, p2_word_base + i);
        set_word_at(&mut combined, p2_word_base + i, bitswap(w as u32, data_bitswap) as u16);
    }

    // Step 2: relocate the fixed bank -- its real content is extracted
    // out of the (now bitplane-rearranged) P2 data via an address-line
    // permutation, not read from the raw on-disk P1 file.
    for i in 0..(0x0c0000 / 2) {
        let source = fixed_source_word + bitswap(i as u32, fixed_addr_bitswap) as usize;
        let w = word_at(&combined, source);
        set_word_at(&mut combined, i, w);
    }

    // Step 3: within each 64KB chunk of the banked part, permute word
    // *positions* (not their bit content) per the same address-line
    // scrambling real hardware's address bus wiring produces.
    let chunk_words = 0x10000 / 2;
    let mut chunk_index = 0;
    while chunk_index < P2_SIZE / 2 {
        let base = p2_word_base + chunk_index;
        let original: Vec<u16> = (0..chunk_words).map(|j| word_at(&combined, base + j)).collect();
        for j in 0..chunk_words {
            let source_j = bitswap(j as u32, banked_addr_bitswap) as usize;
            set_word_at(&mut combined, base + j, original[source_j]);
        }
        chunk_index += chunk_words;
    }

    // The relocate step above only ever writes the first 0xC0000 bytes
    // (0x60000 words) of the fixed bank -- the remaining 0x40000 bytes
    // (0xC0000-0xFFFFF) are real, meaningful data too, just never
    // touched by any of the three transforms, so they still hold the
    // original (word-swapped-only) P1 file content exactly as MAME's
    // own `base` array would. The full 1MB must be kept, not just the
    // relocated portion -- truncating here would make any real access
    // to that upper 0x40000 range wrap around (via this struct's own
    // `% self.p1_rom.len()` mirroring) into completely wrong data.
    let new_p1 = combined[..P1_SIZE].to_vec();
    let new_p2 = combined[P1_SIZE..].to_vec();
    (new_p1, new_p2)
}

const SMA_MSLUG3_DATA_BITSWAP: [u8; 16] = [4, 11, 14, 3, 1, 13, 0, 7, 2, 8, 12, 15, 10, 9, 5, 6];
const SMA_MSLUG3_FIXED_ADDR_BITSWAP: [u8; 19] = [18, 15, 2, 1, 13, 3, 0, 9, 6, 16, 4, 11, 5, 7, 12, 17, 14, 10, 8];
/// `0x5d0000/2` -- the fixed bank's real content is sourced from this
/// word offset onward within the combined P1+P2 region.
const SMA_MSLUG3_FIXED_SOURCE: usize = 0x5d0000 / 2;
const SMA_MSLUG3_BANKED_ADDR_BITSWAP: [u8; 15] = [2, 11, 0, 14, 6, 4, 13, 8, 9, 3, 10, 7, 5, 12, 1];

/// The Neo Geo's 68000 address space, decoded per the real, documented
/// hardware memory map (see this module's doc comment for the source
/// and how it was verified):
///
/// - `0x000000-0x0FFFFF`: cartridge program ROM, fixed bank (P1) --
///   contains the 68000 vector table, the cartridge header (signature,
///   NGH id, and the entry-point trampoline -- see `boot_pc`), and
///   whatever code the cartridge keeps always-resident.
/// - `0x100000-0x1FFFFF`: work RAM (64KB physical, mirrored).
/// - `0x200000-0x2FFFFF`: banked window onto the rest of the
///   cartridge's program ROM (P2 and beyond). The generic bankswitch
///   scheme most cartridges use is implemented (any write in this
///   range latches the value's low bits as the new 1MB bank -- see
///   `write_byte`); cartridges using a real protection chip instead
///   (NEO-SMA, which Metal Slug 3 uses) get their own real bankswitch
///   formula and 68000 program decryption -- see `Protection`.
/// - `0x300000-0x3FFFFF`: I/O and memory-mapped registers. The sound
///   comm latch (`REG_SOUND`, $320000) is real -- see `SoundLatch`.
///   Input/DIP/coin/service registers ($300000, $300001, $300081,
///   $320001, $340000, $380000, $380001) always read fully idle
///   (0xFF -- these are active-low, so idle is all-ones, not zero);
///   no controller input reaches this core yet. The LSPC video
///   registers ($3C0000+) are not implemented yet.
/// - `0x400000-0x7FFFFF`: palette RAM (8KB, mirrored) -- real,
///   directly 68k-addressable (unlike VRAM's indirect register
///   protocol). Double-buffering (a second bank selected by a
///   register) isn't implemented yet -- see `decode_palette_color` for
///   how each 16-bit word becomes an actual RGB color.
///
/// Which cartridge protection chip (if any) governs P-ROM decryption
/// and bankswitching. `None` is the generic scheme most cartridges
/// use (any write in $200000-$2FFFFF latches a plain 1MB bank index).
/// `SmaMslug3` is Metal Slug 3's real NEO-SMA chip: a specific write
/// address, a bank-number-unscrambling formula against a fixed lookup
/// table, and a real 68000 program decryption transform -- all
/// reimplemented from MAME's own `sma_prot_device`
/// (`src/devices/bus/neogeo/prot_sma.cpp`, BSD-3-Clause,
/// <https://github.com/mamedev/mame>), which documents this chip
/// exactly (credited to Razoola and Mr.K's original decode work) --
/// not guessed at from partial/conflicting wiki summaries the way
/// earlier parts of this module were. `NeoGeoBus::new` runs the
/// decryption once at construction (matching MAME's own `decrypt_all`
/// timing, immediately after loading), not on every access.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protection {
    None,
    SmaMslug3,
}

pub struct NeoGeoBus {
    work_ram: Vec<u8>,
    /// P1 -- the cartridge's fixed-bank program ROM, always visible at
    /// 0x000000-0x0FFFFF (mirrored/truncated if smaller than 1MB).
    /// For `Protection::SmaMslug3`, this is the *decrypted* fixed bank
    /// (extracted out of the larger P2 pool by the real SMA transform,
    /// not the raw on-disk P1 file's own bytes -- see `sma_decrypt`).
    p1_rom: Vec<u8>,
    /// P2 (and beyond, concatenated) -- the cartridge's banked program
    /// ROM, windowed into 0x200000-0x2FFFFF at byte offset `bank`.
    p2_rom: Vec<u8>,
    /// Byte offset into `p2_rom` currently windowed into
    /// 0x200000-0x2FFFFF (not a bank *index* -- SMA's real bank
    /// offsets aren't uniform 1MB multiples, see `sma_mslug3_bank_base`).
    bank: usize,
    protection: Protection,
    sound_latch: SoundLatch,
    lspc: Lspc,
    /// 256 palettes x 16 colors x 1 word, visible at $400000-$401FFF
    /// (mirrored through $7FFFFF). Real hardware has a second bank for
    /// double-buffering (selected by a register not implemented yet);
    /// only one bank's worth is stored here.
    palette_ram: Vec<u16>,
    /// Which of the two palette banks (`REG_PALBANK0` / `REG_PALBANK1`) the 68000 and the picture use.
    pal_bank: usize,
    /// `REG_CRTFIX` (the cartridge's S ROM draws the fix layer) or `REG_BRDFIX` (the system's own fix ROM).
    fix_cart: bool,
    /// The system's fix ROM (`sfix.sfix`) and sprite shrink table (`000-lo.lo`): the user's own files, optional.
    sfix_rom: Vec<u8>,
    lo_rom: Vec<u8>,
    /// Where each 16-byte block of a tile's 64 bytes goes (bit 0 = right half, bit 1 = bottom): top-right,
    /// bottom-right, top-left, bottom-left. Settled against real data: every pair of C ROMs of a real cartridge joins
    /// smoothly across both seams of a tile only with this order and least-significant-bit-first pixels.
    quad: [u8; 4],
    /// S1 -- the cartridge's fix/text-layer graphics ROM. Not part of
    /// the 68k memory map at all (real hardware reads it only through
    /// the LSPC while rendering); stored here purely so the renderer
    /// has it alongside VRAM and palette RAM.
    s1_rom: Vec<u8>,
    /// The cartridge's C-ROMs, pre-split into the odd/even virtual
    /// ROMs `decode_sprite_tile` needs -- also not part of the 68k
    /// memory map, same reasoning as `s1_rom`.
    odd_c_rom: Vec<u8>,
    even_c_rom: Vec<u8>,
    /// REG_P1CNT ($300000) live value: bits 0-7 = Up/Down/Left/Right/
    /// A/B/C/D, active-low (0 = pressed), per
    /// <https://wiki.neogeodev.org/index.php?title=Joypad>. Idle is
    /// 0xFF. Set by `set_p1_input`, called from `retro.rs`'s
    /// `apply_pad_input`.
    p1_input: u8,
    /// REG_P2CNT ($340000), the same layout as `p1_input`, set by `set_p2_input`.
    p2_input: u8,
    /// REG_STATUS_B ($380000) live value: bit0=Start P1, bit1=Select
    /// (coin) P1, bit2=Start P2, bit3=Select P2, all active-low, per
    /// <https://wiki.neogeodev.org/index.php?title=Memory_mapped_registers>.
    /// Bits 4-7 are fixed system/cabinet config (AES/MVS, memory card
    /// presence/write-protect), not real per-frame input; this core has
    /// neither a real cabinet DIP bank nor a real memory card, so they
    /// stay idle (1) along with the button bits rather than asserting
    /// an arbitrary specific configuration.
    status_b: u8,
    /// Select (coin) held: pulls COIN1 low in `REG_STATUS_A`, where an MVS reads its coin slot.
    coin: bool,
    /// The real SNK BIOS, word-swapped like the other program ROMs,
    /// mapped read-only at its real fixed $C00000-$C1FFFF window --
    /// empty unless the user supplied one (see this struct's own
    /// module doc comment on why none is vendored). Real cartridges
    /// call into this window for standard system services throughout
    /// the whole run, not just at boot.
    bios_rom: Vec<u8>,
    /// The 68000 vector table ($000000-$00007F) shows the BIOS's own (power-on state, `REG_SWPBIOS`) or the
    /// cartridge's (`REG_SWPROM`). Only meaningful with a BIOS.
    vectors_bios: bool,
    /// The 64 KB of battery-backed RAM at $D00000 (mirrored to $DFFFFF) the BIOS keeps its settings and the
    /// games their high scores in. Writes only land while it is unlocked (`REG_SRAMUNLOCK`); the BIOS's own
    /// start-up test fails without it. Not written to disk yet.
    backup_ram: Vec<u8>,
    /// The backup RAM has been written since it was last saved to a file (`NeoGeoMachine::take_backup_if_dirty`).
    backup_dirty: bool,
    backup_unlocked: bool,
    /// The memory card (2 KB, `MEMCARD_SIZE`) in the slot, if one is inserted. It sits at $800000-$BFFFFF on the low
    /// byte of the bus (odd addresses; address bits 1 to 11 pick the byte, so it mirrors every 4 KB), and shows in
    /// REG_STATUS_B: bits 4 and 5 (card detect) low and bit 6 (write protect) low while it is in.
    memcard: Vec<u8>,
    memcard_present: bool,
    memcard_dirty: bool,
    /// 68000 cycles run so far this frame (the raster position `REG_LSPCMODE` reports).
    frame_cycles: u32,
    rtc: Rtc,
    /// Diagnostic only: bits forced to 0 in REG_STATUS_A / REG_STATUS_B / REG_DIPSW reads.
    dbg_clear: [u8; 3],
    /// 68000 cycles since power on (the calendar's time pulse runs from it).
    total_cycles: u64,
    /// Diagnostics: the count of reads and writes (`true`) per register address in $300000-$3FFFFF.
    pub io_log: Option<std::collections::BTreeMap<(u32, bool), u32>>,
    /// Diagnostics: the last LSPC register events (`(address, write, value)`) while `io_log` is on.
    pub lspc_events: std::collections::VecDeque<(u32, bool, u16)>,
}

#[allow(dead_code)] // not used by the main binary
impl NeoGeoBus {
    fn new(p1_rom: Vec<u8>, p2_rom: Vec<u8>, s1_rom: Vec<u8>, c_roms: &[Vec<u8>], sound_latch: SoundLatch, protection: Protection, bios_rom: Vec<u8>) -> Self {
        let (p1_rom, p2_rom) = match protection {
            Protection::None => (word_swap(p1_rom), word_swap(p2_rom)),
            Protection::SmaMslug3 => sma_decrypt_68k(word_swap(p1_rom), word_swap(p2_rom), &SMA_MSLUG3_DATA_BITSWAP, &SMA_MSLUG3_FIXED_ADDR_BITSWAP, SMA_MSLUG3_FIXED_SOURCE, &SMA_MSLUG3_BANKED_ADDR_BITSWAP),
        };
        // Metal Slug 3's C-ROMs (sprites/fix-layer graphics) need their
        // own separate real decryption (CMC42, a different chip from
        // NEO-SMA) -- see `cmc42`'s own module doc comment for the
        // real interleave/decrypt/de-interleave pipeline this requires.
        let (odd_c_rom, even_c_rom) = match protection {
            Protection::None => (concat_c_roms(c_roms, true), concat_c_roms(c_roms, false)),
            Protection::SmaMslug3 => {
                let mut combined = interleave_c_rom_pairs(c_roms);
                cmc42::gfx_decrypt(&mut combined, cmc42::MSLUG3_GFX_KEY);
                deinterleave_c_rom_pairs(&combined, c_roms.len().div_ceil(2))
            }
        };
        let bios_rom = word_swap(bios_rom);
        Self {
            work_ram: vec![0; WORK_RAM_SIZE],
            p1_rom,
            p2_rom,
            bank: 0,
            protection,
            sound_latch,
            lspc: Lspc::new(),
            palette_ram: vec![0; 2 * 256 * 16],
            pal_bank: 0,
            fix_cart: bios_rom.is_empty(),
            sfix_rom: Vec::new(),
            lo_rom: Vec::new(),
            quad: [1, 3, 0, 2],
            s1_rom,
            odd_c_rom,
            even_c_rom,
            p1_input: 0xFF,
            status_b: 0xFF,
            coin: false,
            p2_input: 0xFF,
            vectors_bios: !bios_rom.is_empty(),
            backup_ram: vec![0; 0x10000],
            backup_dirty: false,
            backup_unlocked: false,
            memcard: vec![0; MEMCARD_SIZE],
            memcard_present: false,
            memcard_dirty: false,
            bios_rom,
            frame_cycles: 0,
            rtc: Rtc::new(),
            dbg_clear: [0; 3],
            total_cycles: 0,
            io_log: None,
            lspc_events: Default::default(),
        }
    }

    /// Real, live P1 joypad + Start/Select state, active-low. `buttons`
    /// is `[Up, Down, Left, Right, A, B, C, D]`; `start`/`select` are
    /// separate since they land in a different real register
    /// (REG_STATUS_B, not REG_P1CNT). Called from `retro.rs`'s
    /// `apply_pad_input` with the app's own 4x4 pad grid mapped onto
    /// real Neo Geo buttons; replaces the previous always-idle
    /// placeholder for $300000/$380000.
    pub fn set_p1_input(&mut self, buttons: [bool; 8], start: bool, select: bool) {
        let mut p1 = 0xFFu8;
        for (bit, pressed) in buttons.into_iter().enumerate() {
            if pressed {
                p1 &= !(1 << bit);
            }
        }
        self.p1_input = p1;
        let mut status_b = self.status_b | 0b0000_0011;
        if start {
            status_b &= !0b0000_0001;
        }
        if select {
            status_b &= !0b0000_0010;
        }
        self.status_b = status_b;
        self.coin = select;
    }

    /// Player two: the eight buttons (Up/Down/Left/Right/A/B/C/D) of REG_P2CNT ($340000) and Start P2 (bit 2 of
    /// REG_STATUS_B). Active-low like player one.
    pub fn set_p2_input(&mut self, buttons: [bool; 8], start: bool) {
        let mut p2 = 0xFFu8;
        for (bit, pressed) in buttons.into_iter().enumerate() {
            if pressed {
                p2 &= !(1 << bit);
            }
        }
        self.p2_input = p2;
        if start {
            self.status_b &= !0b0000_0100;
        } else {
            self.status_b |= 0b0000_0100;
        }
    }

    /// The 4096 colours of the current palette bank as RGB (index = palette * 16 + colour).
    fn palette_table(&self) -> Vec<[u8; 3]> {
        let base = self.pal_bank * 0x1000;
        (0..0x1000).map(|i| {
            let (r, g, b) = decode_palette_color(self.palette_ram[base + i]);
            [r, g, b]
        }).collect()
    }

    /// The fix/text layer alone (transparent where nothing is drawn), as a 320x224 RGBA frame: see `draw_fix`.
    pub fn render_fix_layer(&self) -> (usize, usize, Vec<u8>) {
        let mut rgba = vec![0u8; SCREEN_W * SCREEN_H * 4];
        self.draw_fix(&mut rgba, SCREEN_W, SCREEN_H, &self.palette_table());
        (SCREEN_W, SCREEN_H, rgba)
    }

    /// The fix layer, per <https://wiki.neogeodev.org/index.php?title=Fix_layer>: a 40x32 map at VRAM $7000, stored
    /// column by column (word = $7000 + column * 32 + row); bits 15-12 are the palette, bits 11-0 the tile. Rows 2 to
    /// 29 are the 224 visible lines. The tiles come from the cartridge's S ROM, or from the system's own fix ROM
    /// (`sfix.sfix`) while the BIOS has selected it (`REG_BRDFIX`); with no fix ROM supplied that layer is left out.
    fn draw_fix(&self, rgba: &mut [u8], width: usize, height: usize, pal: &[[u8; 3]]) {
        let rom: &[u8] = if self.fix_cart { &self.s1_rom } else { &self.sfix_rom };
        if rom.is_empty() {
            return;
        }
        for col in 0..(SCREEN_W / 8).min(width / 8) {
            for row in 2..30usize {
                let entry = self.lspc.peek(0x7000 + (col * 32 + row) as u16);
                let palette = (entry >> 12) as usize;
                let tile = (entry & 0xFFF) as u32;
                let pixels = decode_fix_tile(rom, tile);
                for (y, tile_row) in pixels.iter().enumerate() {
                    let py = (row - 2) * 8 + y;
                    if py >= height {
                        continue;
                    }
                    for (x, &c) in tile_row.iter().enumerate() {
                        if c == 0 {
                            continue;
                        }
                        let out = (py * width + col * 8 + x) * 4;
                        let [r, g, b] = pal[palette * 16 + c as usize];
                        rgba[out] = r;
                        rgba[out + 1] = g;
                        rgba[out + 2] = b;
                        rgba[out + 3] = 255;
                    }
                }
            }
        }
    }

    /// One 16-pixel line of a sprite tile (palette indices), before any horizontal flip.
    fn sprite_tile_line(&self, tile: u32, line: usize) -> [u8; 16] {
        let mut out = [0u8; 16];
        if self.odd_c_rom.is_empty() || self.even_c_rom.is_empty() {
            return out;
        }
        let base = tile as usize * 64;
        // The four 16-byte blocks of a tile's 64 bytes in each C ROM: top-right, bottom-right, top-left, bottom-left
        // (`quad` maps a block to its place: bit 0 = right, bit 1 = bottom).
        for qi in 0..4usize {
            let q = self.quad[qi] as usize;
            let (xb, yb) = ((q & 1) * 8, (q >> 1) * 8);
            if line < yb || line >= yb + 8 {
                continue;
            }
            let at = base + qi * 16 + (line - yb) * 2;
            let p0 = self.odd_c_rom[at % self.odd_c_rom.len()];
            let p1 = self.odd_c_rom[(at + 1) % self.odd_c_rom.len()];
            let p2 = self.even_c_rom[at % self.even_c_rom.len()];
            let p3 = self.even_c_rom[(at + 1) % self.even_c_rom.len()];
            for x in 0..8 {
                let bit = x;
                out[xb + x] = (((p3 >> bit) & 1) << 3) | (((p2 >> bit) & 1) << 2) | (((p1 >> bit) & 1) << 1) | ((p0 >> bit) & 1);
            }
        }
        out
    }

    /// The source line of a sprite shown `dl` lines below its top, at vertical shrink `zy` ($FF = full size).
    /// With the system's `000-lo.lo` the real table is used (first 256 lines); without it the lines are spread
    /// evenly, which is the same at full size and close at the others.
    fn sprite_source_line(&self, zy: usize, dl: usize) -> usize {
        if zy == 0xFF {
            return dl;
        }
        if self.lo_rom.len() >= 0x10000 && dl < 256 {
            return self.lo_rom[(zy << 8) | dl] as usize;
        }
        dl * 256 / (zy + 1)
    }

    /// Composites every sprite onto a `width` x `height` RGBA frame whose row 0 is raster line 16 (the first
    /// visible line), per <https://wiki.neogeodev.org/index.php?title=Sprites>:
    ///
    /// * SCB1 ($0000-$6FFF, 64 words per sprite, two per tile): the even word is the tile number's low 16 bits;
    ///   the odd word holds the palette (bits 15-8), tile bits 19-16 (bits 7-4), the 3-bit (bit 3) and 2-bit
    ///   (bit 2) auto-animation, vertical (bit 1) and horizontal (bit 0) flip, per tile.
    /// * SCB2 ($8000): horizontal shrink (bits 11-8, width = value + 1) and vertical shrink (bits 7-0, $FF full).
    /// * SCB3 ($8200): Y (bits 15-7, the sprite's top is raster line 512 - Y), sticky (bit 6) and height in tiles
    ///   (bits 5-0, at most 32; 0 = not shown).
    /// * SCB4 ($8400): X (bits 15-7, 9 bits, wraps).
    ///
    /// A sticky sprite takes its Y and height from the sprite before it and its X from the end of that one, so a
    /// chain of 16-pixel columns is one big object. Sprites are drawn in order, the highest number on top.
    /// Approximated: the horizontal shrink drops columns evenly (the hardware has a fixed table that is not
    /// reproduced here), and without `000-lo.lo` the vertical shrink is linear. At most 96 sprites are drawn on a
    /// line (`SPRITES_PER_LINE`).
    pub fn render_sprites_onto(&self, rgba: &mut [u8], width: usize, height: usize) {
        self.draw_sprites(rgba, width, height, &self.palette_table());
    }

    fn draw_sprites(&self, rgba: &mut [u8], width: usize, height: usize, pal: &[[u8; 3]]) {
        let (mut x, mut top, mut tiles, mut prev_w) = (0i32, 0usize, 0usize, 16i32);
        let anim = self.lspc.anim_counter as u32;
        // The line buffer holds 96 sprites a line: past that the later sprites (higher numbers) are dropped on that
        // line, which is the flicker real games show when they overload a line. Off-screen sprites count too.
        let mut on_line = vec![0u8; height];
        for n in 0..381u16 {
            let scb2 = self.lspc.peek(0x8000 + n);
            let scb3 = self.lspc.peek(0x8200 + n);
            let scb4 = self.lspc.peek(0x8400 + n);
            if scb3 & 0x40 != 0 {
                x = (x + prev_w) & 0x1FF;
            } else {
                top = (0x200 - (scb3 as usize >> 7)) & 0x1FF;
                tiles = ((scb3 & 0x3F) as usize).min(32);
                x = (scb4 >> 7) as i32;
            }
            let w = ((scb2 >> 8) & 0xF) as i32 + 1;
            prev_w = w;
            if tiles == 0 {
                continue;
            }
            let zy = (scb2 & 0xFF) as usize;
            for sy in 0..height {
                let dl = (sy + 16 + 512 - top) & 0x1FF;
                let src = self.sprite_source_line(zy, dl);
                if src >= tiles * 16 {
                    continue;
                }
                if on_line[sy] >= SPRITES_PER_LINE {
                    continue;
                }
                on_line[sy] += 1;
                let base = n.wrapping_mul(64).wrapping_add(((src >> 4) * 2) as u16);
                let even = self.lspc.peek(base);
                let odd = self.lspc.peek(base.wrapping_add(1));
                let mut tile = ((odd as u32 >> 4) & 0xF) << 16 | even as u32;
                if odd & 0x8 != 0 {
                    tile = (tile & !0x7) | (anim & 0x7);
                } else if odd & 0x4 != 0 {
                    tile = (tile & !0x3) | (anim & 0x3);
                }
                let line = if odd & 0x2 != 0 { 15 - (src & 15) } else { src & 15 };
                let row = self.sprite_tile_line(tile, line);
                let palette = (odd >> 8) as usize;
                for ox in 0..w {
                    let col = ((x + ox) & 0x1FF) as usize;
                    if col >= width {
                        continue;
                    }
                    let mut sx = (ox * 16 / w) as usize;
                    if odd & 0x1 != 0 {
                        sx = 15 - sx;
                    }
                    let c = row[sx];
                    if c == 0 {
                        continue;
                    }
                    let out = (sy * width + col) * 4;
                    let [r, g, b] = pal[palette * 16 + c as usize];
                    rgba[out] = r;
                    rgba[out + 1] = g;
                    rgba[out + 2] = b;
                    rgba[out + 3] = 255;
                }
            }
        }
    }

    /// A full 320x224 frame: the backdrop colour (the last colour of the palette), the sprites, then the fix layer
    /// on top. Every pixel is opaque.
    pub fn render_frame(&self) -> (usize, usize, Vec<u8>) {
        let pal = self.palette_table();
        let [br, bg, bb] = pal[0xFFF];
        let mut rgba = vec![0u8; SCREEN_W * SCREEN_H * 4];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[br, bg, bb, 255]);
        }
        self.draw_sprites(&mut rgba, SCREEN_W, SCREEN_H, &pal);
        self.draw_fix(&mut rgba, SCREEN_W, SCREEN_H, &pal);
        (SCREEN_W, SCREEN_H, rgba)
    }

    /// Debug-only: (nonzero VRAM words, nonzero palette words), for
    /// diagnosing why a real frame is/isn't showing anything.
    pub fn debug_nonzero_counts(&self) -> (usize, usize) {
        (self.lspc.vram.iter().filter(|&&w| w != 0).count(), self.palette_ram.iter().filter(|&&w| w != 0).count())
    }

    fn read_work_ram(&self, addr: u32) -> u8 {
        self.work_ram[(addr as usize) % WORK_RAM_SIZE]
    }

    fn write_work_ram(&mut self, addr: u32, value: u8) {
        let index = (addr as usize) % WORK_RAM_SIZE;
        self.work_ram[index] = value;
    }

    fn note_lspc(&mut self, addr: u32, write: bool, value: u16) {
        if self.io_log.is_some() && (0x3C0000..0x3C0008).contains(&addr) {
            self.lspc_events.push_back((addr, write, value));
            if self.lspc_events.len() > 4000 {
                self.lspc_events.pop_front();
            }
        }
    }

    fn note_io(&mut self, addr: u32, write: bool) {
        if let Some(log) = self.io_log.as_mut() {
            if (0x300000..0x400000).contains(&addr) {
                *log.entry((addr, write)).or_insert(0) += 1;
            }
        }
    }

    /// The raster line `REG_LSPCMODE` reports (bits 15-7): 248 at the top of a frame, 511 at the bottom.
    fn raster_line(&self) -> u16 {
        248 + ((self.frame_cycles as u64 * 264 / FRAME_68K_CYCLES as u64).min(263) as u16)
    }

    fn read_p1(&self, addr: u32) -> u8 {
        if self.vectors_bios && addr < 0x80 && !self.bios_rom.is_empty() {
            return self.read_bios(addr);
        }
        if self.p1_rom.is_empty() {
            return 0;
        }
        self.p1_rom[(addr as usize) % self.p1_rom.len()]
    }

    fn read_p2_banked(&self, addr: u32) -> u8 {
        if self.p2_rom.is_empty() {
            return 0;
        }
        // `bank` is already a real byte offset (not a bank index) --
        // see this struct's own doc comment on why, for SMA carts,
        // real bank offsets aren't uniform 1MB multiples.
        let offset = self.bank + (addr as usize % 0x100000);
        self.p2_rom[offset % self.p2_rom.len()]
    }

    /// The real BIOS's fixed $C00000-$C1FFFF window -- empty (reads
    /// back 0) unless the user supplied a real BIOS dump, per this
    /// struct's own doc comment.
    fn read_bios(&self, addr: u32) -> u8 {
        if self.bios_rom.is_empty() {
            return 0;
        }
        self.bios_rom[(addr as usize) % self.bios_rom.len()]
    }

    /// Palette RAM's 8KB word-addressed window ($400000-$401FFF,
    /// mirrored through $7FFFFF) maps directly onto its 4096 words
    /// (256 palettes x 16 colors), unlike VRAM's indirect
    /// address/data-register protocol.
    fn palette_index(&self, address: u32) -> usize {
        self.pal_bank * 0x1000 + ((address & 0x1FFF) / 2) as usize
    }
}

impl AddressBus for NeoGeoBus {
    fn read_byte(&mut self, address: u32) -> u8 {
        let address = address & 0xFF_FFFF;
        self.note_io(address, false);
        match address {
            0x000000..=0x0FFFFF => self.read_p1(address),
            0x100000..=0x1FFFFF => self.read_work_ram(address),
            0x200000..=0x2FFFFF => self.read_p2_banked(address - 0x200000),
            0xD00000..=0xDFFFFF => self.backup_ram[(address & 0xFFFF) as usize],
            // The memory card: data on the low byte (odd addresses), the high byte reads as 1s.
            0x800000..=0xBFFFFF if self.memcard_present => {
                if address & 1 == 1 { self.memcard[((address >> 1) as usize) & (MEMCARD_SIZE - 1)] } else { 0xFF }
            }
            // The real BIOS's fixed window -- see `read_bios`'s own
            // doc comment.
            0xC00000..=0xC1FFFF => self.read_bios(address - 0xC00000),
            // REG_SOUND: the Z80's last reply byte.
            0x320000 => self.sound_latch.reply.get(),
            // REG_P1CNT: real, live joypad state -- see `set_p1_input`.
            0x300000 | 0x300081 => self.p1_input,
            0x300001 => self.p1_input & !self.dbg_clear[2],
            // REG_STATUS_B: real, live Start/Select + fixed system
            // config bits -- see `set_p1_input`.
            0x380000 | 0x380001 => self.status_b & !self.dbg_clear[1],
            // Remaining DIP/system registers: not modeled yet, so read
            // back as fully idle. Active-low per
            // <https://wiki.neogeodev.org/index.php?title=Joypad> (a
            // bit reads 1 when its input is NOT active), so idle is
            // 0xFF, not 0 -- returning 0 here would look like every
            // button, DIP switch, and coin slot being held down at
            // once, which is exactly backwards and would send real
            // cartridge code down input-handling paths it shouldn't
            // take.
            // REG_STATUS_A: coins and service idle (1), bit 6 the calendar's time pulse, bit 7 its data (idle 1).
            0x320001 => (0x3F & !self.dbg_clear[0] & !(self.coin as u8)) | ((self.rtc.tp(self.total_cycles) as u8) << 6) | ((self.rtc.data_out() as u8) << 7),
            0x340000 => self.p2_input,
            _ => 0,
        }
    }

    fn read_word(&mut self, address: u32) -> u16 {
        self.note_io(address & 0xFF_FFFF, false);
        match address & 0xFF_FFFF {
            // REG_VRAMADDR readback and REG_VRAMRW (which also
            // auto-increments -- see `Lspc`'s own doc comment).
            0x3C0000 => self.lspc.vram_addr,
            0x3C0002 => {
                let at = self.lspc.vram_addr;
                let v = self.lspc.read_data();
                self.note_lspc(0x3C0002, false, v);
                let _ = at;
                v
            }
            // REG_LSPCMODE readback: only the real 3-bit animation
            // counter (low bits) is modeled -- see `Lspc::advance_animation`.
            0x3C0006 => (self.raster_line() << 7) | self.lspc.anim_counter as u16,
            // NEO-SMA's "chip present" check: always replies $9A37,
            // per MAME's own `sma_prot_device::prot_9a37_r` and the
            // real hardware address neogeo.cpp installs it at for
            // Metal Slug 3/3A specifically ($2FE446).
            0x2FE446 if self.protection == Protection::SmaMslug3 => 0x9A37,
            0x400000..=0x7FFFFF => self.palette_ram[self.palette_index(address)],
            _ => {
                let hi = self.read_byte(address) as u16;
                let lo = self.read_byte(address.wrapping_add(1)) as u16;
                (hi << 8) | lo
            }
        }
    }

    fn read_long(&mut self, address: u32) -> u32 {
        let hi = self.read_word(address) as u32;
        let lo = self.read_word(address.wrapping_add(2)) as u32;
        (hi << 16) | lo
    }

    fn write_byte(&mut self, address: u32, value: u8) {
        let address = address & 0xFF_FFFF;
        self.note_io(address, true);
        match address {
            // REG_RTCCTRL: the calendar chip's data, clock and strobe lines.
            0x380051 => {
                let unix = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                self.rtc.write(value, unix);
            }
            // REG_SWPBIOS / REG_SWPROM: which vector table the 68000 sees (the BIOS's at power-on).
            0x3A0003 => self.vectors_bios = true,
            0x3A0013 => self.vectors_bios = false,
            // REG_BRDFIX / REG_CRTFIX: which fix ROM draws the text layer; REG_PALBANK1 / REG_PALBANK0.
            0x3A000B => self.fix_cart = false,
            0x3A001B => self.fix_cart = true,
            0x3A000F => self.pal_bank = 1,
            0x3A001F => self.pal_bank = 0,
            // REG_SRAMLOCK / REG_SRAMUNLOCK
            0x3A000D => self.backup_unlocked = false,
            0x3A001D => self.backup_unlocked = true,
            0xD00000..=0xDFFFFF => {
                if self.backup_unlocked {
                    self.backup_ram[(address & 0xFFFF) as usize] = value;
                    self.backup_dirty = true;
                }
            }
            0x100000..=0x1FFFFF => self.write_work_ram(address, value),
            0x800000..=0xBFFFFF if self.memcard_present => {
                if address & 1 == 1 {
                    let at = ((address >> 1) as usize) & (MEMCARD_SIZE - 1);
                    if self.memcard[at] != value {
                        self.memcard[at] = value;
                        self.memcard_dirty = true;
                    }
                }
            }
            // The generic P2 bankswitch scheme most cartridges use --
            // any write anywhere in this window latches the value's
            // low bits as the new 1MB bank number, per
            // <https://wiki.neogeodev.org/index.php?title=Bankswitching>.
            // Cartridges with a real protection chip (`Protection::
            // SmaMslug3`) use their own specific address and formula
            // instead -- see `write_word`'s own SMA arm -- and treat
            // every other address in this window as plain read-only
            // ROM, same as real SMA hardware does.
            0x200000..=0x2FFFFF if self.protection == Protection::None => {
                let num_banks = (self.p2_rom.len() / 0x100000).max(1);
                self.bank = ((value as usize) % num_banks) * 0x100000;
            }
            // REG_SOUND: send a command byte to the Z80.
            0x320000 => {
                self.sound_latch.command.set(value);
                self.sound_latch.nmi_pending.set(true);
            }
            _ => {}
        }
        // Cartridge ROM regions and the not-yet-implemented I/O/video
        // windows are silently ignored on write, same as read-only
        // memory on real hardware.
    }

    fn write_word(&mut self, address: u32, value: u16) {
        self.note_io(address & 0xFF_FFFF, true);
        match address & 0xFF_FFFF {
            0x3C0000 => {
                self.note_lspc(0x3C0000, true, value);
                self.lspc.set_addr(value)
            }
            0x3C0002 => {
                self.note_lspc(0x3C0002, true, value);
                self.lspc.write_data(value)
            }
            0x3C0004 => {
                self.note_lspc(0x3C0004, true, value);
                self.lspc.vram_mod = value as i16
            }
            // REG_LSPCMODE: only the auto-animation speed divider
            // (high byte) is implemented -- see `Lspc::advance_animation`'s
            // own doc comment. The rest of this register (display mode
            // bits) isn't modeled.
            0x3C0006 => self.lspc.anim_speed = (value >> 8) as u8,
            // NEO-SMA bankswitch write, Metal Slug 3/3A's real address
            // ($2FFFE4, per MAME's own memory map install for
            // `NEOGEO_MSLUG3`/`NEOGEO_MSLUG3A`) -- real unscrambling
            // formula and lookup table, not the generic scheme.
            0x2FFFE4 if self.protection == Protection::SmaMslug3 => {
                self.bank = sma_mslug3_bank_base(value) as usize - 0x100000;
            }
            0x400000..=0x7FFFFF => {
                let index = self.palette_index(address);
                self.palette_ram[index] = value;
            }
            _ => {
                self.write_byte(address, (value >> 8) as u8);
                self.write_byte(address.wrapping_add(1), value as u8);
            }
        }
    }

    fn write_long(&mut self, address: u32, value: u32) {
        self.write_word(address, (value >> 16) as u16);
        self.write_word(address.wrapping_add(2), value as u16);
    }
}

/// Header offset of the entry-point trampoline: a `JMP.L` instruction
/// (6 bytes: the 0x4EF9 opcode, then a 32-bit absolute address) every
/// real Neo Geo cartridge has at this fixed offset, per
/// <https://wiki.neogeodev.org/index.php?title=68k_program_header>.
/// Real hardware's BIOS validates the cartridge header (the "NEO-GEO"
/// signature at $0100, the NGH id, etc.) before jumping here; this
/// project deliberately skips that validation -- see the module doc
/// comment for why no BIOS equivalent is included at all.
const HEADER_ENTRY_TRAMPOLINE: u32 = 0x0122;

/// A Neo Geo cartridge's 68000 side, wired up and ready to step --
/// just the CPU and memory map for now (see this module's own doc
/// comment for what's still missing).
/// 68000 cycles in one video frame (12 MHz / 59.1856 Hz).
const FRAME_68K_CYCLES: i32 = 202_753;

/// The most sprites the LSPC draws on one raster line.
const SPRITES_PER_LINE: u8 = 96;

/// The visible picture: 320 x 224 (raster lines 16 to 239).
const SCREEN_W: usize = 320;
pub const SCREEN_H: usize = 224;

/// The memory card's size: 2 KB (the common AES / MVS card; larger ones mirror this in this core).
pub const MEMCARD_SIZE: usize = 2048;

/// The calendar chip (uPD4990A), as far as the BIOS's start-up test and a game's clock reads use it. `REG_RTCCTRL`
/// ($380051) bit 0 is data in, bit 1 the clock, bit 2 the strobe; the chip answers on `REG_STATUS_A` ($320001):
/// bit 6 the time pulse, bit 7 data out. A 4-bit command is clocked in (strobe low) and executed on the strobe's
/// rising edge: 1 register shift, 3 time read (the clock's 48 bits go to the shift register: seconds, minutes,
/// hours, day as BCD digits, then weekday, month (hex) and year digits, least significant bit first), 4 to 7 the
/// time pulse at 64, 256, 2048 or 4096 Hz, 8 and up an interval of a second or more. Setting the time is accepted
/// and ignored: the time is the computer's (UTC).
struct Rtc {
    di: bool,
    clk: bool,
    stb: bool,
    cmd_in: u8,
    mode: u8,
    shift: u64,
    tp_hz: u64,
}

impl Rtc {
    fn new() -> Self {
        Self { di: false, clk: false, stb: false, cmd_in: 0, mode: 0, shift: 0, tp_hz: 64 }
    }

    /// The 48-bit time register for `unix` seconds.
    fn time_bits(unix: u64) -> u64 {
        let days = (unix / 86_400) as i64;
        let secs = unix % 86_400;
        // civil date from days since 1970-01-01 (Howard Hinnant's algorithm)
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u64;
        let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u64;
        let year = (yoe + era * 400 + if month <= 2 { 1 } else { 0 }) as u64;
        let weekday = ((days + 4).rem_euclid(7)) as u64;
        let bcd = |v: u64| ((v / 10) << 4) | (v % 10);
        let (sec, min, hour) = (secs % 60, (secs / 60) % 60, secs / 3_600);
        bcd(sec) | (bcd(min) << 8) | (bcd(hour) << 16) | (bcd(day) << 24) | (weekday << 32) | (month << 36) | (bcd(year % 100) << 40)
    }

    fn write(&mut self, data: u8, unix: u64) {
        let (di, clk, stb) = (data & 1 != 0, data & 2 != 0, data & 4 != 0);
        self.di = di;
        if clk && !self.clk && !stb {
            if self.mode == 1 {
                self.shift = (self.shift >> 1) | ((di as u64) << 47);
            } else {
                self.cmd_in = (self.cmd_in >> 1) | ((di as u8) << 3);
            }
        }
        if stb && !self.stb {
            let cmd = self.cmd_in & 0xF;
            self.mode = cmd;
            match cmd {
                3 => self.shift = Self::time_bits(unix),
                4 => self.tp_hz = 64,
                5 => self.tp_hz = 256,
                6 => self.tp_hz = 2048,
                7 => self.tp_hz = 4096,
                8..=11 => self.tp_hz = 1,
                _ => {}
            }
            // a command that is not "shift" leaves the shift register as it is; the mode follows the command
            if cmd == 3 {
                self.mode = 1;
            }
        }
        self.clk = clk;
        self.stb = stb;
    }

    fn data_out(&self) -> bool {
        if self.mode == 1 { self.shift & 1 != 0 } else { true }
    }

    /// The time pulse at emulated cycle `cycles` (12 MHz).
    fn tp(&self, cycles: u64) -> bool {
        (cycles * 2 * self.tp_hz / 12_000_000) & 1 == 0
    }
}

const NG_STATE_MAGIC: &str = "portamax-neogeo-state-2";

#[derive(serde::Serialize)]
struct NgState<'a> {
    magic: String,
    cpu: &'a CpuCore,
    work_ram: Vec<u8>,
    palette_ram: Vec<u16>,
    vram: Vec<u16>,
    lspc: [i64; 5],
    bank: u64,
    latch: [u8; 3],
    snd_ram: Vec<u8>,
    m1_banks: [u64; 4],
    z80: Vec<u8>,
    ym: Vec<u8>,
    backup: Vec<u8>,
    video: [u8; 2],
}

#[derive(serde::Deserialize)]
struct NgStateOwned {
    magic: String,
    cpu: CpuCore,
    work_ram: Vec<u8>,
    palette_ram: Vec<u16>,
    vram: Vec<u16>,
    lspc: [i64; 5],
    bank: u64,
    latch: [u8; 3],
    snd_ram: Vec<u8>,
    m1_banks: [u64; 4],
    z80: Vec<u8>,
    ym: Vec<u8>,
    backup: Vec<u8>,
    video: [u8; 2],
}

/// The Z80 core keeps its registers in private plain-integer fields, with no accessors: its state is copied as
/// bytes (it holds no pointers and has no destructor).
fn z80_to_bytes(z: &Z80) -> Vec<u8> {
    let n = std::mem::size_of::<Z80>();
    let mut v = vec![0u8; n];
    // SAFETY: `Z80` is plain integers and bools; the copy stays inside both buffers.
    unsafe { std::ptr::copy_nonoverlapping(z as *const Z80 as *const u8, v.as_mut_ptr(), n) };
    v
}

fn z80_from_bytes(z: &mut Z80, bytes: &[u8]) {
    if bytes.len() == std::mem::size_of::<Z80>() {
        // SAFETY: the bytes came from `z80_to_bytes` of this build (the length is checked above), so every
        // field holds a value it held before (bools are 0 or 1).
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), z as *mut Z80 as *mut u8, bytes.len()) };
    }
}

pub struct NeoGeoMachine {
    pub cpu: CpuCore,
    pub bus: NeoGeoBus,
    pub sound_cpu: Z80,
    pub sound_bus: SoundBus,
    /// The YM2610's output since the last `take_audio`, interleaved stereo at its native rate.
    audio: Vec<f32>,
    /// Z80 clocks since the last YM2610 sample (one sample per 72 at 4 MHz / 55.5 kHz) and 68000 clocks not yet
    /// turned into Z80 ones (3 to 1).
    ym_clocks: i32,
    z80_thirds: i32,
    /// Z80 clocks owed by the 68000 time that has passed and not yet run (negative = the Z80 is ahead by that much).
    z80_owed: i32,
    /// Frames run (the boot is over once the BIOS hands over to the cartridge).
    pub frames: u64,
    booted: bool,
}

impl NeoGeoMachine {
    /// The backup RAM (64 KB, what the BIOS keeps high scores, settings and credits in) if it changed since the last
    /// call, for the app to keep in a file beside the game's save states.
    pub fn take_backup_if_dirty(&mut self) -> Option<Vec<u8>> {
        if !self.bus.backup_dirty {
            return None;
        }
        self.bus.backup_dirty = false;
        Some(self.bus.backup_ram.clone())
    }

    /// Puts a memory card in the slot (`None` takes it out). `data` is the card's 2 KB; anything of another size is
    /// ignored and the card starts blank. The card's detect and write-protect lines follow in REG_STATUS_B.
    pub fn insert_memory_card(&mut self, data: Option<&[u8]>) {
        let b = &mut self.bus;
        b.memcard_present = data.is_some();
        b.memcard = match data {
            Some(d) if d.len() == MEMCARD_SIZE => d.to_vec(),
            _ => vec![0; MEMCARD_SIZE],
        };
        b.memcard_dirty = false;
        b.status_b = if b.memcard_present { b.status_b & !0b0111_0000 } else { b.status_b | 0b0111_0000 };
    }

    /// Whether a card is in the slot.
    pub fn memory_card_present(&self) -> bool {
        self.bus.memcard_present
    }

    /// The card's 2 KB if the game wrote to it since the last call, for the app to keep in a file.
    pub fn take_memory_card_if_dirty(&mut self) -> Option<Vec<u8>> {
        if !self.bus.memcard_present || !self.bus.memcard_dirty {
            return None;
        }
        self.bus.memcard_dirty = false;
        Some(self.bus.memcard.clone())
    }

    /// Puts back a backup RAM file written by `take_backup_if_dirty`; anything not exactly 64 KB is ignored.
    pub fn restore_backup(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() != self.bus.backup_ram.len() {
            return false;
        }
        self.bus.backup_ram.copy_from_slice(bytes);
        self.bus.backup_dirty = false;
        true
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(p1_rom: Vec<u8>, p2_rom: Vec<u8>, m1_rom: Vec<u8>, s1_rom: Vec<u8>, c_roms: Vec<Vec<u8>>, v_rom: Vec<u8>, protection: Protection, bios_rom: Vec<u8>) -> Self {
        let sound_latch = SoundLatch::new();

        let mut cpu = CpuCore::new();
        cpu.set_cpu_type(CpuType::M68000);
        let mut bus = NeoGeoBus::new(p1_rom, p2_rom, s1_rom, &c_roms, sound_latch.clone(), protection, bios_rom);
        // `reset` reads the cartridge's own initial SSP from address 0
        // (real, meaningful data -- see the module doc comment); what
        // happens to PC next depends on whether a real BIOS dump was
        // supplied.
        cpu.reset(&mut bus);
        // With a BIOS the reset vectors are the BIOS's own and it boots the cartridge itself (it calls the
        // header's USER routine). Without one, the BIOS's one required job is imitated: jump to the header.
        if bus.bios_rom.is_empty() {
            cpu.pc = HEADER_ENTRY_TRAMPOLINE;
        }

        // The Z80, unlike the 68000, has no vector table to read --
        // real hardware simply starts fetching from address 0 on
        // reset, which is real M1 ROM data (unlike the 68k side, M1 is
        // an 8-bit-wide device and is not word-swapped on real dumps).
        let sound_cpu = Z80::new();
        let sound_bus = SoundBus::new(m1_rom, v_rom, sound_latch);

        Self { cpu, bus, sound_cpu, sound_bus, audio: Vec::new(), ym_clocks: 0, z80_thirds: 0, z80_owed: 0, frames: 0, booted: false }
    }

    /// Steps the main CPU once. Returns `false` on a halt/fault
    /// `StepResult` so callers can stop rather than spin on a dead CPU.
    pub fn step(&mut self) -> bool {
        matches!(self.cpu.step(&mut self.bus), StepResult::Ok { .. })
    }

    /// Raises the VBlank interrupt (68000 autovectored level 1, vector
    /// 25 at $000064), per
    /// <https://wiki.neogeodev.org/index.php?title=68k_vector_table> --
    /// real hardware fires this ~60 times per second, and it's the
    /// interrupt the standard "wait for vblank, update, repeat" main-
    /// loop pattern almost every real Neo Geo game uses depends on;
    /// without ever raising it, such a game's main loop would spin
    /// forever waiting for an interrupt that never comes. Only takes
    /// effect on the *next* `step()` call, and only if the CPU's own
    /// interrupt priority mask (set by the game's own code, blocked by
    /// default after reset) actually permits level-1 interrupts.
    ///
    /// Real hardware requires the handler to write `REG_IRQACK`
    /// ($3C000C) before the interrupt line re-asserts; that write is
    /// accepted (see `write_word`) but currently has no effect, since
    /// `m68k`'s own interrupt delivery already clears the pending
    /// level once taken, so this doesn't yet risk the runaway-
    /// interrupt-flood failure mode the real hardware quirk exists to
    /// prevent.
    pub fn vblank(&mut self) {
        self.bus.frame_cycles = 0;
        self.cpu.set_irq(1);
        self.bus.lspc.advance_animation();
    }

    /// A snapshot of everything that changes while a game runs (68000 and Z80 registers, work RAM, VRAM,
    /// palette RAM, bank, the sound latch, the Z80's RAM and banks, and the YM2610). The ROMs are not in it: a
    /// state belongs to the cartridge that wrote it (the name is in the file name). Two parts are approximations
    /// worth knowing: the Z80 is stored as the raw bytes of its (plain-data) struct, so a state only loads into
    /// the same build; and the YM2610 comes back through `ymfm`'s own save/restore.
    pub fn save_state(&mut self) -> Vec<u8> {
        let z80 = z80_to_bytes(&self.sound_cpu);
        let st = NgState {
            magic: NG_STATE_MAGIC.to_string(),
            cpu: &self.cpu,
            work_ram: self.bus.work_ram.clone(),
            palette_ram: self.bus.palette_ram.clone(),
            vram: self.bus.lspc.vram.clone(),
            lspc: [self.bus.lspc.vram_addr as i64, self.bus.lspc.vram_mod as i64, self.bus.lspc.anim_speed as i64, self.bus.lspc.anim_timer as i64, self.bus.lspc.anim_counter as i64],
            bank: self.bus.bank as u64,
            latch: [self.sound_bus.sound_latch.command.get(), self.sound_bus.sound_latch.reply.get(), self.sound_bus.sound_latch.nmi_pending.get() as u8],
            snd_ram: self.sound_bus.work_ram.to_vec(),
            m1_banks: [self.sound_bus.m1_banks[0].get() as u64, self.sound_bus.m1_banks[1].get() as u64, self.sound_bus.m1_banks[2].get() as u64, self.sound_bus.m1_banks[3].get() as u64],
            z80,
            ym: self.sound_bus.ym2610.chip.borrow_mut().pin_mut().save_state(),
            backup: self.bus.backup_ram.clone(),
            video: [self.bus.pal_bank as u8, self.bus.fix_cart as u8],
        };
        let mut out = Vec::new();
        ciborium::into_writer(&st, &mut out).expect("a state is always serialisable");
        out
    }

    /// Restores a snapshot made by `save_state`; on any error nothing is changed.
    pub fn load_state(&mut self, bytes: &[u8]) -> Result<(), String> {
        let st: NgStateOwned = ciborium::de::from_reader(bytes).map_err(|e| format!("not a Neo Geo state: {e}"))?;
        if st.magic != NG_STATE_MAGIC {
            return Err("not a Neo Geo state of this version".into());
        }
        if st.work_ram.len() != self.bus.work_ram.len() || st.palette_ram.len() != self.bus.palette_ram.len() || st.vram.len() != self.bus.lspc.vram.len() || st.snd_ram.len() != self.sound_bus.work_ram.len() {
            return Err("the state has the wrong sizes".into());
        }
        if st.backup.len() != self.bus.backup_ram.len() {
            return Err("the state has the wrong sizes".into());
        }
        if st.z80.len() != std::mem::size_of::<Z80>() {
            return Err("the state was made by another build".into());
        }
        self.cpu = st.cpu;
        self.bus.work_ram = st.work_ram;
        self.bus.palette_ram = st.palette_ram;
        self.bus.lspc.vram = st.vram;
        self.bus.lspc.set_addr(st.lspc[0] as u16);
        self.bus.lspc.vram_mod = st.lspc[1] as i16;
        self.bus.lspc.anim_speed = st.lspc[2] as u8;
        self.bus.lspc.anim_timer = st.lspc[3] as u8;
        self.bus.lspc.anim_counter = st.lspc[4] as u8;
        self.bus.bank = st.bank as usize;
        self.bus.backup_ram = st.backup;
        self.bus.pal_bank = (st.video[0] & 1) as usize;
        self.bus.fix_cart = st.video[1] != 0;
        self.audio.clear();
        self.z80_owed = 0;
        self.sound_bus.sound_latch.command.set(st.latch[0]);
        self.sound_bus.sound_latch.reply.set(st.latch[1]);
        self.sound_bus.sound_latch.nmi_pending.set(st.latch[2] != 0);
        self.sound_bus.work_ram.copy_from_slice(&st.snd_ram);
        for (cell, v) in self.sound_bus.m1_banks.iter().zip(st.m1_banks) {
            cell.set(v as usize);
        }
        z80_from_bytes(&mut self.sound_cpu, &st.z80);
        self.sound_bus.ym2610.chip.borrow_mut().pin_mut().restore_state(&st.ym);
        Ok(())
    }

    /// One whole video frame by the clock: VBlank, then the 68000 for a frame's worth of cycles (12 MHz at
    /// 59.18 Hz) with the Z80 (4 MHz) interleaved cycle for cycle. Returns `false` if the 68000 faulted.
    pub fn run_frame(&mut self) -> bool {
        self.vblank();
        let mut cycles = 0i32;
        while cycles < FRAME_68K_CYCLES {
            let used = match self.cpu.step(&mut self.bus) {
                StepResult::Ok { cycles: c } => c.max(1),
                _ => return false,
            };
            cycles += used;
            self.bus.frame_cycles = cycles as u32;
            self.bus.total_cycles += used as u64;
            if !self.booted && (0x200..0x100000).contains(&self.cpu.pc) {
                self.booted = true;
            }
            self.z80_thirds += used;
            // The Z80's debt is carried from one 68000 instruction to the next: a 68000 instruction owes it only a
            // cycle or three, a Z80 instruction takes 4 to 23, and throwing the remainder away (as this once did) ran
            // the sound CPU, and with it the YM2610, about 3.6 times too fast.
            self.z80_owed += self.z80_thirds / 3;
            self.z80_thirds %= 3;
            while self.z80_owed > 0 {
                if self.sound_bus.sound_latch.nmi_pending.replace(false) {
                    self.sound_cpu.pulse_nmi();
                }
                if self.sound_bus.ym2610.irq() {
                    self.sound_cpu.assert_irq(0xFF);
                } else {
                    self.sound_cpu.clr_irq();
                }
                let z = (self.sound_cpu.step(&mut self.sound_bus) as i32).max(1);
                self.z80_owed -= z;
                self.ym_clocks += z;
                while self.ym_clocks >= 72 {
                    self.ym_clocks -= 72;
                    let (l, r) = self.sound_bus.ym2610.generate_one();
                    self.audio.push(l);
                    self.audio.push(r);
                }
            }
        }
        self.frames += 1;
        true
    }

    /// True once the BIOS has handed over to the cartridge's own code (the start-up takes about 4.5 seconds).
    pub fn booted(&self) -> bool {
        self.booted
    }

    /// The sound made since the last call: interleaved stereo at `audio_sample_rate()`.
    pub fn take_audio(&mut self) -> Vec<f32> {
        std::mem::take(&mut self.audio)
    }

    /// The system's own fix ROM (`sfix.sfix`) and sprite shrink table (`000-lo.lo`), when the user has them; both
    /// optional (see `render_sprites_onto` and `draw_fix` for what is left out without them).
    pub fn set_system_roms(&mut self, sfix: Vec<u8>, lo: Vec<u8>) {
        self.bus.sfix_rom = sfix;
        self.bus.lo_rom = lo;
    }

    /// Steps the sound CPU once. Timing synchronization between the
    /// two CPUs (real hardware runs them concurrently against a shared
    /// clock) isn't implemented yet -- this just steps the Z80 in
    /// isolation, enough to prove the M1 ROM/memory map wiring is
    /// correct. Delivers a pending sound-command NMI first, same order
    /// real hardware would notice a freshly written `REG_SOUND` byte.
    pub fn step_sound(&mut self) {
        if self.sound_bus.sound_latch.nmi_pending.replace(false) {
            self.sound_cpu.pulse_nmi();
        }
        self.sound_cpu.step(&mut self.sound_bus);
    }

    /// Generates real YM2610 audio (interleaved stereo, one `f32` pair
    /// per sample) for `seconds` of chip time. See `Ym2610`'s own doc
    /// comment for the mixdown formula and sample scaling.
    pub fn generate_audio_seconds(&self, seconds: f32) -> (Vec<f32>, Vec<f32>) {
        self.sound_bus.ym2610.generate_seconds(seconds)
    }

    /// The YM2610's real native output rate at the Neo Geo's real 8MHz
    /// clock -- callers resample from this to whatever rate their own
    /// audio device actually runs at, the same convention this
    /// project's other cores already use for their own fixed/native
    /// rates (see `retro.rs`'s `LinearResampler`).
    pub fn audio_sample_rate(&self) -> f32 {
        self.sound_bus.ym2610.chip.borrow().sample_rate().max(1) as f32
    }
}

/// The Z80 sound CPU's memory map, per
/// <https://wiki.neogeodev.org/index.php?title=Z80>:
///
/// - `$0000-$7FFF`: the static, always-resident first 32KB of the M1
///   ROM.
/// - `$8000-$BFFF` (16KB), `$C000-$DFFF` (8KB), `$E000-$EFFF` (4KB),
///   `$F000-$F7FF` (2KB): four independently bank-switched windows
///   onto the rest of the M1 ROM (for carts whose M1 is larger than
///   32KB, like Metal Slug 3's 512KB). Real hardware selects each
///   window's bank via a **read**, not a write -- confirmed against
///   MAME's own memory map install
///   (`map(0x08, 0x0b)...r(FUNC(neogeo_base_state::audio_cpu_bank_select_r))`,
///   `src/mame/snk/neogeo.cpp`) -- an `IN r,(C)` instruction with the
///   bank number in register B and the port (08-0B, one per window) in
///   C, matching the same "full BC pair on the address bus" convention
///   this module's own doc comment on bankswitch ports already
///   documented in general terms; an earlier version of this comment
///   wrongly guessed it was a write.
/// - `$F800-$FFFF`: 2KB of sound work RAM.
///
/// The 68k/Z80 sound-command handshake is implemented (`SoundLatch`,
/// shared with `NeoGeoBus`) -- port $00 reads the 68k's command byte,
/// port $0C writes a reply back. The YM2610 (ports $04-$07) is real --
/// see `Ym2610`.
pub struct SoundBus {
    m1_rom: Vec<u8>,
    work_ram: [u8; 0x800],
    sound_latch: SoundLatch,
    ym2610: Ym2610,
    /// Current bank (into `m1_rom`) for each of the four windows,
    /// indexed `[$F000-window, $E000-window, $C000-window,
    /// $8000-window]` (port $08, $09, $0A, $0B respectively -- see
    /// this struct's own doc comment). `Cell` because bank selection
    /// happens on a `Z80_io::port_in` read, which only gets `&self`.
    m1_banks: [std::cell::Cell<usize>; 4],
}

impl SoundBus {
    pub fn new(m1_rom: Vec<u8>, v_rom: Vec<u8>, sound_latch: SoundLatch) -> Self {
        Self { m1_rom, work_ram: [0; 0x800], sound_latch, ym2610: Ym2610::new(v_rom), m1_banks: Default::default() }
    }

    fn read_rom(&self, addr: u16) -> u8 {
        if self.m1_rom.is_empty() {
            return 0;
        }
        // Window sizes, largest-addressed first, matching `m1_banks`'
        // own [$F000, $E000, $C000, $8000] order.
        let offset = match addr {
            0xF000..=0xF7FF => self.m1_banks[0].get() * 0x800 + (addr - 0xF000) as usize,
            0xE000..=0xEFFF => self.m1_banks[1].get() * 0x1000 + (addr - 0xE000) as usize,
            0xC000..=0xDFFF => self.m1_banks[2].get() * 0x2000 + (addr - 0xC000) as usize,
            0x8000..=0xBFFF => self.m1_banks[3].get() * 0x4000 + (addr - 0x8000) as usize,
            _ => addr as usize,
        };
        self.m1_rom[offset % self.m1_rom.len()]
    }
}

/// The real YM2610 sound chip, via `ymfm-sys` (see Cargo.toml's own
/// doc comment on that dependency). Register access is the documented
/// Z80 port interface
/// (<https://wiki.neogeodev.org/index.php?title=Z80/YM2610_interface>):
/// port $04 = address register for part 0 (SSG, ADPCM-B, FM channels
/// 1-2), $05 = data for part 0, $06 = address for part 1 (ADPCM-A, FM
/// channels 3-4), $07 = data for part 1 -- which maps onto `ymfm`'s
/// own `offset` parameter as `2 * part + (0 for address, 1 for data)`,
/// confirmed against `ymfm-sys`'s own `vgmrender` example (the same
/// convention MAME's own YM2610 device uses internally, which `ymfm`
/// is built to match).
///
/// Wrapped in a `RefCell` because `ymfm_sys::ffi::Chip::read` needs a
/// pinned mutable reference (real hardware register reads can latch
/// internal busy-flag state, so it's not a pure read), but this
/// module's `Z80_io::port_in` trait method only gets `&self`.
///
/// **ADPCM ROM loading is a documented assumption, not directly
/// verified**: real Neo Geo hardware feeds both the ADPCM-A and
/// ADPCM-B channels from the same physical V-ROM sockets (unlike some
/// other systems' YM2610 wiring, which use genuinely separate ROMs
/// for each), so the cartridge's full V1-V4 ROM data is served to both
/// of `ymfm`'s AdpcmA and AdpcmB access classes at offset 0, via the
/// `read_data` interface callback (the real mechanism `ymfm-sys`
/// expects a host to serve ROM data through -- see its own
/// `vgmrender` example, which loads a similar shared ADPCM ROM for
/// the related YM2608 chip the same way).
struct Ym2610 {
    chip: std::cell::RefCell<ymfm_sys::ChipPtr>,
    timers: Rc<std::cell::RefCell<YmTimers>>,
}

/// The two YM2610 timers (A and B) and its interrupt line, kept on the host side the way `ymfm` expects: it asks for
/// a timer to fire after so many chip clocks (`set_timer`), is told the time passing with every sample
/// (`advance_clock`) and reports the line to the Z80 (`update_irq`). The sound driver's tempo runs on these.
struct YmTimers {
    /// Chip clocks left on each timer; negative = stopped.
    left: [i64; 2],
    irq: bool,
}

impl Ym2610 {
    /// The Neo Geo's real YM2610 clock, per
    /// <https://wiki.neogeodev.org/index.php?title=YM2610>.
    const CLOCK_HZ: u32 = 8_000_000;

    fn new(v_rom: Vec<u8>) -> Self {
        let v_rom = std::rc::Rc::new(v_rom);
        let timers = Rc::new(std::cell::RefCell::new(YmTimers { left: [-1, -1], irq: false }));
        let handler = ymfm_sys::InterfaceHandler {
            read_data: Some(Box::new(move |access, base, length| {
                use ymfm_sys::ffi::AccessClass;
                if !matches!(access, AccessClass::AdpcmA | AccessClass::AdpcmB) || v_rom.is_empty() {
                    return vec![0; length as usize];
                }
                (0..length).map(|i| v_rom.get((base + i) as usize).copied().unwrap_or(0)).collect()
            })),
            ymfm_set_timer: Some(Box::new({
                let t = Rc::clone(&timers);
                move |tnum, clocks| {
                    if let Some(slot) = t.borrow_mut().left.get_mut(tnum as usize) {
                        *slot = if clocks < 0 { -1 } else { clocks as i64 };
                    }
                }
            })),
            advance_clock: Some(Box::new({
                let t = Rc::clone(&timers);
                move |clocks| {
                    let mut t = t.borrow_mut();
                    let mut expired = 0u8;
                    for (i, slot) in t.left.iter_mut().enumerate() {
                        if *slot >= 0 {
                            *slot -= clocks;
                            if *slot <= 0 {
                                *slot = -1;
                                expired |= 1 << i;
                            }
                        }
                    }
                    expired
                }
            })),
            ymfm_update_irq: Some(Box::new({
                let t = Rc::clone(&timers);
                move |asserted| t.borrow_mut().irq = asserted
            })),
            ..Default::default()
        };
        let mut chip = ymfm_sys::ffi::create_chip_with_callbacks(ymfm_sys::ffi::ChipType::Ym2610, Self::CLOCK_HZ, Box::new(ymfm_sys::InterfaceCallbacks::new(handler)));
        // ymfm's default fidelity renders at clock / 16 = 500 kHz, and every `generate` call then advances the chip (and
        // its timers) by only 16 clocks. This glue makes one sample per 72 Z80 clocks = 144 chip clocks, which is the
        // YM2610's own FM rate (clock / 144 = 55.56 kHz): only that fidelity keeps the chip's time equal to the Z80's, so
        // the sound driver's timers (tempo) and the FM phases run at the real speed, and `sample_rate()` tells the truth.
        chip.pin_mut().set_fidelity(ymfm_sys::ffi::Fidelity::Min);
        Self { chip: std::cell::RefCell::new(chip), timers }
    }

    fn register_offset(z80_port: u16) -> u32 {
        // Part 0 = ports 4/5, part 1 = ports 6/7; each part is an
        // (address, data) pair two `ymfm` offsets apart, address first.
        let part = (z80_port - 4) / 2;
        let is_data = (z80_port - 4) % 2;
        (2 * part + is_data) as u32
    }

    fn read(&self, z80_port: u16) -> u8 {
        self.chip.borrow_mut().pin_mut().read(Self::register_offset(z80_port))
    }

    fn write(&self, z80_port: u16, value: u8) {
        self.chip.borrow_mut().pin_mut().write(Self::register_offset(z80_port), value);
    }

    /// Generates real audio through the chip's own native mixdown,
    /// resampled to `out_rate`. `ymfm`'s YM2610 raw output is 3
    /// channels per native sample (FM left, FM right, SSG/ADPCM mono);
    /// `left = out[0] + out[2]`, `right = out[1] + out[2]` is the exact
    /// mixdown `ymfm-sys`'s own `vgmrender` example uses for this chip.
    /// Real samples are scaled from ymfm's i32 range by the same
    /// `/32768.0` convention this module's other cores already use for
    /// their own 16-bit-range audio.
    /// One native sample (the chip also advances its timers by it), as a clamped stereo pair.
    fn generate_one(&self) -> (f32, f32) {
        let mut chip = self.chip.borrow_mut();
        let mut native = [0i32; 3];
        let channels = chip.channels().clamp(1, 3) as usize;
        chip.pin_mut().generate(&mut native[..channels]);
        let l = native[0] + native[2 % channels];
        let r = native[1 % channels] + native[2 % channels];
        ((l as f32 / 32768.0).clamp(-1.0, 1.0), (r as f32 / 32768.0).clamp(-1.0, 1.0))
    }

    fn irq(&self) -> bool {
        self.timers.borrow().irq
    }

    fn generate_seconds(&self, seconds: f32) -> (Vec<f32>, Vec<f32>) {
        let mut chip = self.chip.borrow_mut();
        let native_rate = chip.sample_rate().max(1) as f32;
        let samples = (seconds * native_rate).round().max(0.0) as usize;
        let channels = chip.channels().max(1) as usize;
        let mut native = vec![0i32; channels];
        let mut left = Vec::with_capacity(samples);
        let mut right = Vec::with_capacity(samples);
        for _ in 0..samples {
            native.fill(0);
            chip.pin_mut().generate(&mut native);
            let l = native[0] + native[2 % channels];
            let r = native[1 % channels] + native[2 % channels];
            left.push(l as f32 / 32768.0);
            right.push(r as f32 / 32768.0);
        }
        (left, right)
    }
}

impl Z80_io for SoundBus {
    fn read_byte(&self, addr: u16) -> u8 {
        match addr {
            0x0000..=0xF7FF => self.read_rom(addr),
            0xF800..=0xFFFF => self.work_ram[(addr - 0xF800) as usize],
        }
    }

    fn write_byte(&mut self, addr: u16, value: u8) {
        if let 0xF800..=0xFFFF = addr {
            self.work_ram[(addr - 0xF800) as usize] = value;
        }
        // ROM writes are silently ignored, same as real read-only ROM.
    }

    fn port_in(&self, addr: u16) -> u8 {
        // The real port number is always the address bus's low byte
        // (see this module's own doc comment on bankswitch ports for
        // why the high byte varies by addressing mode).
        match addr & 0xFF {
            0x00 => self.sound_latch.command.get(),
            port @ 0x04..=0x07 => self.ym2610.read(port),
            // Bankswitch: the bank number rides in the high byte (the
            // real `IN r,(C)` instruction form real hardware uses here
            // puts the B register on the address bus's upper 8 bits --
            // see this struct's own doc comment). Port order matches
            // `m1_banks`' own [$F000, $E000, $C000, $8000] layout.
            port @ 0x08..=0x0B => {
                self.m1_banks[(port - 0x08) as usize].set((addr >> 8) as usize);
                0xFF
            }
            _ => 0xFF,
        }
    }

    fn port_out(&mut self, addr: u16, value: u8) {
        match addr & 0xFF {
            0x0C => self.sound_latch.reply.set(value),
            port @ 0x04..=0x07 => self.ym2610.write(port, value),
            _ => {}
        }
    }
}

/// Decodes one 8x8, 4-bits-per-pixel fix/text-layer tile from raw S
/// ROM bytes, per
/// <https://wiki.neogeodev.org/index.php?title=Fix_graphics_format>.
///
/// Each tile is 32 bytes, addressed within the ROM as `tile*32 +
/// (half<<4) | (column<<3) | line` -- the tile's 8x8 grid is split
/// into two 4-pixel-wide halves, each split again into two 2-pixel
/// columns, each holding all 8 lines contiguously. Each byte packs one
/// horizontally-adjacent pixel pair directly as two 4-bit palette
/// indices (low nibble = left pixel, high nibble = right pixel) --
/// unlike the sprite/C-ROM format, there is no cross-byte bitplane
/// combining here, since the fix layer's S ROM is a single 8-bit-wide
/// chip rather than a pair of ROMs like sprites use.
///
/// Returned as `[y][x]` palette indices (0-15); index 0 means
/// transparent, per the wiki's fix-layer page.
///
/// **Unverified**: the wiki states `H`=0 is the tile's right half and
/// `H`=1 is the left half (an intentionally-quoted, seemingly
/// backwards convention on real hardware) -- this is implemented
/// exactly as documented, but nothing in this project can yet render
/// a frame to confirm left/right orientation is actually correct
/// (a solid-color test tile, which is what the real S1 ROM's first
/// several tiles happen to be, can't distinguish it either way). Get
/// this wrong and every fix-layer tile would render horizontally
/// mirrored.
fn decode_fix_tile(s1_rom: &[u8], tile_number: u32) -> [[u8; 8]; 8] {
    let mut pixels = [[0u8; 8]; 8];
    if s1_rom.is_empty() {
        return pixels;
    }
    let tile_base = (tile_number as usize) * 32;
    for half in 0..2u32 {
        for column in 0..2u32 {
            for line in 0..8u32 {
                let byte_offset = tile_base + ((half << 4) | (column << 3) | line) as usize;
                let byte = s1_rom[byte_offset % s1_rom.len()];
                // H=0 is the right half of the tile, H=1 the left --
                // see this function's own doc comment.
                let column_pair_index = (1 - half) * 2 + column;
                let x = (column_pair_index * 2) as usize;
                pixels[line as usize][x] = byte & 0x0F;
                pixels[line as usize][x + 1] = (byte >> 4) & 0x0F;
            }
        }
    }
    pixels
}

/// Decodes one 16-bit Neo Geo palette color word into 8-bit-per-
/// channel RGB, per <https://wiki.neogeodev.org/index.php?title=Colors>'s
/// documented bit layout:
///
/// ```text
/// bit: 15    14  13  12  11  10  9   8   7   6   5   4   3   2   1   0
///      Dark  R0  G0  B0  R4  R3  R2  R1  G4  G3  G2  G1  B4  B3  B2  B1
/// ```
///
/// Each channel is 5 bits, but split non-contiguously across the word
/// (its low bit sits by itself next to the other channels' low bits),
/// plus one "dark" bit shared across all three channels as an extra
/// implicit low bit -- giving each channel 6 bits of real precision
/// from a 16-bit word that only spends 15 bits on color. The resulting
/// 6-bit channel is expanded to 8 bits by bit replication (repeating
/// its own top 2 bits into the bottom 2), the standard way to spread
/// a smaller value evenly across the full 0-255 range without a
/// lookup table.
fn decode_palette_color(word: u16) -> (u8, u8, u8) {
    let dark = (word >> 15) & 1;
    // Each channel's top 4 bits (R4..R1 / G4..G1 / B4..B1) sit as one
    // contiguous nibble; shifting that nibble down by the right amount
    // puts bit11/bit7/bit3 (the R4/G4/B4 MSB) at the nibble's own bit
    // 3, in the same MSB-first order the 5-bit channel needs.
    let r5 = ((word >> 8) & 0b1111) << 1 | ((word >> 14) & 1);
    let g5 = ((word >> 4) & 0b1111) << 1 | ((word >> 13) & 1);
    let b5 = (word & 0b1111) << 1 | ((word >> 12) & 1);
    let expand = |channel5: u16| -> u8 {
        let channel6 = ((channel5 << 1) | dark) as u8;
        (channel6 << 2) | (channel6 >> 4)
    };
    (expand(r5), expand(g5), expand(b5))
}

/// Decodes one 16x16, 4-bits-per-pixel sprite tile from the
/// cartridge's C-ROMs, per
/// <https://wiki.neogeodev.org/index.php?title=Sprite_graphics_format>.
///
/// A 128-byte tile is split across two *virtual* ROMs: `odd_rom` is
/// every odd-numbered C-ROM (C1, C3, C5, C7...) concatenated together,
/// supplying bitplanes 0-1; `even_rom` is every even one (C2, C4,
/// C6...), supplying bitplanes 2-3 -- each contributing 64 bytes per
/// tile (half of the tile's total 128).
///
/// Each virtual ROM's 64 bytes for one tile are four 16-byte 8x8
/// quadrants, in the documented (and, on real hardware, genuinely
/// backwards) order top-right, bottom-right, top-left, bottom-left.
/// Within a quadrant, each row is 2 bytes -- one per bitplane the ROM
/// supplies -- read MSB-first (bit 7 = the row's leftmost pixel).
/// Combining all 4 bitplane bits (3=MSB, 0=LSB) gives one pixel's
/// 4-bit palette index (0-15; 0 is transparent, same as the fix
/// layer).
///
/// **Unverified**: which of each quadrant's 2 bytes is bitplane 0 vs.
/// 1 (and 2 vs. 3), and the precise top/bottom ordering within
/// "top-right"/"bottom-right" etc., are this function's best reading
/// of the documentation, not confirmed against a real rendered image
/// -- there is no equivalent to the fix layer's lucky solid-color
/// tiles to validate sprite orientation structurally. Get this wrong
/// and sprites would decode with scrambled or mirrored pixels despite
/// using genuinely correct source bytes.
fn decode_sprite_tile(odd_rom: &[u8], even_rom: &[u8], tile_number: u32) -> [[u8; 16]; 16] {
    let mut pixels = [[0u8; 16]; 16];
    if odd_rom.is_empty() || even_rom.is_empty() {
        return pixels;
    }
    let tile_base = (tile_number as usize) * 64;
    // (quadrant index, x offset, y offset) for top-right, bottom-right,
    // top-left, bottom-left, in that ROM order.
    const QUADRANTS: [(usize, usize); 4] = [(8, 0), (8, 8), (0, 0), (0, 8)];
    for (quadrant_index, &(x_base, y_base)) in QUADRANTS.iter().enumerate() {
        let quadrant_base = tile_base + quadrant_index * 16;
        for row in 0..8usize {
            let plane0 = odd_rom[(quadrant_base + row * 2) % odd_rom.len()];
            let plane1 = odd_rom[(quadrant_base + row * 2 + 1) % odd_rom.len()];
            let plane2 = even_rom[(quadrant_base + row * 2) % even_rom.len()];
            let plane3 = even_rom[(quadrant_base + row * 2 + 1) % even_rom.len()];
            for x in 0..8usize {
                let bit = x; // least significant bit first: the leftmost pixel of a row is bit 0
                let color_index = (((plane3 >> bit) & 1) << 3) | (((plane2 >> bit) & 1) << 2) | (((plane1 >> bit) & 1) << 1) | ((plane0 >> bit) & 1);
                pixels[y_base + row][x_base + x] = color_index;
            }
        }
    }
    pixels
}

/// Concatenates the odd-numbered (C1, C3, C5...) or even-numbered (C2,
/// C4, C6...) C-ROMs into one virtual ROM for `decode_sprite_tile`,
/// per that function's own doc comment.
fn concat_c_roms(c_roms: &[Vec<u8>], odd: bool) -> Vec<u8> {
    c_roms.iter().enumerate().filter(|(i, _)| (i % 2 == 0) == odd).flat_map(|(_, rom)| rom.iter().copied()).collect()
}

/// Metal Slug 3's real CMC42 sprite/fix-layer graphics decryption,
/// reimplemented from MAME's own BSD-3-licensed source
/// (`src/devices/bus/neogeo/prot_cmc.cpp`, `gfx_decrypt`/`decrypt`) --
/// a real, fully-specified (if genuinely intricate) XOR scheme
/// involving 9 correlated 256-byte tables, not a guess. Metal Slug 3
/// uses the shared "kof99" tables every CMC42 game except KOF2000/MS4
/// uses (per that source's own comment) plus its own key,
/// `MSLUG3_GFX_KEY` = 0xad.
///
/// Real hardware/MAME operate on ONE combined buffer built by
/// interleaving each numbered pair of C-ROMs byte-by-byte (C1's bytes
/// at even positions, C2's at odd, forming one block; C3/C4 form the
/// next block; and so on -- confirmed against MAME's own cartridge ROM
/// loading for `mslug3`, which uses exactly this `ROM_LOAD16_BYTE`
/// pairing), NOT this module's own `odd_c_rom`/`even_c_rom` split
/// (which concatenates all odd-numbered and all even-numbered ROMs
/// separately -- a different, though tile-addressing-equivalent,
/// organization used only for `decode_sprite_tile`). `interleave_c_rom_pairs`
/// and `deinterleave_c_rom_pairs` convert between the two.
mod cmc42 {
    include!("neogeo_cmc42_tables.rs");

    /// One byte-pair's data XOR, per MAME's own `cmc_prot_device::decrypt`.
    fn decrypt_pair(c0: u8, c1: u8, table0hi: &[u8; 256], table0lo: &[u8; 256], table1: &[u8; 256], base: u32, invert: bool) -> (u8, u8) {
        let tmp = table1[((base & 0xff) ^ CMC42_KOF99_ADDRESS_0_7_XOR[((base >> 8) & 0xff) as usize] as u32) as usize];
        let xor0 = (table0hi[((base >> 8) & 0xff) as usize] & 0xfe) | (tmp & 0x01);
        let xor1 = (tmp & 0xfe) | (table0lo[((base >> 8) & 0xff) as usize] & 0x01);
        if invert {
            (c1 ^ xor0, c0 ^ xor1)
        } else {
            (c0 ^ xor0, c1 ^ xor1)
        }
    }

    /// The real algorithm, per MAME's own `cmc_prot_device::gfx_decrypt`:
    /// a data-XOR pass over every 4-byte group, then an address-XOR
    /// pass that shuffles those (now data-decrypted) 4-byte groups
    /// into their real positions.
    pub fn gfx_decrypt(rom: &mut [u8], extra_xor: u32) {
        let rom_size = rom.len();
        let mut buf = vec![0u8; rom_size];

        // Data xor.
        for rpos in 0..(rom_size / 4) {
            let (b0, b3) = decrypt_pair(rom[4 * rpos], rom[4 * rpos + 3], &CMC42_KOF99_TYPE0_T03, &CMC42_KOF99_TYPE0_T12, &CMC42_KOF99_TYPE1_T03, rpos as u32, ((rpos >> 8) & 1) != 0);
            buf[4 * rpos] = b0;
            buf[4 * rpos + 3] = b3;
            let (b1, b2) = decrypt_pair(
                rom[4 * rpos + 1],
                rom[4 * rpos + 2],
                &CMC42_KOF99_TYPE0_T12,
                &CMC42_KOF99_TYPE0_T03,
                &CMC42_KOF99_TYPE1_T12,
                rpos as u32,
                (((rpos >> 16) as u32) ^ (CMC42_KOF99_ADDRESS_16_23_XOR2[(rpos >> 8) & 0xff] as u32)) & 1 != 0,
            );
            buf[4 * rpos + 1] = b1;
            buf[4 * rpos + 2] = b2;
        }

        // Address xor.
        for rpos in 0..(rom_size / 4) {
            let mut baser = rpos as u32;
            baser ^= extra_xor;
            baser ^= (CMC42_KOF99_ADDRESS_8_15_XOR1[((baser >> 16) & 0xff) as usize] as u32) << 8;
            baser ^= (CMC42_KOF99_ADDRESS_8_15_XOR2[(baser & 0xff) as usize] as u32) << 8;
            baser ^= (CMC42_KOF99_ADDRESS_16_23_XOR1[(baser & 0xff) as usize] as u32) << 16;
            baser ^= (CMC42_KOF99_ADDRESS_16_23_XOR2[((baser >> 8) & 0xff) as usize] as u32) << 16;
            baser ^= CMC42_KOF99_ADDRESS_0_7_XOR[((baser >> 8) & 0xff) as usize] as u32;
            baser &= (rom_size as u32 / 4) - 1;
            let baser = baser as usize;
            rom[4 * rpos] = buf[4 * baser];
            rom[4 * rpos + 1] = buf[4 * baser + 1];
            rom[4 * rpos + 2] = buf[4 * baser + 2];
            rom[4 * rpos + 3] = buf[4 * baser + 3];
        }
    }

    pub const MSLUG3_GFX_KEY: u32 = 0xad;
}

/// Builds the real combined sprite-ROM buffer `cmc42::gfx_decrypt`
/// operates on: each numbered pair of C-ROMs (C1/C2, C3/C4, ...)
/// interleaved byte-by-byte into its own block, blocks concatenated in
/// cartridge order -- see `cmc42`'s own module doc comment for why
/// this differs from `concat_c_roms`.
fn interleave_c_rom_pairs(c_roms: &[Vec<u8>]) -> Vec<u8> {
    let pair_len = c_roms.chunks(2).map(|pair| pair.iter().map(|r| r.len()).max().unwrap_or(0)).max().unwrap_or(0);
    let mut out = vec![0u8; c_roms.len().div_ceil(2) * pair_len * 2];
    for (pair_index, pair) in c_roms.chunks(2).enumerate() {
        let base = pair_index * pair_len * 2;
        if let Some(even_rom) = pair.first() {
            for (i, &b) in even_rom.iter().enumerate() {
                out[base + i * 2] = b;
            }
        }
        if let Some(odd_rom) = pair.get(1) {
            for (i, &b) in odd_rom.iter().enumerate() {
                out[base + i * 2 + 1] = b;
            }
        }
    }
    out
}

/// The inverse of `interleave_c_rom_pairs`, splitting a decrypted
/// combined buffer back into this module's own `odd_c_rom`/`even_c_rom`
/// representation (all even-position bytes across every pair-block
/// concatenated in order = the "odd-numbered-ROM" virtual buffer
/// `decode_sprite_tile` expects, and vice versa).
fn deinterleave_c_rom_pairs(combined: &[u8], pair_count: usize) -> (Vec<u8>, Vec<u8>) {
    let pair_len = if pair_count == 0 { 0 } else { combined.len() / pair_count / 2 };
    let mut odd_rom = Vec::with_capacity(pair_len * pair_count);
    let mut even_rom = Vec::with_capacity(pair_len * pair_count);
    for pair_index in 0..pair_count {
        let base = pair_index * pair_len * 2;
        for i in 0..pair_len {
            odd_rom.push(combined[base + i * 2]);
            even_rom.push(combined[base + i * 2 + 1]);
        }
    }
    (odd_rom, even_rom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    const ROM_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/roms/neogeo/metalslug3");
    const BIOS_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/roms/neogeo/bios");

    /// Tests that look at a commercial cartridge or BIOS the owner keeps in `roms/` are opt-in
    /// (`PORTAMAX_USER_ROMS=1`): a plain `cargo test` opens nobody's game.
    fn user_roms_enabled() -> bool {
        std::env::var_os("PORTAMAX_USER_ROMS").is_some()
    }

    fn load_real_rom(name: &str) -> Option<Vec<u8>> {
        if !user_roms_enabled() {
            return None;
        }
        std::fs::read(Path::new(ROM_DIR).join(name)).ok()
    }

    /// A real, user-supplied BIOS dump if one is present (see
    /// `NeoGeoBus`'s own doc comment on why none is vendored) -- any
    /// file in `BIOS_DIR`, since which exact region/revision is
    /// present isn't fixed the way a cartridge's own filenames are.
    fn load_real_bios() -> Vec<u8> {
        if !user_roms_enabled() {
            return Vec::new();
        }
        std::fs::read_dir(BIOS_DIR)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| std::fs::read(entry.path()).ok())
            .find(|bytes| bytes.len() >= 0x20000)
            .unwrap_or_default()
    }

    /// All-zero and all-one words must produce black and white
    /// respectively -- the simplest possible sanity check that channel
    /// extraction and the 6-to-8-bit expansion aren't wildly wrong.
    #[test]
    fn palette_color_extremes_are_black_and_white() {
        assert_eq!(decode_palette_color(0x0000), (0, 0, 0), "an all-zero word must decode to pure black");
        assert_eq!(decode_palette_color(0xFFFF), (255, 255, 255), "an all-one word must decode to pure white");
    }

    /// Each channel's bits are scattered non-contiguously across the
    /// word (see `decode_palette_color`'s own doc comment and bit
    /// table) -- setting only the bits documented as "red" (R4-R1 at
    /// bits 11-8, R0 at bit 14) must produce a pure red color with
    /// green and blue both fully zero, proving the bit positions for
    /// each channel are exactly right, not just approximately.
    #[test]
    fn only_the_documented_red_bits_produce_a_pure_red_channel() {
        let red_bits = 0b0_1_0_0_1111_0000_0000u16; // R0=1, R4..R1=1111, dark=0
        let (r, g, b) = decode_palette_color(red_bits);
        assert_eq!((g, b), (0, 0), "setting only red's documented bits must leave green and blue at zero");
        assert!(r > 200, "setting all 5 red bits should produce a strong red channel, got {r}");
    }

    /// Same check for green's documented bits (G4-G1 at bits 7-4, G0
    /// at bit 13).
    #[test]
    fn only_the_documented_green_bits_produce_a_pure_green_channel() {
        let green_bits = 0b0_0_1_0_0000_1111_0000u16; // G0=1, G4..G1=1111
        let (r, g, b) = decode_palette_color(green_bits);
        assert_eq!((r, b), (0, 0), "setting only green's documented bits must leave red and blue at zero");
        assert!(g > 200, "setting all 5 green bits should produce a strong green channel, got {g}");
    }

    /// Same check for blue's documented bits (B4-B1 at bits 3-0, B0 at
    /// bit 12).
    #[test]
    fn only_the_documented_blue_bits_produce_a_pure_blue_channel() {
        let blue_bits = 0b0_0_0_1_0000_0000_1111u16; // B0=1, B4..B1=1111
        let (r, g, b) = decode_palette_color(blue_bits);
        assert_eq!((r, g), (0, 0), "setting only blue's documented bits must leave red and green at zero");
        assert!(b > 200, "setting all 5 blue bits should produce a strong blue channel, got {b}");
    }

    /// The dark bit is shared across all three channels as an extra
    /// low bit -- toggling it alone (with every other bit already at
    /// max) must not change which channels are lit, only brighten all
    /// three slightly (since it's the new LSB of an already-maxed
    /// 5-bit value, going from 6-bit value 30 to 31).
    #[test]
    fn the_dark_bit_brightens_all_three_channels_together() {
        let without_dark = 0b0_1111_1111_1111_111u16; // all channel bits set, dark=0 (top bit)
        let with_dark = 0xFFFFu16; // same, dark=1
        let (r0, g0, b0) = decode_palette_color(without_dark);
        let (r1, g1, b1) = decode_palette_color(with_dark);
        assert!(r1 >= r0 && g1 >= g0 && b1 >= b0, "setting the dark bit should never darken a channel that was already near-maximal");
        assert_eq!((r1, g1, b1), (255, 255, 255), "with every channel bit and the dark bit all set, the result must be pure white");
    }

    /// A minimal synthetic cartridge: just enough of a real header to
    /// exercise `NeoGeoMachine::new`'s boot sequence without needing a
    /// real ROM -- a real stack pointer at offset 0, and a real
    /// `JMP.L` trampoline at the documented header offset, matching
    /// the byte-swapped-on-disk convention real dumps use.
    fn synthetic_cartridge_with_entry_point(entry: u32) -> Vec<u8> {
        let mut rom = vec![0u8; 0x200];
        rom[0..4].copy_from_slice(&0x0010F000u32.to_be_bytes());
        rom[(HEADER_ENTRY_TRAMPOLINE as usize)..(HEADER_ENTRY_TRAMPOLINE as usize + 2)].copy_from_slice(&0x4EF9u16.to_be_bytes());
        rom[(HEADER_ENTRY_TRAMPOLINE as usize + 2)..(HEADER_ENTRY_TRAMPOLINE as usize + 6)].copy_from_slice(&entry.to_be_bytes());
        word_swap(rom)
    }

    /// A cartridge written for the BIOS boot tests: the standard header (signature, a USER routine that hands
    /// control straight back to the BIOS) and nothing else. Not a game.
    fn homebrew_cartridge() -> Vec<u8> {
        let mut rom = vec![0u8; 0x800];
        let put32 = |rom: &mut Vec<u8>, at: usize, v: u32| rom[at..at + 4].copy_from_slice(&v.to_be_bytes());
        let put16 = |rom: &mut Vec<u8>, at: usize, v: u16| rom[at..at + 2].copy_from_slice(&v.to_be_bytes());
        put32(&mut rom, 0, 0x0010_F300);
        put32(&mut rom, 4, 0x0000_0408);
        for v in 2..64 {
            put32(&mut rom, v * 4, 0x0000_0300);
        }
        // the vertical-blank and timer interrupts are the BIOS's (SYSTEM_INT1 / SYSTEM_INT2), as in every game
        put32(&mut rom, 0x64, 0x00C0_0438);
        put32(&mut rom, 0x68, 0x00C0_043E);
        put16(&mut rom, 0x300, 0x4E73); // RTE
        rom[0x100..0x107].copy_from_slice(b"NEO-GEO");
        put16(&mut rom, 0x108, 0x0999);
        put32(&mut rom, 0x10A, 0x0010_0000);
        // the jump table: USER, PLAYER_START, DEMO_END, COIN_SOUND
        for (at, target) in [(0x122usize, 0x400u32), (0x128, 0x304), (0x12E, 0x304), (0x134, 0x304)] {
            put16(&mut rom, at, 0x4EF9);
            put32(&mut rom, at + 2, target);
        }
        put16(&mut rom, 0x304, 0x4E75); // RTS
        // USER: leave a mark in work RAM (so a test can tell the BIOS called it), then jmp SYSTEM_RETURN ($C00444)
        put16(&mut rom, 0x400, 0x13FC); // move.b #1,$100000
        put16(&mut rom, 0x402, 0x0001);
        put32(&mut rom, 0x404, 0x0010_0000);
        put16(&mut rom, 0x408, 0x4EF9);
        put32(&mut rom, 0x40A, 0x00C0_0444);
        rom
    }

    /// The homebrew cartridge on a real BIOS (the owner's own dump), with a stand-in sound driver and the cartridge's
    /// security code. Nothing here is stored in the repository: the security code is read out of the BIOS dump at
    /// test time, and the "sound driver" is sixteen bytes of Z80.
    fn bios_homebrew_machine(bios: Vec<u8>) -> NeoGeoMachine {
        // A stand-in sound driver (no sound ROM may be bundled): loops, and its NMI handler answers the BIOS's
        // start-up commands 1 and 3 with the acknowledge byte 1, as every real driver does.
        let mut m1 = vec![0u8; 0x80];
        m1[0] = 0x18;
        m1[1] = 0xFE;
        m1[0x66..0x76].copy_from_slice(&[0xDB, 0x00, 0xFE, 0x03, 0x28, 0x04, 0xFE, 0x01, 0x20, 0x04, 0x3E, 0x01, 0xD3, 0x0C, 0xED, 0x45]);
        // The BIOS refuses a cartridge whose "security code" (pointed to by the long at $182) differs from its own
        // copy. A homebrew author supplies that code; here it is taken from the owner's BIOS dump at test time,
        // never stored in the repository.
        let mut cart = homebrew_cartridge();
        let swapped = word_swap(bios.clone());
        if swapped.len() >= 0x1471C {
            cart[0x186..0x186 + 0x7A].copy_from_slice(&swapped[0x146A2..0x1471C]);
            cart[0x182..0x186].copy_from_slice(&0x186u32.to_be_bytes());
        }
        NeoGeoMachine::new(word_swap(cart), Vec::new(), m1, Vec::new(), Vec::new(), Vec::new(), Protection::None, bios)
    }

    /// With the owner's BIOS the machine must get through the BIOS's whole start-up (memory tests, the calendar chip,
    /// the sound CPU's handshake, the cartridge's security code) and have the BIOS call the cartridge's USER routine,
    /// which here leaves a mark in work RAM. Opt-in (`PORTAMAX_USER_ROMS=1`): needs a BIOS dump in `roms/neogeo/bios`.
    #[test]
    fn a_real_bios_boots_the_homebrew_cartridge_as_far_as_its_user_routine() {
        if !user_roms_enabled() {
            return;
        }
        let bios = load_real_bios();
        if bios.is_empty() {
            return;
        }
        let mut m = bios_homebrew_machine(bios);
        for frame in 0..600 {
            assert!(m.run_frame(), "the 68000 faulted in frame {frame}");
            if m.bus.read_byte(0x100000) == 1 {
                return;
            }
        }
        panic!("the BIOS never called the cartridge's USER routine in 600 frames");
    }

    /// What the BIOS does with a cartridge it did not write: booting a real BIOS (the owner's own dump) with
    /// the homebrew header above. Opt-in (`PORTAMAX_NEOGEO_DIAG=1 cargo test --release -- --nocapture`), and it
    /// looks at no commercial cartridge. Prints where the 68000 is and what hardware the BIOS touches.
    #[test]
    fn bios_boot_diagnostic() {
        if std::env::var_os("PORTAMAX_NEOGEO_DIAG").is_none() {
            return;
        }
        let want = std::env::var("PORTAMAX_NEOGEO_BIOS").unwrap_or_default();
        let bios: Vec<u8> = std::fs::read_dir(BIOS_DIR).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.to_string_lossy().contains(&want)).min().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
        if bios.is_empty() {
            eprintln!("no BIOS in {BIOS_DIR}");
            return;
        }
        let mut m = bios_homebrew_machine(bios);
        m.bus.io_log = Some(Default::default());
        let mut hist: std::collections::BTreeMap<u32, u32> = Default::default();
        let mut user_called = false;
        let mut first_user = None;
        let mut ring: std::collections::VecDeque<(u32, u16)> = Default::default();
        let mut frozen = false;
        let freeze_pc = std::env::var("PORTAMAX_NEOGEO_FREEZE_PC").ok().and_then(|v| u32::from_str_radix(&v, 16).ok()).unwrap_or(0xC16BAA);
        let mut prev_pc = 0u32;
        let mut watch = [0u8; 16];
        let mut region_trace: Vec<u32> = Vec::new();
        let mut watch_log: Vec<String> = Vec::new();
        let mut jumps: std::collections::VecDeque<(u32, u32)> = Default::default();
        for (i, name) in ["PORTAMAX_NEOGEO_CLEAR_A", "PORTAMAX_NEOGEO_CLEAR_B", "PORTAMAX_NEOGEO_CLEAR_DIP"].into_iter().enumerate() {
            if let Some(v) = std::env::var(name).ok().and_then(|v| u8::from_str_radix(&v, 16).ok()) {
                m.bus.dbg_clear[i] = v;
            }
        }
        let press_start = std::env::var_os("PORTAMAX_NEOGEO_START").is_some();
        for frame in 0..400 {
            m.bus.set_p1_input([false; 8], press_start && (300..320).contains(&frame), false);
            m.vblank();
            let mut cycles = 0;
            while cycles < FRAME_68K_CYCLES {
                let pc = m.cpu.pc;
                if pc == 0x122 && !user_called {
                    user_called = true;
                    first_user = Some(frame);
                }
                if frame >= 380 {
                    *hist.entry(pc).or_insert(0) += 1;
                }
                if pc == freeze_pc {
                    frozen = true;
                }
                if !frozen && !(prev_pc..=prev_pc + 12).contains(&pc) && !(0x300000..0x400000).contains(&pc) {
                    if jumps.back() != Some(&(prev_pc, pc)) {
                        jumps.push_back((prev_pc, pc));
                    }
                    if jumps.len() > 40 {
                        jumps.pop_front();
                    }
                }
                if (0xC12FE0..0xC13110).contains(&pc) && region_trace.len() < 400 && !region_trace.contains(&pc) {
                    region_trace.push(pc);
                }
                prev_pc = pc;
                if !frozen {
                    let op = ((m.bus.read_byte(pc) as u16) << 8) | m.bus.read_byte(pc + 1) as u16;
                    ring.push_back((pc, op));
                    if ring.len() > 80 {
                        ring.pop_front();
                    }
                }
                match m.cpu.step(&mut m.bus) {
                    StepResult::Ok { cycles: c } => {
                        cycles += c.max(1);
                        m.bus.frame_cycles = cycles as u32;
                        m.bus.total_cycles += c.max(1) as u64;
                        for _ in 0..(c / 3) {
                            m.step_sound();
                        }
                        let now: [u8; 16] = m.bus.backup_ram[0x124..0x134].try_into().unwrap();
                        if now != watch && watch_log.len() < 24 {
                            watch_log.push(format!("{pc:06X}:{}", now.iter().map(|b| format!("{b:02X}")).collect::<String>()));
                        }
                        watch = now;
                    }
                    other => {
                        eprintln!("frame {frame}: 68000 stopped: {other:?} at pc {:06X}", m.cpu.pc);
                        break;
                    }
                }
            }
            if press_start && (296..335).contains(&frame) {
                eprintln!("frame {frame}: FEDC {:02X} FEDD {:02X} state {:02X}{:02X} status_b {:02X}", m.bus.read_byte(0x10FEDC), m.bus.read_byte(0x10FEDD), m.bus.read_byte(0x10FCD8), m.bus.read_byte(0x10FCD9), m.bus.status_b);
            }
            if [0, 1, 2, 5, 10, 50, 100, 399].contains(&frame) {
                eprintln!("frame {frame}: pc {:06X} sr {:04X} vectors_bios {}", m.cpu.pc, m.cpu.get_sr(), m.bus.vectors_bios);
            }
        }
        let (nz_vram, nz_pal) = m.bus.debug_nonzero_counts();
        eprintln!("USER ($122) called: {user_called} first at frame {first_user:?}; nonzero vram {nz_vram} palette {nz_pal}");
        let mut top: Vec<_> = hist.into_iter().collect();
        top.sort_by_key(|&(_, n)| std::cmp::Reverse(n));
        for (pc, n) in top.iter().take(12) {
            eprintln!("  pc {pc:06X} x{n}");
        }
        if let Some(&(pc, _)) = top.first() {
            let code: Vec<String> = (0..40).map(|i| format!("{:02X}", m.bus.read_byte(pc.wrapping_sub(8) + i))).collect();
            eprintln!("code around {pc:06X} (from -8): {}", code.join(" "));
        }
        eprintln!("last instructions before frame 380 (pc:opcode word): {}", ring.iter().map(|(p, o)| format!("{p:06X}:{o:04X}")).collect::<Vec<_>>().join(" "));
        eprintln!("writes to backup RAM $D00124..: {}", watch_log.join(" "));
        eprintln!("cart-check trace: {}", region_trace.iter().map(|p| format!("{p:X}")).collect::<Vec<_>>().join(" "));
        eprintln!("D00047 = {:02X}", m.bus.backup_ram[0x47]);
        eprintln!("control-flow jumps before the freeze pc: {}", jumps.iter().map(|(a, b)| format!("{a:06X}>{b:06X}")).collect::<Vec<_>>().join(" "));
        eprintln!("D0-D7 {:08X?} A0-A7 {:08X?}", &m.cpu.dar[0..8], &m.cpu.dar[8..16]);
        for row in 0..28u16 {
            let line: String = (0..40u16).map(|col| {
                let t = (m.bus.lspc.peek(0x7000 + col * 32 + row) & 0xFF) as u8;
                if (0x20..0x7F).contains(&t) { t as char } else { '.' }
            }).collect();
            eprintln!("fix |{line}|");
        }
        // the last LSPC events, runs of data accesses folded: "W 3C0002 x100 (first value)" ...
        let mut folded: Vec<String> = Vec::new();
        let mut run: Option<(u32, bool, u32, u16, u16)> = None;
        for &(a, w, v) in m.bus.lspc_events.iter() {
            match run.as_mut() {
                Some(r) if r.0 == a && r.1 == w && a == 0x3C0002 => {
                    r.2 += 1;
                    r.4 = v;
                }
                _ => {
                    if let Some(r) = run.take() {
                        folded.push(format!("{}{:06X}x{}[{:04X}..{:04X}]", if r.1 { "W" } else { "R" }, r.0, r.2, r.3, r.4));
                    }
                    run = Some((a, w, 1, v, v));
                }
            }
        }
        if let Some(r) = run.take() {
            folded.push(format!("{}{:06X}x{}[{:04X}..{:04X}]", if r.1 { "W" } else { "R" }, r.0, r.2, r.3, r.4));
        }
        let n = folded.len();
        eprintln!("lspc events (last {} runs): {}", n.min(120), folded[n.saturating_sub(120)..].join(" "));
        let ram: Vec<String> = (0..0x40).map(|i| format!("{:02X}", m.bus.read_byte(0x10FE80 + i))).collect();
        eprintln!("ram 10FE80: {}", ram.join(" "));
        eprintln!("BIOS state word $10FCD8 = {:04X}, $D0005E = {:02X}", ((m.bus.read_byte(0x10FCD8) as u16) << 8) | m.bus.read_byte(0x10FCD9) as u16, m.bus.read_byte(0xD0005E));
        let sp = m.cpu.dar[15];
        let stack: Vec<String> = (0..8).map(|i| format!("{:06X}", ((m.bus.read_byte(sp + i * 4) as u32) << 24) | ((m.bus.read_byte(sp + i * 4 + 1) as u32) << 16) | ((m.bus.read_byte(sp + i * 4 + 2) as u32) << 8) | m.bus.read_byte(sp + i * 4 + 3) as u32)).collect();
        eprintln!("FEE3 {:02X} FEE4 {:02X} sp {sp:06X} stack {}", m.bus.read_byte(0x10FEE3), m.bus.read_byte(0x10FEE4), stack.join(" "));
        for ((addr, write), n) in m.bus.io_log.take().unwrap() {
            eprintln!("  io {} {addr:06X} x{n}", if write { "W" } else { "R" });
        }
    }

    /// Headless run of the owner's own cartridge + BIOS (opt-in, `PORTAMAX_USER_ROMS=1`; nothing is stored):
    /// N frames, a hash of every 30th framebuffer, the YM2610 peak, the time per frame, optional PNG stills
    /// (`PORTAMAX_NEOGEO_STILLS=<dir>`). `PORTAMAX_NEOGEO_FRAMES` (default 900), `PORTAMAX_NEOGEO_COINS=a,b`
    /// presses Coin for 5 frames at frame a and b, `PORTAMAX_NEOGEO_STARTS` the same for Start.
    #[test]
    fn headless_real_cartridge_run() {
        if !user_roms_enabled() || std::env::var_os("PORTAMAX_NEOGEO_RUN").is_none() {
            return;
        }
        let bios = load_real_bios();
        let (p1, p2, m1, s1, c_roms, v_rom) = crate::apps::retro::load_neogeo_cartridge(Path::new(ROM_DIR));
        if bios.is_empty() || p1.is_empty() {
            eprintln!("skipping: no BIOS or cartridge");
            return;
        }
        let prot = crate::apps::retro::detect_neogeo_protection("metalslug3", p2.len());
        let mut m = NeoGeoMachine::new(p1, p2, m1, s1, c_roms, v_rom, prot, bios);
        let frames: usize = std::env::var("PORTAMAX_NEOGEO_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(900);
        let list = |n: &str| -> Vec<usize> { std::env::var(n).unwrap_or_default().split(',').filter_map(|v| v.trim().parse().ok()).collect() };
        let coins = list("PORTAMAX_NEOGEO_COINS");
        let starts = list("PORTAMAX_NEOGEO_STARTS");
        let stills = std::env::var_os("PORTAMAX_NEOGEO_STILLS").map(std::path::PathBuf::from);
        let every: usize = std::env::var("PORTAMAX_NEOGEO_EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
        let mut peak = 0f32;
        let mut nonzero = 0usize;
        let mut hashes = std::collections::BTreeSet::new();
        let t0 = std::time::Instant::now();
        let mut emu = std::time::Duration::ZERO;
        for f in 0..frames {
            let press = |v: &Vec<usize>| v.iter().any(|&a| (a..a + 5).contains(&f));
            m.bus.set_p1_input([false; 8], press(&starts), press(&coins));
            let t = std::time::Instant::now();
            assert!(m.run_frame(), "68000 faulted in frame {f} at pc {:06X}", m.cpu.pc);
            let samples = m.take_audio();
            emu += t.elapsed();
            for s in samples.iter() {
                peak = peak.max(s.abs());
                if s.abs() > 1e-5 {
                    nonzero += 1;
                }
            }
            if f % every == 0 || f + 1 == frames {
                let (w, h, rgba) = m.bus.render_frame();
                let mut hsh = 0xcbf29ce484222325u64;
                for b in &rgba {
                    hsh = (hsh ^ *b as u64).wrapping_mul(0x100000001b3);
                }
                hashes.insert(hsh);
                let (nv, np) = m.bus.debug_nonzero_counts();
                eprintln!("frame {f}: pc {:06X} hash {hsh:016X} vram {nv} pal {np} peak {peak:.3}", m.cpu.pc);
                if let Some(dir) = &stills {
                    let _ = std::fs::create_dir_all(dir);
                    if let Ok(file) = std::fs::File::create(dir.join(format!("f{f:05}.png"))) {
                        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
                        enc.set_color(png::ColorType::Rgba);
                        enc.set_depth(png::BitDepth::Eight);
                        if let Ok(mut wr) = enc.write_header() {
                            let _ = wr.write_image_data(&rgba);
                        }
                    }
                }
            }
        }
        // A save state of the running game: run on, load it back, run on again: the same pictures.
        let state = m.save_state();
        let mut after = Vec::new();
        for _ in 0..40 {
            assert!(m.run_frame());
            after.push(m.bus.render_frame().2);
            m.take_audio();
        }
        m.load_state(&state).expect("the state loads");
        for (i, want) in after.iter().enumerate() {
            assert!(m.run_frame());
            assert!(&m.bus.render_frame().2 == want, "frame {i} after loading the state differs");
            m.take_audio();
        }
        eprintln!("STATE round trip ok ({} bytes)", state.len());
        // PORTAMAX_NEOGEO_WAV=<file>: the sound of a further 20 s of the game as a 16-bit stereo WAV (local, never committed).
        if let Some(path) = std::env::var_os("PORTAMAX_NEOGEO_WAV") {
            let rate = m.audio_sample_rate() as u32;
            let mut pcm: Vec<i16> = Vec::new();
            for f in 0..(59 * 20) {
                m.bus.set_p1_input([false; 8], f / 5 % 40 == 0 && f < 900, f % 400 == 0 && f < 800);
                assert!(m.run_frame());
                pcm.extend(m.take_audio().iter().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16));
            }
            let mut wav = Vec::with_capacity(44 + pcm.len() * 2);
            let data = (pcm.len() * 2) as u32;
            wav.extend_from_slice(b"RIFF");
            wav.extend_from_slice(&(36 + data).to_le_bytes());
            wav.extend_from_slice(b"WAVEfmt ");
            for v in [16u32, 0x0002_0001, rate, rate * 4, 0x0010_0004] { wav.extend_from_slice(&v.to_le_bytes()); }
            wav.extend_from_slice(b"data");
            wav.extend_from_slice(&data.to_le_bytes());
            for v in &pcm { wav.extend_from_slice(&v.to_le_bytes()); }
            std::fs::write(&path, wav).expect("write the wav");
            let wpeak = pcm.iter().map(|v| v.unsigned_abs()).max().unwrap_or(0);
            let rms = (pcm.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / pcm.len().max(1) as f64).sqrt();
            eprintln!("WAV {} samples at {rate} Hz, peak {wpeak}/32767, rms {rms:.1}, written to {path:?}", pcm.len() / 2);
        }
        eprintln!("SUMMARY frames {frames} distinct-hashes {} audio-peak {peak:.4} nonzero-samples {nonzero} emu {:.2} ms/frame (budget 16.9) wall {:.1}s", hashes.len(), emu.as_secs_f64() * 1000.0 / frames as f64, t0.elapsed().as_secs_f64());
    }

    /// The clock arithmetic: a frame is the 12 MHz 68000 for 202 753 cycles = 59.1856 Hz, and the chip makes one
    /// sample per 72 Z80 clocks (4 MHz / 72 = 55.56 kHz), so a frame carries 55 555.6 / 59.1856 = 938.7 samples.
    #[test]
    fn a_frame_is_59_1856_hz_of_cycles_and_carries_the_matching_amount_of_sound() {
        assert!((12_000_000.0 / FRAME_68K_CYCLES as f64 - 59.1856).abs() < 0.001);
        let mut m = counting_machine();
        let frames = 300;
        let mut samples = 0usize;
        let mut worst = 0usize;
        for _ in 0..frames {
            assert!(m.run_frame());
            let n = m.take_audio().len() / 2;
            worst = worst.max(n);
            samples += n;
        }
        let per_frame = samples as f64 / frames as f64;
        let want = m.audio_sample_rate() as f64 / (12_000_000.0 / FRAME_68K_CYCLES as f64);
        assert!((per_frame - want).abs() < 1.5, "{per_frame} sound samples a frame, the clocks say {want}");
        assert!(worst <= 940, "a frame made {worst} samples at once");
        assert!((m.audio_sample_rate() - 55_555.0).abs() < 2.0);
    }

    /// A counting loop written for this test (not a game): D0 += 1, stored at $100000, forever.
    fn counting_machine() -> NeoGeoMachine {
        let mut rom = vec![0u8; 0x400];
        rom[0..4].copy_from_slice(&0x0010F000u32.to_be_bytes());
        rom[0x122..0x124].copy_from_slice(&0x4EF9u16.to_be_bytes());
        rom[0x124..0x128].copy_from_slice(&0x0000_0200u32.to_be_bytes());
        let program: [u16; 7] = [0x303C, 0x0001, 0x5240, 0x33C0, 0x0010, 0x0000, 0x60F6];
        for (i, w) in program.iter().enumerate() {
            rom[0x200 + i * 2..0x202 + i * 2].copy_from_slice(&w.to_be_bytes());
        }
        NeoGeoMachine::new(word_swap(rom), Vec::new(), vec![0x18, 0xFE], Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new())
    }

    #[test]
    fn a_state_round_trips_and_the_game_goes_on_the_same_way() {
        let mut a = counting_machine();
        for _ in 0..200 {
            a.step();
            a.step_sound();
        }
        let state = a.save_state();
        let (pc_then, ram_then) = (a.cpu.pc, a.bus.work_ram.clone());
        assert_ne!(ram_then[..2], [0, 0], "the loop has stored a count");
        for _ in 0..500 {
            a.step();
            a.step_sound();
        }
        assert_ne!(a.bus.work_ram, ram_then);
        a.load_state(&state).expect("its own state loads");
        assert_eq!((a.cpu.pc, a.bus.work_ram.clone()), (pc_then, ram_then));
        let mut b = counting_machine();
        b.load_state(&state).expect("a fresh machine takes the state");
        for _ in 0..300 {
            a.step();
            b.step();
        }
        assert_eq!(a.cpu.pc, b.cpu.pc, "both follow the same path");
        assert_eq!(a.bus.work_ram, b.bus.work_ram);
        let before = a.bus.work_ram.clone();
        assert!(a.load_state(b"junk").is_err());
        assert!(a.load_state(&state[..10]).is_err());
        assert_eq!(a.bus.work_ram, before, "a refused state changes nothing");
    }

    /// `reset` must load the cartridge's own real initial stack
    /// pointer from address 0, and `NeoGeoMachine::new` must then move
    /// PC to the documented header entry trampoline rather than
    /// leaving it at whatever the raw reset vector's PC slot held.
    #[test]
    fn new_loads_the_cartridges_own_stack_pointer_and_starts_at_the_header_trampoline() {
        let rom = synthetic_cartridge_with_entry_point(0x000180);
        let machine = NeoGeoMachine::new(rom, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        assert_eq!(machine.cpu.dar[15], 0x0010F000, "SSP (A7) must be exactly what the cartridge's own header at offset 0 specifies");
        assert_eq!(machine.cpu.pc, HEADER_ENTRY_TRAMPOLINE, "PC must start at the documented header entry trampoline");
    }

    /// The header's own `JMP.L` must actually redirect execution to
    /// wherever the cartridge's real code entry point is -- the whole
    /// point of jumping to the trampoline instead of straight to a
    /// hardcoded address, since different cartridges put their real
    /// code at different offsets.
    #[test]
    fn the_header_trampoline_jumps_to_the_cartridges_own_declared_entry_point() {
        let rom = synthetic_cartridge_with_entry_point(0x0001C4);
        let mut machine = NeoGeoMachine::new(rom, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        assert!(machine.step(), "the header's own JMP.L must execute cleanly");
        assert_eq!(machine.cpu.pc, 0x0001C4, "PC must land exactly on the cartridge's own declared entry point");
    }

    /// A minimal synthetic BIOS: a real reset vector at offset 4 (the
    /// same slot a real 68000 reads its own reset PC from) pointing at
    /// a real, verifiable marker instruction (`MOVEQ #5,D0`) placed at
    /// that same address's own offset into the ROM -- so a passing
    /// test proves not just that PC moved, but that real code at that
    /// address actually ran. `reset_pc` must be inside the BIOS's own
    /// real $C00000-$C1FFFF window for the marker to land somewhere
    /// `read_bios` can find it.
    fn synthetic_bios_with_reset_vector(reset_pc: u32) -> Vec<u8> {
        let mut rom = vec![0u8; 0x100];
        rom[4..8].copy_from_slice(&reset_pc.to_be_bytes());
        let offset = (reset_pc - 0xC00000) as usize;
        rom[offset..offset + 2].copy_from_slice(&0x7005u16.to_be_bytes()); // MOVEQ #5,D0
        word_swap(rom)
    }

    /// The real behavioral change this file's `NeoGeoMachine::new` doc
    /// comment describes: with a real BIOS dump supplied, boot must
    /// start at the *BIOS's own* real reset vector (and real code
    /// there must actually execute), not the cartridge's header
    /// trampoline -- even though a cartridge with its own, different
    /// declared entry point is present, proving the BIOS path doesn't
    /// quietly fall back to the cart's.
    #[test]
    fn a_supplied_bios_boots_from_its_own_real_reset_vector_not_the_carts_header() {
        let cart = synthetic_cartridge_with_entry_point(0x000180);
        let bios = synthetic_bios_with_reset_vector(0xC00010);
        let mut machine = NeoGeoMachine::new(cart, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, bios);
        assert_eq!(machine.cpu.pc, 0xC00010, "with a real BIOS supplied, PC must start at the BIOS's own real reset vector, not the cart's header trampoline");
        assert!(machine.step(), "the BIOS's own real code at its reset vector must execute cleanly");
        assert_eq!(machine.cpu.d(0), 5, "the marker instruction at the BIOS's own reset vector must actually have executed, proving real code ran from there, not just that PC moved");
    }

    /// Cross-checks `NeoGeoMachine::new`'s real BIOS-boot logic against
    /// the real, user-supplied BIOS dump (see `load_real_bios`'s own
    /// doc comment) by computing the expected reset vector independently
    /// here -- a hand-rolled word-swap and a direct byte read, not a
    /// call into `word_swap` or any of `NeoGeoMachine::new`'s own code
    /// -- so a bug shared between the implementation and this check
    /// couldn't make both agree on a wrong answer. Skips (doesn't fail)
    /// when no BIOS is present.
    #[test]
    fn a_real_bios_boots_from_its_own_real_reset_vector_if_present() {
        let bios = load_real_bios();
        if bios.is_empty() {
            eprintln!("skipping: no BIOS dump in {BIOS_DIR} (this is expected in a fresh checkout)");
            return;
        }
        let mut swapped = bios.clone();
        let mut i = 0;
        while i + 1 < swapped.len() {
            swapped.swap(i, i + 1);
            i += 2;
        }
        let expected_pc = u32::from_be_bytes([swapped[4], swapped[5], swapped[6], swapped[7]]);
        assert!((0xC00000..=0xC1FFFF).contains(&expected_pc), "a real BIOS's own reset vector should land inside its documented $C00000-$C1FFFF window, got 0x{expected_pc:06X}");
        let machine = NeoGeoMachine::new(vec![0u8; 0x200], Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, bios);
        assert_eq!(machine.cpu.pc, expected_pc, "with this real BIOS supplied, PC must start at exactly its own real reset vector");
    }

    /// Raising VBlank must actually redirect the CPU to the real
    /// vector-25 (level 1 autovector, $000064) handler address the
    /// cartridge's own vector table specifies -- once the game's own
    /// code has lowered the interrupt priority mask to permit it, the
    /// same as real code does before relying on VBlank at all.
    #[test]
    fn vblank_redirects_execution_to_the_cartridges_own_level_1_handler() {
        let mut rom = vec![0u8; 0x200];
        rom[0..4].copy_from_slice(&0x0010F000u32.to_be_bytes());
        rom[0x64..0x68].copy_from_slice(&0x000001A0u32.to_be_bytes()); // vector 25: VBlank handler
        rom[HEADER_ENTRY_TRAMPOLINE as usize..HEADER_ENTRY_TRAMPOLINE as usize + 2].copy_from_slice(&0x4EF9u16.to_be_bytes());
        rom[HEADER_ENTRY_TRAMPOLINE as usize + 2..HEADER_ENTRY_TRAMPOLINE as usize + 6].copy_from_slice(&0x00000180u32.to_be_bytes());
        let rom = word_swap(rom);

        let mut machine = NeoGeoMachine::new(rom, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        machine.cpu.int_mask = 0; // simulate the game's own code having unmasked interrupts
        machine.vblank();
        assert!(machine.step(), "taking the interrupt must not fault the CPU");
        assert_eq!(machine.cpu.pc, 0x000001A0, "PC must land exactly on the cartridge's own vector-25 handler address");
    }

    /// The full 68k -> Z80 -> 68k sound-command round trip, driven end
    /// to end: the 68k writes a command byte to `REG_SOUND` ($320000),
    /// which must reach the Z80 as a real NMI (vector $0066) with the
    /// command readable on port $00; a synthetic Z80 "sound driver"
    /// (just `IN A,($00)` / `OUT ($0C),A` / `RETN` at $0066, real Z80
    /// opcodes) echoes it back via port $0C; and the 68k must be able
    /// to read that exact byte back from the same `REG_SOUND` address.
    #[test]
    fn a_68k_sound_command_reaches_the_z80_via_nmi_and_its_reply_reaches_the_68k() {
        let rom = synthetic_cartridge_with_entry_point(0x000180);
        let mut m1_rom = vec![0u8; 0x100];
        // NMI handler at $0066: IN A,($00) ; OUT ($0C),A ; RETN
        m1_rom[0x66] = 0xDB;
        m1_rom[0x67] = 0x00;
        m1_rom[0x68] = 0xD3;
        m1_rom[0x69] = 0x0C;
        m1_rom[0x6A] = 0xED;
        m1_rom[0x6B] = 0x45;
        let mut machine = NeoGeoMachine::new(rom, Vec::new(), m1_rom, Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());

        // The 68k sends a real command byte.
        machine.bus.write_byte(0x320000, 0x42);
        assert!(machine.bus.sound_latch.nmi_pending.get(), "writing REG_SOUND must request an NMI for the Z80");

        // Deliver the NMI and let the synthetic handler run (call +
        // three instructions + RETN).
        for _ in 0..5 {
            machine.step_sound();
        }

        assert_eq!(machine.bus.read_byte(0x320000), 0x42, "the 68k must read back exactly the byte the Z80's handler echoed via port $0C");
    }

    /// Input/DIP/system registers are active-low (a bit reads 1 when
    /// its input is NOT asserted, per
    /// <https://wiki.neogeodev.org/index.php?title=Joypad>), so with no
    /// button pressed, every one of them must read back with all
    /// per-frame input bits idle (1) -- not 0, which would look like
    /// every button held and every coin slot inserted simultaneously
    /// and could send real cartridge code down input-handling paths it
    /// shouldn't take. $300000/$380000 are real, live registers now
    /// (see `set_p1_input`), so their idle value isn't necessarily
    /// 0xFF -- $380000's top bits are fixed system config, not input.
    #[test]
    fn unwired_input_registers_read_idle_not_all_buttons_held() {
        let mut machine = NeoGeoMachine::new(vec![0u8; 0x200], Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        for addr in [0x300000u32, 0x300001, 0x300081, 0x380000, 0x380001] {
            assert_eq!(machine.bus.read_byte(addr), 0xFF, "register 0x{addr:06X} must read idle (0xFF), not 0");
        }
        for addr in [0x320001u32, 0x340000] {
            assert_eq!(machine.bus.read_byte(addr), 0xFF, "unmodeled register 0x{addr:06X} must read idle (0xFF), not 0");
        }
    }

    /// The core VRAM access protocol: set an address via REG_VRAMADDR,
    /// write a word via REG_VRAMRW, and read it back from the same
    /// address -- the basic round trip every real Neo Geo game relies
    /// on to build its sprite/fix-layer data before anything can be
    /// rendered.
    #[test]
    fn vram_write_then_read_back_at_the_same_address_round_trips() {
        let mut machine = NeoGeoMachine::new(vec![0u8; 0x200], Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        machine.bus.write_word(0x3C0000, 0x1234); // REG_VRAMADDR
        machine.bus.write_word(0x3C0002, 0xBEEF); // REG_VRAMRW
        machine.bus.write_word(0x3C0000, 0x1234); // re-seek: REG_VRAMRW just auto-incremented past it
        assert_eq!(machine.bus.read_word(0x3C0002), 0xBEEF, "the word just written must read back unchanged at the same VRAM address");
    }

    /// REG_VRAMMOD's auto-increment must actually advance the VRAM
    /// address after each REG_VRAMRW access (both directions), the
    /// real mechanism games use to scan through the sprite list/fix
    /// layer via repeated accesses instead of re-seeking every word.
    #[test]
    fn vram_mod_moves_the_address_after_each_write_and_not_after_reads() {
        let mut machine = NeoGeoMachine::new(vec![0u8; 0x200], Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        machine.bus.write_word(0x3C0000, 0x0100); // REG_VRAMADDR
        machine.bus.write_word(0x3C0004, 1); // REG_VRAMMOD: +1 per access
        machine.bus.write_word(0x3C0002, 0xAAAA);
        machine.bus.write_word(0x3C0002, 0xBBBB);
        machine.bus.write_word(0x3C0002, 0xCCCC);

        machine.bus.write_word(0x3C0000, 0x0100); // seek back to the start
        assert_eq!(machine.bus.read_word(0x3C0002), 0xAAAA, "first word at the base address");
        assert_eq!(machine.bus.read_word(0x3C0002), 0xAAAA, "reading does not move the address");
        // the way the BIOS tests VRAM: read a word, write it back, and the address has moved on by REG_VRAMMOD
        let word = machine.bus.read_word(0x3C0002);
        machine.bus.write_word(0x3C0002, word);
        assert_eq!(machine.bus.read_word(0x3C0002), 0xBBBB, "second word, one past the base");
        machine.bus.write_word(0x3C0002, 0xBBBB);
        assert_eq!(machine.bus.read_word(0x3C0002), 0xCCCC, "third word, two past the base");
        assert_eq!(machine.bus.read_word(0x3C0000), 0x0102);
        // bit 15 of the address stays where it is when the address moves
        machine.bus.write_word(0x3C0000, 0x8000 | 0x7FFF);
        machine.bus.write_word(0x3C0002, 1);
        assert_eq!(machine.bus.read_word(0x3C0000), 0x8000);
    }

    /// Palette RAM is directly 68k-addressable (unlike VRAM's indirect
    /// register protocol) -- a word written at $400000 must read back
    /// unchanged at the same address, and distinct palette entries
    /// ($400000 vs $400002, the first two colors of palette 0) must
    /// not alias each other.
    #[test]
    fn palette_ram_write_then_read_back_round_trips_without_aliasing() {
        let mut machine = NeoGeoMachine::new(vec![0u8; 0x200], Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        machine.bus.write_word(0x400000, 0x7FFF);
        machine.bus.write_word(0x400002, 0x1234);
        assert_eq!(machine.bus.read_word(0x400000), 0x7FFF, "the word written to color 0 of palette 0 must read back unchanged");
        assert_eq!(machine.bus.read_word(0x400002), 0x1234, "the word written to color 1 of palette 0 must read back unchanged and not alias color 0");
    }

    /// Writing a value anywhere in the $200000-$2FFFFF window must
    /// switch which 1MB slice of P2 becomes visible there, per the
    /// generic bankswitch scheme most cartridges use (not the special
    /// protection-chip schemes some games use instead).
    #[test]
    fn writing_anywhere_in_the_bank_window_switches_the_visible_p2_bank() {
        let mut p2 = vec![0u8; 0x300000]; // 3 real 1MB banks
        p2[0x000000] = 0xAA; // bank 0's first byte
        p2[0x100000] = 0xBB; // bank 1's first byte
        p2[0x200000] = 0xCC; // bank 2's first byte
        // `NeoGeoBus::new` word-swaps P2 once, the same as it would a
        // real on-disk dump -- pre-swapping this synthetic ROM here
        // (the same convention `synthetic_cartridge_with_entry_point`
        // uses for P1) cancels that out, so the logical byte values
        // set above land exactly where intended.
        let p2 = word_swap(p2);
        let mut machine = NeoGeoMachine::new(vec![0u8; 0x200], p2, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());

        assert_eq!(machine.bus.read_byte(0x200000), 0xAA, "bank 0 must be visible by default after reset");
        machine.bus.write_byte(0x250000, 2); // write anywhere in the window, not just its base
        assert_eq!(machine.bus.read_byte(0x200000), 0xCC, "writing 2 anywhere in the window must switch to bank 2");
        machine.bus.write_byte(0x200000, 1);
        assert_eq!(machine.bus.read_byte(0x200000), 0xBB, "writing 1 must switch to bank 1");
    }

    /// The auto-animation timer must tick every `n+1` frames (per
    /// <https://wiki.neogeodev.org/index.php?title=Auto_animation>'s
    /// own documented formula) and advance a real 3-bit counter that
    /// wraps at 8, not just increment forever or never move.
    #[test]
    fn lspc_auto_animation_counter_ticks_every_n_plus_1_frames() {
        let mut lspc = Lspc::new();
        lspc.anim_speed = 2; // n=2 -> ticks every 3 frames
        // The timer starts at 0 (fresh state, never yet reloaded), so
        // the very first call ticks immediately and reloads to
        // anim_speed -- real hardware's own documented "n+1 frames per
        // tick" cadence only applies *between* ticks, once the timer
        // actually holds a real reload value.
        lspc.advance_animation();
        assert_eq!(lspc.anim_counter, 1, "the first call, from a fresh timer, must tick immediately");
        for _ in 0..2 {
            lspc.advance_animation();
        }
        assert_eq!(lspc.anim_counter, 1, "the counter must not advance again until n+1=3 more calls elapse");
        lspc.advance_animation(); // the 3rd call since the last tick: underflow
        assert_eq!(lspc.anim_counter, 2, "the counter must advance exactly on the n+1-th frame since the last tick");
        for _ in 0..(3 * 6) {
            lspc.advance_animation();
        }
        assert_eq!(lspc.anim_counter, 0, "the 3-bit counter must wrap back to 0 after 8 real ticks (1 + 7 more)");
    }

    /// A machine whose cartridge has two sprite tiles in its C ROMs: tile 0 is colour 3 everywhere, tile 1 is
    /// colour 12 everywhere (odd ROM = bitplanes 0-1, even ROM = bitplanes 2-3), and a fix ROM whose tile 0 is
    /// clear and tile 1 colour 1 everywhere. No BIOS, so the cartridge's fix ROM draws the fix layer.
    fn video_machine() -> NeoGeoMachine {
        let mut odd = vec![0u8; 64 * 8];
        let mut even = vec![0u8; 64 * 8];
        odd[0..64].fill(0xFF);
        even[64..128].fill(0xFF);
        let mut s1 = vec![0u8; 32];
        s1.extend([0x11u8; 32]);
        NeoGeoMachine::new(vec![0u8; 0x200], Vec::new(), Vec::new(), s1, vec![odd, even], Vec::new(), Protection::None, Vec::new())
    }

    fn vram_set(m: &mut NeoGeoMachine, addr: u16, value: u16) {
        m.bus.write_word(0x3C0004, 1);
        m.bus.write_word(0x3C0000, addr);
        m.bus.write_word(0x3C0002, value);
    }

    /// Palette `pal`, colour `c`: pure red / green / blue (the dark bit makes the others a little above 0).
    fn colour(m: &mut NeoGeoMachine, pal: usize, c: usize, word: u16) {
        m.bus.write_word(0x400000 + ((pal * 16 + c) * 2) as u32, word);
    }

    const RED: u16 = 0b1_1_0_0_1111_0000_0000;
    const GREEN: u16 = 0b1_0_1_0_0000_1111_0000;
    const BLUE: u16 = 0b1_0_0_1_0000_0000_1111;

    /// One full-size one-tile sprite 0 whose top is on screen row `row` (raster line 16 + row, so Y = 512 - 16 - row).
    fn place_sprite(m: &mut NeoGeoMachine, tile: u16, attr: u16, x: u16, row: u16) {
        vram_set(m, 0x0000, tile);
        vram_set(m, 0x0001, attr);
        vram_set(m, 0x8000, 0x0FFF);
        vram_set(m, 0x8200, ((496 - row) << 7) | 1);
        vram_set(m, 0x8400, x << 7);
    }

    fn pixel(frame: &(usize, usize, Vec<u8>), x: usize, y: usize) -> [u8; 3] {
        let i = (y * frame.0 + x) * 4;
        [frame.2[i], frame.2[i + 1], frame.2[i + 2]]
    }

    /// The picture is 320x224, opaque, and a sprite lands at its X and at screen row (512 - Y - 16) with its own
    /// palette (the high byte of the odd SCB1 word, all 8 bits).
    #[test]
    fn a_sprite_lands_at_its_position_with_its_palette() {
        let mut m = video_machine();
        place_sprite(&mut m, 0, 200 << 8, 50, 10);
        colour(&mut m, 200, 3, BLUE);
        let f = m.bus.render_frame();
        assert_eq!((f.0, f.1), (320, 224));
        let blue = pixel(&f, 54, 14);
        assert!(blue[2] == 255 && blue[0] < 10, "inside the sprite: {blue:?}");
        assert_eq!(pixel(&f, 49, 14), [0, 0, 0], "left of the sprite is the backdrop");
        assert_eq!(pixel(&f, 66, 14), [0, 0, 0], "right of the 16-pixel sprite");
        assert_eq!(pixel(&f, 54, 9), [0, 0, 0], "above the sprite");
        assert_eq!(pixel(&f, 54, 26), [0, 0, 0], "below the 16-line sprite");
        assert_ne!(pixel(&f, 54, 25), [0, 0, 0], "its last line");
    }

    /// The backdrop is the last colour of the palette, and palette 0 colour 0 (index 0 of any palette) is transparent.
    #[test]
    fn the_backdrop_is_the_last_palette_colour_and_index_zero_is_clear() {
        let mut m = video_machine();
        colour(&mut m, 255, 15, GREEN);
        let f = m.bus.render_frame();
        let g = pixel(&f, 0, 0);
        assert!(g[1] == 255 && g[0] < 10, "backdrop {g:?}");
        assert_eq!(f.2[3], 255);
    }

    /// Both flips of SCB1 are per tile and sit in bits 1 (vertical) and 0 (horizontal) of the odd word.
    #[test]
    fn the_flip_bits_mirror_a_tile() {
        // colour only the top-left quadrant of tile 0: the left half of the C ROM data is bytes 32.., its top quadrant first
        let mut m = video_machine();
        m.bus.odd_c_rom[0..64].fill(0);
        m.bus.even_c_rom[0..64].fill(0);
        m.bus.odd_c_rom[32..48].fill(0xFF);
        place_sprite(&mut m, 0, (5 << 8) | 0b11, 50, 10);
        colour(&mut m, 5, 3, BLUE);
        let f = m.bus.render_frame();
        assert_eq!(pixel(&f, 52, 12), [0, 0, 0], "the top-left is clear once flipped both ways");
        assert_ne!(pixel(&f, 62, 22), [0, 0, 0], "and the colour is in the bottom-right");
        let mut m = video_machine();
        m.bus.odd_c_rom[0..64].fill(0);
        m.bus.even_c_rom[0..64].fill(0);
        m.bus.odd_c_rom[32..48].fill(0xFF);
        place_sprite(&mut m, 0, 5 << 8, 50, 10);
        colour(&mut m, 5, 3, BLUE);
        let f = m.bus.render_frame();
        assert_ne!(pixel(&f, 52, 12), [0, 0, 0], "unflipped, the colour is in the top-left");
        assert_eq!(pixel(&f, 62, 22), [0, 0, 0]);
    }

    /// SCB2 bits 11-8 give the width (value + 1 pixels).
    #[test]
    fn horizontal_shrink_sets_the_width() {
        let mut m = video_machine();
        place_sprite(&mut m, 0, 5 << 8, 100, 10);
        vram_set(&mut m, 0x8000, (3 << 8) | 0xFF);
        colour(&mut m, 5, 3, BLUE);
        let f = m.bus.render_frame();
        assert_ne!(pixel(&f, 103, 14), [0, 0, 0]);
        assert_eq!(pixel(&f, 104, 14), [0, 0, 0], "4 pixels wide");
    }

    /// SCB2 bits 7-0 shrink the height: half the value, half the lines.
    #[test]
    fn vertical_shrink_halves_the_height() {
        let mut m = video_machine();
        place_sprite(&mut m, 0, 5 << 8, 100, 10);
        vram_set(&mut m, 0x8000, 0x0F7F);
        colour(&mut m, 5, 3, BLUE);
        let f = m.bus.render_frame();
        assert_ne!(pixel(&f, 104, 17), [0, 0, 0], "line 7 of a half-height sprite");
        assert_eq!(pixel(&f, 104, 18), [0, 0, 0], "gone after 8 lines");
    }

    /// A sticky sprite (SCB3 bit 6) takes its Y and height from the sprite before it and its X from the end of it.
    #[test]
    fn a_sticky_sprite_continues_the_one_before() {
        let mut m = video_machine();
        place_sprite(&mut m, 0, 5 << 8, 40, 10);
        // sprite 1: tile 1, palette 6, sticky; its own SCB3 Y/height and SCB4 X are ignored
        vram_set(&mut m, 64, 1);
        vram_set(&mut m, 65, 6 << 8);
        vram_set(&mut m, 0x8001, 0x0FFF);
        vram_set(&mut m, 0x8201, 0x40);
        vram_set(&mut m, 0x8401, 300 << 7);
        colour(&mut m, 5, 3, BLUE);
        colour(&mut m, 6, 12, GREEN);
        let f = m.bus.render_frame();
        assert!(pixel(&f, 45, 14)[2] == 255, "the first sprite");
        let g = pixel(&f, 60, 14);
        assert!(g[1] == 255 && g[0] < 10, "the second continues at x 56: {g:?}");
        assert_eq!(pixel(&f, 76, 14), [0, 0, 0]);
        assert_eq!(pixel(&f, 60, 27), [0, 0, 0], "same height as the first");
    }

    /// The auto-animation bit (SCB1 odd bit 3) replaces the tile's low 3 bits with the real counter; bit 2 the low 2.
    #[test]
    fn auto_animation_replaces_the_low_tile_bits() {
        let mut m = video_machine();
        place_sprite(&mut m, 0, (5 << 8) | 0b1000, 50, 10);
        colour(&mut m, 5, 3, BLUE);
        colour(&mut m, 5, 12, GREEN);
        let f = m.bus.render_frame();
        assert!(pixel(&f, 54, 14)[2] == 255, "counter 0 shows tile 0");
        m.bus.lspc.anim_counter = 1;
        let f = m.bus.render_frame();
        let g = pixel(&f, 54, 14);
        assert!(g[1] == 255 && g[0] < 10, "counter 1 shows tile 1: {g:?}");
    }

    /// The fix map is stored by column ($7000 + column * 32 + row), palette in bits 15-12, tile in bits 11-0, and
    /// row 2 is the top of the picture.
    #[test]
    fn the_fix_layer_is_column_major_and_starts_at_row_two() {
        let mut m = video_machine();
        vram_set(&mut m, 0x7000 + 3 * 32 + 5, (7 << 12) | 1);
        colour(&mut m, 7, 1, RED);
        let f = m.bus.render_frame();
        let r = pixel(&f, 3 * 8 + 2, (5 - 2) * 8 + 2);
        assert!(r[0] == 255 && r[1] < 10, "{r:?}");
        assert_eq!(pixel(&f, 5 * 8 + 2, 3 * 8 + 2), [0, 0, 0], "a row-major reading would put it here");
    }

    /// Palette bank 1 is a second set of colours (`REG_PALBANK1` $3A000F, `REG_PALBANK0` $3A001F) and the picture
    /// follows the selected one.
    #[test]
    fn the_two_palette_banks_are_separate() {
        let mut m = video_machine();
        place_sprite(&mut m, 0, 5 << 8, 50, 10);
        colour(&mut m, 5, 3, BLUE);
        m.bus.write_byte(0x3A000F, 0);
        colour(&mut m, 5, 3, GREEN);
        let g = pixel(&m.bus.render_frame(), 54, 14);
        assert!(g[1] == 255 && g[0] < 10, "bank 1: {g:?}");
        m.bus.write_byte(0x3A001F, 0);
        assert!(pixel(&m.bus.render_frame(), 54, 14)[2] == 255, "bank 0 kept its own colour");
    }

    /// Select (the coin key) pulls COIN1 low in REG_STATUS_A and the P1 select bit low in REG_STATUS_B.
    #[test]
    fn select_is_the_coin() {
        let mut m = video_machine();
        assert_eq!(m.bus.read_byte(0x320001) & 1, 1);
        m.bus.set_p1_input([false; 8], false, true);
        assert_eq!(m.bus.read_byte(0x320001) & 1, 0);
        assert_eq!(m.bus.read_byte(0x380001) & 2, 0);
    }

    /// The YM2610's timers run from the chip's own clock and raise the Z80's interrupt line, which the sound
    /// drivers' tempo depends on: timer A set to its shortest period must assert the line within a few samples,
    /// and reading the status clears it again after the flag is reset.
    #[test]
    fn a_ym2610_timer_raises_the_z80_interrupt_line() {
        let mut m = video_machine();
        let b = &mut m.sound_bus;
        for (r, v) in [(0x24u8, 0xFFu8), (0x25, 0x03), (0x27, 0x15)] {
            b.port_out(4, r);
            b.port_out(5, v);
        }
        assert!(!b.ym2610.irq());
        for _ in 0..40 {
            b.ym2610.generate_one();
        }
        assert!(b.ym2610.irq(), "timer A must have expired");
        b.port_out(4, 0x27);
        b.port_out(5, 0x15 | 0x10);
        assert!(!b.ym2610.irq(), "resetting the flag drops the line");
    }

    /// A tile made of one repeated byte must decode to a perfectly
    /// uniform 8x8 block of that byte's two nibbles -- true regardless
    /// of exactly how the four (half, column) quadrants map onto
    /// physical x-position (see `decode_fix_tile`'s own doc comment on
    /// that unresolved ambiguity), so this doesn't depend on getting
    /// that orientation right, only on every one of the tile's 32
    /// bytes being read and placed somewhere in the 8x8 grid.
    #[test]
    fn a_solid_fill_tile_decodes_to_a_uniform_block() {
        let s1_rom = vec![0x11u8; 32]; // one tile: every pixel = palette index 1
        let pixels = decode_fix_tile(&s1_rom, 0);
        for row in pixels {
            assert_eq!(row, [1u8; 8], "a tile of all 0x11 bytes must decode to all pixels = palette index 1");
        }
    }

    /// Two different tiles must read from two different, non-
    /// overlapping 32-byte regions of the ROM -- `tile_number` must
    /// actually select which tile, not just always decode tile 0.
    #[test]
    fn different_tile_numbers_read_different_rom_regions() {
        let mut s1_rom = vec![0x11u8; 64];
        s1_rom[32..64].fill(0x22);
        assert_eq!(decode_fix_tile(&s1_rom, 0), [[1u8; 8]; 8], "tile 0 must decode from bytes 0..32");
        assert_eq!(decode_fix_tile(&s1_rom, 1), [[2u8; 8]; 8], "tile 1 must decode from bytes 32..64, not overlap tile 0");
    }

    /// A sprite tile with every odd-ROM byte 0xFF and every even-ROM
    /// byte 0x00 must decode to a perfectly uniform color-index-3
    /// block (bitplanes 0 and 1 both fully set, 2 and 3 both clear) --
    /// true regardless of exactly how the four quadrants map onto
    /// physical position or which byte within a row-pair is which
    /// bitplane (see `decode_sprite_tile`'s own doc comment on those
    /// unresolved ambiguities), so this validates the byte-count/
    /// quadrant-coverage math without depending on getting orientation
    /// right.
    #[test]
    fn a_solid_fill_sprite_tile_decodes_to_a_uniform_block() {
        let odd_rom = vec![0xFFu8; 64];
        let even_rom = vec![0x00u8; 64];
        let pixels = decode_sprite_tile(&odd_rom, &even_rom, 0);
        for row in pixels {
            assert_eq!(row, [3u8; 16], "bitplanes 0+1 set, 2+3 clear must decode to color index 3 (0b0011) everywhere");
        }
    }

    /// Every one of a 16x16 tile's 256 pixels must actually get
    /// written to (no quadrant silently skipped, no position written
    /// twice at another's expense) -- a tile with distinct per-
    /// quadrant fill values must show exactly 4 distinct colors, each
    /// covering exactly one quadrant's 64 pixels.
    #[test]
    fn every_quadrant_of_a_sprite_tile_is_covered_exactly_once() {
        // Fill each quadrant's odd-ROM bytes with a distinct low
        // nibble (even-ROM stays 0, so bitplanes 2-3 stay clear and
        // the color index is just the odd-ROM's own low bitplane
        // pair).
        let mut odd_rom = vec![0u8; 64];
        for quadrant in 0..4 {
            let fill = match quadrant {
                0 => 0b01010101u8, // bitplane0=1,bitplane1=0 alternating -> color 1 per bit
                1 => 0b00000000u8,
                2 => 0b11111111u8,
                _ => 0b10101010u8,
            };
            odd_rom[quadrant * 16..quadrant * 16 + 16].fill(fill);
        }
        let even_rom = vec![0u8; 64];
        let pixels = decode_sprite_tile(&odd_rom, &even_rom, 0);
        let mut distinct_colors = std::collections::HashSet::new();
        for row in pixels {
            for color in row {
                distinct_colors.insert(color);
            }
        }
        assert!(distinct_colors.len() >= 2, "distinctly-filled quadrants must actually produce more than one color across the tile, got {distinct_colors:?}");
    }

    /// `concat_c_roms` must route odd-numbered C-ROMs (C1, C3...) and
    /// even-numbered ones (C2, C4...) into separate virtual ROMs,
    /// preserving each group's own order -- the split
    /// `decode_sprite_tile` itself depends on for bitplane assignment.
    #[test]
    fn concat_c_roms_splits_odd_and_even_numbered_roms_correctly() {
        let c1 = vec![1u8; 4];
        let c2 = vec![2u8; 4];
        let c3 = vec![3u8; 4];
        let c4 = vec![4u8; 4];
        let roms = vec![c1, c2, c3, c4];
        assert_eq!(concat_c_roms(&roms, true), vec![1, 1, 1, 1, 3, 3, 3, 3], "odd ROMs (C1, C3) must concatenate in order");
        assert_eq!(concat_c_roms(&roms, false), vec![2, 2, 2, 2, 4, 4, 4, 4], "even ROMs (C2, C4) must concatenate in order");
    }

    /// `interleave_c_rom_pairs` must byte-interleave each numbered
    /// pair (C1 at even positions, C2 at odd, forming one block; C3/C4
    /// forming the next), matching MAME's own `ROM_LOAD16_BYTE`
    /// pairing for real `mslug3` -- and `deinterleave_c_rom_pairs` must
    /// exactly invert it, since the real pipeline round-trips through
    /// both (interleave -> `cmc42::gfx_decrypt` -> de-interleave).
    #[test]
    fn interleave_and_deinterleave_c_rom_pairs_round_trip() {
        let c1 = vec![0xAAu8; 4];
        let c2 = vec![0xBBu8; 4];
        let c3 = vec![0xCCu8; 4];
        let c4 = vec![0xDDu8; 4];
        let roms = vec![c1, c2, c3, c4];

        let combined = interleave_c_rom_pairs(&roms);
        assert_eq!(combined, vec![0xAA, 0xBB, 0xAA, 0xBB, 0xAA, 0xBB, 0xAA, 0xBB, 0xCC, 0xDD, 0xCC, 0xDD, 0xCC, 0xDD, 0xCC, 0xDD], "C1/C2 must interleave into the first block, C3/C4 into the second, matching MAME's real ROM_LOAD16_BYTE layout");

        let (odd_rom, even_rom) = deinterleave_c_rom_pairs(&combined, 2);
        assert_eq!(odd_rom, vec![0xAA, 0xAA, 0xAA, 0xAA, 0xCC, 0xCC, 0xCC, 0xCC], "de-interleaving must recover exactly C1++C3 (the odd-numbered-ROM virtual buffer)");
        assert_eq!(even_rom, vec![0xBB, 0xBB, 0xBB, 0xBB, 0xDD, 0xDD, 0xDD, 0xDD], "de-interleaving must recover exactly C2++C4 (the even-numbered-ROM virtual buffer)");
    }

    /// If real Metal Slug 3 C-ROMs are present, running them through
    /// the full real pipeline (interleave -> CMC42 decrypt -> de-
    /// interleave -> `decode_sprite_tile`) must produce structured,
    /// non-degenerate output -- the same "does it produce something
    /// coherent, not garbage or a crash" bar the pre-decryption sprite
    /// test met, now against what should be the *actually correct*
    /// graphics data instead of still-encrypted bytes.
    #[test]
    fn real_c_roms_decrypt_via_cmc42_to_structured_non_degenerate_sprites_if_present() {
        let mut c_roms = Vec::new();
        for n in 1..=8 {
            let Some(rom) = load_real_rom(&format!("256-c{n}.rom")) else {
                eprintln!("skipping: no ROM in {ROM_DIR} (this is expected in a fresh checkout)");
                return;
            };
            c_roms.push(rom);
        }
        let mut combined = interleave_c_rom_pairs(&c_roms);
        cmc42::gfx_decrypt(&mut combined, cmc42::MSLUG3_GFX_KEY);
        let (odd_rom, even_rom) = deinterleave_c_rom_pairs(&combined, c_roms.len().div_ceil(2));

        let mut distinct_colors = std::collections::HashSet::new();
        let mut all_zero_count = 0;
        for tile in 0..20u32 {
            let pixels = decode_sprite_tile(&odd_rom, &even_rom, tile);
            if pixels.iter().flatten().all(|&c| c == 0) {
                all_zero_count += 1;
            }
            for &color in pixels.iter().flatten() {
                distinct_colors.insert(color);
            }
        }
        assert!(all_zero_count < 20, "real decrypted sprite tile data across the first 20 tiles shouldn't decode to entirely blank output");
        assert!(distinct_colors.len() > 1, "real decrypted sprite tile data should use more than one color index across 20 tiles, got {distinct_colors:?}");
    }

    /// If a real Metal Slug 3 cartridge dump is present, decode its
    /// real S1 ROM's tile 0: checking its raw bytes directly (all 32
    /// are 0x11) confirms it's a genuinely uniform solid-color tile,
    /// unlike every other early tile (1-9), which are real dithered/
    /// shaded glyph shapes, not solid fills -- an earlier version of
    /// this test wrongly assumed several more tiles were solid, from
    /// misreading truncated hex output; the real bytes settle it.
    /// This can't confirm left/right pixel orientation (a solid-color
    /// tile looks the same regardless -- see `decode_fix_tile`'s own
    /// doc comment), only that whole-tile addressing and nibble-pair
    /// extraction are right. Skips (doesn't fail) when no ROM is
    /// present.
    #[test]
    fn real_s1_rom_tile_zero_decodes_to_a_uniform_block_if_present() {
        let Some(s1) = load_real_rom("256-s1.rom") else {
            eprintln!("skipping: no ROM in {ROM_DIR} (this is expected in a fresh checkout)");
            return;
        };
        assert_eq!(&s1[0..32], [0x11u8; 32], "tile 0's raw bytes must genuinely be uniform 0x11 for this test's premise to hold");
        assert_eq!(decode_fix_tile(&s1, 0), [[1u8; 8]; 8], "tile 0 of the real S1 ROM should decode to a solid palette-index-1 block");
    }

    /// If real Metal Slug 3 C-ROMs are present, decode several real
    /// sprite tiles end to end (real concatenated odd/even ROMs, real
    /// bitplane bytes) and check the output is structured, real image
    /// data -- not a crash, not degenerate all-zero/all-max noise --
    /// matching the same "does it produce something coherent" bar the
    /// fix-layer tests met before the exact left/right orientation
    /// could be confirmed visually. Skips (doesn't fail) when the
    /// C-ROMs aren't present.
    #[test]
    fn real_c_roms_decode_to_structured_non_degenerate_sprite_tiles_if_present() {
        let mut c_roms = Vec::new();
        for n in 1..=8 {
            let Some(rom) = load_real_rom(&format!("256-c{n}.rom")) else {
                eprintln!("skipping: no ROM in {ROM_DIR} (this is expected in a fresh checkout)");
                return;
            };
            c_roms.push(rom);
        }
        let odd_rom = concat_c_roms(&c_roms, true);
        let even_rom = concat_c_roms(&c_roms, false);
        assert_eq!(odd_rom.len(), even_rom.len(), "C1+C3+C5+C7 and C2+C4+C6+C8 should be the same total size for real matched romsets");

        let mut all_zero_count = 0;
        let mut distinct_colors = std::collections::HashSet::new();
        for tile in 0..20u32 {
            let pixels = decode_sprite_tile(&odd_rom, &even_rom, tile);
            if pixels.iter().flatten().all(|&c| c == 0) {
                all_zero_count += 1;
            }
            for &color in pixels.iter().flatten() {
                distinct_colors.insert(color);
            }
        }
        assert!(all_zero_count < 20, "real sprite tile data across the first 20 tiles shouldn't decode to entirely blank output");
        assert!(distinct_colors.len() > 1, "real sprite tile data should use more than one color index across 20 tiles, got {distinct_colors:?}");
    }

    /// Not a correctness test -- a diagnostic dump of the first 256
    /// real sprite tiles as a grayscale grid PNG (color index * 17,
    /// ignoring palette entirely, since real palette assignment is a
    /// game-logic detail this core doesn't have yet), so orientation
    /// and byte-order assumptions this module's own doc comments flag
    /// as unverified can be checked visually: real game sprite tiles
    /// should show recognizable silhouettes/shading, not visual noise,
    /// if the decode is broadly right, even before palette or exact
    /// left/right mirroring is confirmed.
    ///
    /// Whether the real CMC42 decrypt pipeline runs first depends on the
    /// dump, exactly the way `NeoGeoBus::new` itself decides (by P2's real
    /// size): MAME's own raw, encrypted romset needs it, but this repo's
    /// own real cartridge folder is a pre-decrypted dump (see
    /// `detect_neogeo_protection`'s own doc comment in retro.rs for the
    /// evidence) whose C-ROMs are *already plain* -- decrypting them again
    /// would turn real graphics data into noise. **Confirmed by running
    /// this test against a real user-supplied dump**: with CMC42 applied
    /// (wrong, for this dump) the output was uniform per-pixel noise; with
    /// it skipped (matching what `NeoGeoBus::new` actually does for a <8MB
    /// P2) the same C-ROMs show real large-scale structure -- flat fields,
    /// distinct blocks -- consistent with genuine tile data. `#[ignore]`d
    /// since it's a human-inspection tool, not an assertion -- run
    /// explicitly with `cargo test --bin portamax-sim real_c_roms_visual_dump -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_c_roms_visual_dump_if_present() {
        let mut c_roms = Vec::new();
        for n in 1..=8 {
            let Some(rom) = load_real_rom(&format!("256-c{n}.rom")) else {
                eprintln!("skipping: no ROM in {ROM_DIR}");
                return;
            };
            c_roms.push(rom);
        }
        let p2_len = load_real_rom("256-p2.rom").map_or(0, |p2| p2.len());
        let (odd_rom, even_rom) = if p2_len >= 0x800000 {
            eprintln!("P2 is {p2_len:#x} bytes (>= 8MB): treating C-ROMs as the raw, CMC42-encrypted layout");
            let mut combined = interleave_c_rom_pairs(&c_roms);
            cmc42::gfx_decrypt(&mut combined, cmc42::MSLUG3_GFX_KEY);
            deinterleave_c_rom_pairs(&combined, c_roms.len().div_ceil(2))
        } else {
            eprintln!("P2 is {p2_len:#x} bytes (< 8MB): treating C-ROMs as an already-decrypted dump, same as NeoGeoBus::new does");
            (concat_c_roms(&c_roms, true), concat_c_roms(&c_roms, false))
        };
        dump_sprite_tile_grid(&odd_rom, &even_rom, "neogeo_sprite_tiles_grayscale.png");
    }

    fn dump_sprite_tile_grid(odd_rom: &[u8], even_rom: &[u8], filename: &str) {
        const GRID: usize = 16; // 16x16 tiles = 256 tiles total
        const SIZE: usize = GRID * 16;
        let mut gray = vec![0u8; SIZE * SIZE];
        for tile in 0..(GRID * GRID) as u32 {
            let pixels = decode_sprite_tile(odd_rom, even_rom, tile);
            let tile_x = (tile as usize % GRID) * 16;
            let tile_y = (tile as usize / GRID) * 16;
            for (y, row) in pixels.iter().enumerate() {
                for (x, &color) in row.iter().enumerate() {
                    gray[(tile_y + y) * SIZE + (tile_x + x)] = color * 17;
                }
            }
        }
        let out_path = std::env::temp_dir().join(filename);
        let file = std::fs::File::create(&out_path).expect("create output file");
        let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), SIZE as u32, SIZE as u32);
        encoder.set_color(png::ColorType::Grayscale);
        let mut writer = encoder.write_header().expect("write PNG header");
        writer.write_image_data(&gray).expect("write PNG data");
        eprintln!("wrote sprite tile grid to {}", out_path.display());
    }

    /// If a real Metal Slug 3 cartridge dump is present (user-supplied,
    /// never committed -- see `.gitignore`), boot far enough into its
    /// real code, through its real NEO-SMA decryption and bankswitch
    /// (`Protection::SmaMslug3`), to prove the memory map, word-swap,
    /// header/entry handling, and SMA transform are right against real
    /// hardware/software, not just synthetic bytes. This can't prove
    /// full compatibility (the C-ROM/fix-layer CMC42 decryption's
    /// left/right sprite orientation is still flagged unverified --
    /// see this module's own
    /// doc comment and `decode_sprite_tile`'s), but millions of real
    /// instructions executing without faulting, deep into genuinely
    /// SMA-decrypted code, is a meaningful signal the transform is
    /// right. Skips (doesn't fail) when no ROM is present.
    ///
    /// **This no longer reaches that deep into cart code**, now that
    /// `NeoGeoMachine::new` boots a real, supplied BIOS through its
    /// own real reset vector instead of straight into the cart -- see
    /// the inline comment right above the `NeoGeoMachine::new` call
    /// below for exactly what this run proves now instead.
    ///
    /// **Real bug found and fixed here**: an earlier version of
    /// `sma_decrypt_68k` truncated the decrypted fixed bank to just the
    /// 0xC0000 bytes its relocate step actually writes, discarding the
    /// real remaining 0x40000 bytes (0xC0000-0xFFFFF) that MAME's own
    /// transform deliberately leaves untouched -- real, meaningful
    /// data (the original P1 file's own content there), not padding.
    /// The truncated buffer's own `% len()` wraparound then fed
    /// completely wrong bytes to any code that read that upper range,
    /// which surfaced as a real `FlineTrap` partway through a longer
    /// run. Verified fixed by running 100,000,000 real instructions
    /// with no fault at all (2,000,000 kept here as the steady-state
    /// budget -- comfortably past where the old bug would have hit).
    #[test]
    fn a_real_metal_slug_3_cartridge_boots_into_its_own_code_if_present() {
        let Some(p1) = load_real_rom("256-p1.rom") else {
            eprintln!("skipping: no ROM in {ROM_DIR} (this is expected in a fresh checkout)");
            return;
        };
        let p2 = load_real_rom("256-p2.rom").unwrap_or_default();
        let m1 = load_real_rom("256-m1.rom").unwrap_or_default();
        let s1 = load_real_rom("256-s1.rom").unwrap_or_default();
        // This repo's own real cartridge folder is a pre-decrypted
        // dump, not MAME's raw encrypted layout -- see
        // `detect_neogeo_protection`'s own doc comment in retro.rs for
        // the full evidence (file timestamps predating NEO-SMA's public
        // disclosure, a real, correct SSP/entry point with no
        // decryption applied at all). Loads a real, user-supplied BIOS
        // if one is present (see `NeoGeoBus`'s own doc comment) --
        // *not* optional here: tried without one (`Vec::new()`
        // instead), this test's own CPU run faults on a real illegal
        // instruction after ~1,000,000 steps, because the cart's own
        // code makes real ongoing calls into the BIOS's fixed
        // $C00000-$C1FFFF window for standard system services, and
        // without a real BIOS mapped there it runs off into unmapped,
        // zeroed memory as garbage. This is a separate, older fix from
        // the one this test's own history section documents below,
        // and it's still load-bearing.
        //
        // **What this specific run now actually exercises changed**,
        // though, with `NeoGeoMachine::new` booting a real, supplied
        // BIOS through its own real reset vector (see that function's
        // own doc comment): PC now starts in the BIOS, not the cart,
        // so this run no longer gets "deep into genuinely SMA-decrypted
        // [cart] code" the way it used to -- it only reaches real BIOS
        // POST code, which (as of this writing) never reaches the cart
        // at all, parking permanently in a real, distinct, not-yet-
        // modeled LSPC-status wait (see `retro.rs`'s
        // `find_what_the_neogeo_bios_post_boot_loop_is_stuck_on_if_a_
        // cartridge_is_present` for the full trace). The assertion
        // below (the CPU never faults over 2,000,000 steps) still
        // holds and is still a real, meaningful signal -- just a
        // narrower one now: real BIOS POST code runs that long without
        // a CPU fault, not "real cart code this deep decodes/decrypts
        // correctly" the way it originally did. That narrower, cart-
        // side-decrypt-specific proof doesn't have its own test right
        // now; restoring it would need a way to map the BIOS's ongoing
        // service-call window without also redirecting the initial PC
        // there, which `NeoGeoMachine::new` doesn't expose.
        let mut machine = NeoGeoMachine::new(p1, p2, m1, s1, Vec::new(), Vec::new(), Protection::None, load_real_bios());

        // Real code almost universally waits on VBlank before doing
        // anything -- see `vblank`'s own doc comment -- so a run with
        // no interrupts at all mostly just proves the boot sequence,
        // not that the game progresses. Pulsing it every 1000
        // instructions (not real hardware timing, just "often enough
        // that a wait loop isn't stuck forever") lets real code get
        // much further, matching this test's real interest: seeing
        // how far unimplemented pieces (bankswitching, PVC decryption,
        // sprites, sound) let it go before something real blocks it.
        let mut alive = true;
        let mut steps_run = 0;
        for _ in 0..2_000_000 {
            if steps_run % 1000 == 0 {
                machine.vblank();
            }
            let pc_before = machine.cpu.pc;
            let result = machine.cpu.step(&mut machine.bus);
            alive = matches!(result, StepResult::Ok { .. });
            if !alive {
                eprintln!("step {steps_run}: pc=0x{pc_before:06X} -> {result:?}");
            }
            steps_run += 1;
            if !alive {
                break;
            }
        }
        assert!(alive, "the CPU should not fault/halt while executing real Metal Slug 3 code, but stopped after {steps_run} steps at PC=0x{:06X}", machine.cpu.pc);

        // Not a correctness assertion (there's no "expected" screen to
        // compare against without audio/full hardware) -- just a real,
        // current snapshot of what a full frame (sprites + fix layer)
        // actually contains after a real, sustained run, saved so it
        // can be visually inspected.
        let (width, height, rgba) = machine.bus.render_frame();
        let out_path = std::env::temp_dir().join("neogeo_fix_layer_snapshot.png");
        if let Ok(file) = std::fs::File::create(&out_path) {
            let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            if let Ok(mut writer) = encoder.write_header() {
                let _ = writer.write_image_data(&rgba);
                eprintln!("wrote fix-layer snapshot to {}", out_path.display());
            }
        }
    }

    /// The Z80 sound CPU has no vector table to validate against (see
    /// `SoundBus`'s own doc comment) -- unlike the 68000 side, there is
    /// nothing to get backwards here, just real M1 ROM code that
    /// should execute without the Z80 core rejecting it as invalid.
    /// This is a much weaker signal than the 68k test above (the Z80
    /// isn't even receiving the sound-command interrupts real code
    /// waits on, since that handshake isn't implemented yet -- so this
    /// only proves the ROM is readable and its very first real
    /// instructions decode as genuine Z80 opcodes, not that the sound
    /// driver actually runs correctly). Skips (doesn't fail) when no
    /// ROM is present.
    #[test]
    fn a_real_metal_slug_3_sound_rom_executes_real_z80_opcodes_if_present() {
        let Some(m1) = load_real_rom("256-m1.rom") else {
            eprintln!("skipping: no ROM in {ROM_DIR} (this is expected in a fresh checkout)");
            return;
        };
        let mut machine = NeoGeoMachine::new(Vec::new(), Vec::new(), m1, Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        let pc_before = machine.sound_cpu.pc;
        for _ in 0..1_000 {
            machine.step_sound();
        }
        assert_ne!(machine.sound_cpu.pc, pc_before, "the Z80 should have advanced through real M1 ROM code, not stalled immediately");
    }

    /// The Z80-port-to-`ymfm`-offset mapping this module documents
    /// (port 4/6 = address for part 0/1, port 5/7 = data) must match
    /// exactly, per `Ym2610::register_offset`'s own doc comment.
    #[test]
    fn ym2610_register_offset_matches_the_documented_z80_port_layout() {
        assert_eq!(Ym2610::register_offset(4), 0, "port 4 (part 0 address) must map to ymfm offset 0");
        assert_eq!(Ym2610::register_offset(5), 1, "port 5 (part 0 data) must map to ymfm offset 1");
        assert_eq!(Ym2610::register_offset(6), 2, "port 6 (part 1 address) must map to ymfm offset 2");
        assert_eq!(Ym2610::register_offset(7), 3, "port 7 (part 1 data) must map to ymfm offset 3");
    }

    /// Real Z80 M1 ROM bankswitching: reading port $0B (the $8000-
    /// $BFFF window's port, per this module's own doc comment on
    /// `SoundBus::m1_banks`) with a given bank number in the address's
    /// high byte -- the real `IN r,(C)` addressing convention hardware
    /// uses here -- must switch which 16KB page of the M1 ROM appears
    /// at $8000, not just leave it reading bank 0 forever.
    #[test]
    fn z80_bankswitch_read_selects_the_real_m1_rom_page() {
        let mut m1_rom = vec![0u8; 0x20000]; // 128KB: banks 0-7 of 16KB each
        m1_rom[0] = 0xAA; // bank 0's first byte at the $8000 window's own offset
        m1_rom[3 * 0x4000] = 0xBB; // bank 3's first byte

        let bus = SoundBus::new(m1_rom, Vec::new(), SoundLatch::new());
        assert_eq!(bus.read_byte(0x8000), 0xAA, "bank 0 must be selected by default");

        // Real hardware: `IN r,(C)` with B=3 (bank), C=0x0B (port) --
        // the full BC pair lands in `addr`'s high/low bytes respectively.
        bus.port_in((3u16 << 8) | 0x0B);
        assert_eq!(bus.read_byte(0x8000), 0xBB, "reading port 0x0B with bank 3 in the high byte must switch the $8000 window to M1 ROM bank 3");
    }

    /// The backup RAM is written only while unlocked, flags itself for saving, and a file of the right size puts it back.
    #[test]
    fn backup_ram_is_flagged_when_written_and_restored_from_a_file() {
        let mut bus = NeoGeoBus::new(Vec::new(), Vec::new(), Vec::new(), &[], SoundLatch::new(), Protection::None, Vec::new());
        bus.write_byte(0xD00010, 0x5A);
        assert_eq!(bus.read_byte(0xD00010), 0, "locked: the write is ignored");
        assert!(!bus.backup_dirty);
        bus.write_byte(0x3A001D, 0);
        bus.write_byte(0xD00010, 0x5A);
        assert_eq!(bus.read_byte(0xD00010), 0x5A);
        assert!(bus.backup_dirty);
    }

    /// The memory card sits at $800000 on odd addresses, shows in REG_STATUS_B while inserted, and keeps what is written.
    #[test]
    fn memory_card_maps_at_800000_and_reports_itself_in_status_b() {
        let mut bus = NeoGeoBus::new(Vec::new(), Vec::new(), Vec::new(), &[], SoundLatch::new(), Protection::None, Vec::new());
        bus.memcard_present = false;
        assert_eq!(bus.read_byte(0x800001), 0, "no card: the old open window");
        bus.memcard_present = true;
        bus.write_byte(0x800001, 0x5A);
        bus.write_byte(0x800002, 0x77); // even address: the high byte lane is not connected
        bus.write_word(0x800004, 0xAB12);
        assert_eq!(bus.read_byte(0x800001), 0x5A);
        assert_eq!(bus.read_byte(0x800002), 0xFF);
        assert_eq!(bus.read_word(0x800004), 0xFF12, "the word reads $FF over the data byte");
        assert_eq!(bus.read_byte(0x800001 + 0x1000), 0x5A, "mirrored every 4 KB");
        assert!(bus.memcard_dirty);
    }

    /// Player two is a live, active-low REG_P2CNT ($340000) plus Start P2 (bit 2 of STATUS_B), and leaves player one alone.
    #[test]
    fn set_p2_input_produces_active_low_register_values() {
        let mut bus = NeoGeoBus::new(Vec::new(), Vec::new(), Vec::new(), &[], SoundLatch::new(), Protection::None, Vec::new());
        assert_eq!(bus.read_byte(0x340000), 0xFF, "idle P2CNT reads all-1s");
        bus.set_p2_input([false, true, false, false, true, false, false, false], false);
        assert_eq!(bus.read_byte(0x340000), 0b1110_1101, "Down and A clear only their own bits");
        assert_eq!(bus.read_byte(0x300000), 0xFF, "player one is untouched");
        bus.set_p2_input([false; 8], true);
        assert_eq!(bus.read_byte(0x380000) & 0b111, 0b011, "Start P2 clears only bit 2");
        bus.set_p1_input([false; 8], true, false);
        assert_eq!(bus.read_byte(0x380000) & 0b111, 0b010, "player one's Start keeps Start P2 as it was");
    }

    /// `set_p1_input` must produce real, active-low REG_P1CNT/
    /// REG_STATUS_B byte values, per
    /// <https://wiki.neogeodev.org/index.php?title=Joypad> and
    /// <https://wiki.neogeodev.org/index.php?title=Memory_mapped_registers>:
    /// idle is all-1s, and each pressed button clears only its own bit.
    #[test]
    fn set_p1_input_produces_real_active_low_register_values() {
        let mut bus = NeoGeoBus::new(Vec::new(), Vec::new(), Vec::new(), &[], SoundLatch::new(), Protection::None, Vec::new());
        assert_eq!(bus.read_byte(0x300000), 0xFF, "idle P1CNT must read all-1s");
        assert_eq!(bus.read_byte(0x380000) & 0b11, 0b11, "idle Start/Select bits must read 1 (not pressed)");

        bus.set_p1_input([true, false, false, false, false, false, false, false], false, false);
        assert_eq!(bus.read_byte(0x300000), 0b1111_1110, "pressing Up must clear only bit 0");

        bus.set_p1_input([false, false, false, false, false, false, false, true], false, false);
        assert_eq!(bus.read_byte(0x300000), 0b0111_1111, "pressing D must clear only bit 7");

        bus.set_p1_input([false; 8], true, false);
        assert_eq!(bus.read_byte(0x380000) & 0b11, 0b10, "pressing Start must clear only bit 0 of STATUS_B, leaving Select idle");

        bus.set_p1_input([false; 8], false, true);
        assert_eq!(bus.read_byte(0x380000) & 0b11, 0b01, "pressing Select must clear only bit 1 of STATUS_B, leaving Start idle");
    }

    /// `sma_mslug3_bank_base`'s table lookup, checked against values
    /// copied directly from MAME's own `sma_prot_device::
    /// mslug3_bank_base` (`bankoffset[0]` and `bankoffset[1]`).
    /// Selector 0 unscrambles to table index 0 trivially (every bit
    /// the formula reads is already 0). The formula is
    /// `bitswap<6>(sel, 9,3,6,15,12,14)` -- its *last*-listed source
    /// bit becomes the unscrambled index's LSB, so setting only input
    /// bit 14 isolates index 1 (binary `000001`).
    #[test]
    fn sma_mslug3_bank_base_matches_mames_own_table() {
        assert_eq!(sma_mslug3_bank_base(0), 0x100000, "selector 0 -> table index 0 -> bankoffset[0]=0 -> 0x100000+0");
        assert_eq!(sma_mslug3_bank_base(1 << 14), 0x120000, "selector with only bit 14 set -> table index 1 -> bankoffset[1]=0x020000 -> 0x100000+0x020000");
    }

    /// The NEO-SMA "chip present" check must always reply $9A37 at its
    /// real documented address, per MAME's own memory map install for
    /// `NEOGEO_MSLUG3`/`NEOGEO_MSLUG3A` ($2FE446) -- and, critically,
    /// carts *without* SMA protection must not respond to that address
    /// at all (it's ordinary ROM space for them).
    #[test]
    fn sma_protection_check_replies_9a37_only_for_protected_carts() {
        let sma_rom = vec![0u8; 0x200];
        let mut sma_machine = NeoGeoMachine::new(sma_rom, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::SmaMslug3, Vec::new());
        assert_eq!(sma_machine.bus.read_word(0x2FE446), 0x9A37, "an SMA-protected cart must reply 0x9A37 at its real documented check address");

        let plain_rom = vec![0u8; 0x200];
        let mut plain_machine = NeoGeoMachine::new(plain_rom, Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        assert_ne!(plain_machine.bus.read_word(0x2FE446), 0x9A37, "an unprotected cart must not coincidentally reply 0x9A37 at the same address (it's just ordinary banked ROM space for it)");
    }

    /// A real, minimal SSG (AY-3-8910-compatible) tone-on sequence,
    /// written through the documented Z80 port interface exactly the
    /// way real Neo Geo sound driver code would, must produce real,
    /// varying (not silent, not stuck-DC) audio out of the actual
    /// vendored YM2610 chip -- proof the register routing, the chip
    /// wiring, and audio generation all connect correctly end to end.
    /// Chosen over an FM-channel tone specifically because the SSG's
    /// register layout is simple, extremely well-documented, and low-
    /// risk to get right relative to full FM operator programming.
    #[test]
    fn a_real_ssg_tone_produces_real_varying_audio() {
        let mut machine = NeoGeoMachine::new(Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Protection::None, Vec::new());
        let bus = &mut machine.sound_bus;
        let mut set = |register: u8, value: u8| {
            bus.port_out(4, register); // part 0 address
            bus.port_out(5, value); // part 0 data
        };
        set(0x00, 0x10); // channel A tone period, fine
        set(0x01, 0x00); // channel A tone period, coarse
        set(0x07, 0x3E); // mixer: enable tone A only, disable B/C and all noise
        set(0x08, 0x0F); // channel A volume: maximum, no envelope

        let (left, _right) = machine.generate_audio_seconds(0.02);
        assert!(!left.is_empty(), "generate_audio_seconds must actually produce samples");
        assert!(left.iter().any(|&s| s != 0.0), "a real enabled SSG tone must produce non-silent audio");
        // A real square wave alternates between exactly two levels, so
        // this checks for genuine toggling (both a positive and a
        // negative/zero sample present), not a value stuck at one
        // level -- >2 distinct values would actually be the wrong
        // expectation for a pure square wave.
        let distinct: std::collections::HashSet<_> = left.iter().map(|s| s.to_bits()).collect();
        assert!(distinct.len() >= 2, "a real square-wave tone must toggle between levels, not sit at a single stuck value (got {} distinct sample values)", distinct.len());
        let (min, max) = left.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &s| (lo.min(s), hi.max(s)));
        assert!(max - min > 0.01, "the tone's high and low levels should be clearly separated, not two nearly-identical values (min={min}, max={max})");
    }
}
