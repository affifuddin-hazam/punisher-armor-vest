//! The second way to the skull vest's picture, for a layer that reads the game's files itself (Tequila's native version).
//! There is no DirectStorage there: the layer has put its own functions in the place of the engine's streams of reads, and
//! keeps the tables of packed files in memory of its own. The engine still asks through its table of methods, so the
//! method "a part of a file" is watched there: the reads of our two pictures are handed to the method "a piece" as reads
//! from memory, which the layer brings to their place like any other (its renderer hears of them only that way).

use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use windows_sys::Win32::System::Diagnostics::Debug::{IMAGE_RUNTIME_FUNCTION_ENTRY, RtlAddFunctionTable};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc, VirtualProtect};

use crate::data::{read, stock_words};
use crate::mods::read_u64;

/// The engine's methods of a stream (1.0.2.1), where they are in its table, and how the second begins in the game's file.
pub const PIECE_SLOT: usize = 0x62F_C770;
pub const PART_SLOT: usize = 0x62F_C778;
const PIECE: usize = 0x28C_9680;
const PART: usize = 0x28C_9730;
const PART_BEGINS: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53];

/// A picture, as the game holds it.
pub const SIZE: usize = 0x1_0000;
/// Where the two pictures are in the interface store once unpacked.
pub const AT: [u64; 2] = [0x7F2_5000, 0x2EFC_F000];
/// How many words the store's table has, and which of them say where the two pictures are.
pub const WORDS: u32 = 11_912;
pub const WORD: [usize; 2] = [1116, 6758];
/// A piece of [`SIZE`] bytes that is not packed, as the engine describes one (its kind 4).
const PLAIN: u64 = (SIZE as u64) << 24 | SIZE as u64;

// The method in our place, copied to memory that is never freed. (device, stream, file, at; to, further, bytes)
std::arch::global_asm!(
    ".globl skull_vest_part",
    ".globl skull_vest_part_values",
    ".globl skull_vest_part_end",
    ".p2align 4",
    "skull_vest_part:",
    // Only the interface store as we know it, by its table.
    "cmp dword ptr [r8 + 0x28], {words}",
    "jne 9f",
    "mov rax, qword ptr [r8 + 0x20]",
    "mov r10, qword ptr [rip + 20f]",
    "cmp qword ptr [rax + {w0}], r10",
    "jne 9f",
    "mov r10, qword ptr [rip + 21f]",
    "cmp qword ptr [rax + {w0} + 8], r10",
    "jne 9f",
    "mov r10, qword ptr [rip + 22f]",
    "cmp qword ptr [rax + {w1}], r10",
    "jne 9f",
    "mov r10, qword ptr [rip + 23f]",
    "cmp qword ptr [rax + {w1} + 8], r10",
    "jne 9f",
    "mov r11, qword ptr [rip + 26f]",
    "mov qword ptr [r11 + 16], rax", // seen
    // In colour.
    "mov r10d, {at0}",
    "cmp r9, r10",
    "jne 3f",
    "cmp qword ptr [rsp + 0x38], {size}",
    "jne 3f",
    "cmp dword ptr [rdx + 0xC], 0",
    "jne 3f",
    "lock inc dword ptr [r11]",
    "mov r8, qword ptr [rip + 27f]",
    "jmp 10f",
    "3:", // Some of it, but not in the way we know?
    "lea rax, [r10 + {size}]",
    "cmp r9, rax",
    "jae 4f",
    "mov rax, qword ptr [rsp + 0x38]",
    "add rax, r9",
    "cmp rax, r10",
    "ja 8f",
    "4:",
    // Greyed out.
    "mov r10d, {at1}",
    "cmp r9, r10",
    "jne 5f",
    "cmp qword ptr [rsp + 0x38], {size}",
    "jne 5f",
    "cmp dword ptr [rdx + 0xC], 0",
    "jne 5f",
    "lock inc dword ptr [r11 + 4]",
    "mov r8, qword ptr [rip + 27f]",
    "add r8, {size}",
    "jmp 10f",
    "5:",
    "lea rax, [r10 + {size}]",
    "cmp r9, rax",
    "jae 9f",
    "mov rax, qword ptr [rsp + 0x38]",
    "add rax, r9",
    "cmp rax, r10",
    "jbe 9f",
    "8:",
    "lock inc dword ptr [r11 + 8]",
    "9:",
    "jmp qword ptr [rip + 24f]",
    // A piece from memory (r8) instead.
    ".p2align 4",
    "10:",
    "push rbx",
    "sub rsp, 0x40",
    "mov rbx, rdx",
    "mov dword ptr [rdx + 0xC], 1",
    "mov rax, qword ptr [rsp + 0x70]",
    "mov qword ptr [rsp + 0x20], rax",
    "mov rax, qword ptr [rsp + 0x78]",
    "mov qword ptr [rsp + 0x28], rax",
    "mov rax, qword ptr [rip + 28f]",
    "mov qword ptr [rsp + 0x30], rax",
    "mov qword ptr [rsp + 0x38], 4",
    "xor r9d, r9d",
    "call qword ptr [rip + 25f]",
    "mov dword ptr [rbx + 0xC], 0",
    "add rsp, 0x40",
    "pop rbx",
    "ret",
    "11:",
    ".p2align 3",
    "skull_vest_part_values:",
    "20: .quad 0", // the table's words
    "21: .quad 0",
    "22: .quad 0",
    "23: .quad 0",
    "24: .quad 0", // the layer's "a part of a file"
    "25: .quad 0", // its "a piece"
    "26: .quad 0", // our notes
    "27: .quad 0", // our pictures
    "28: .quad 0", // the word of a piece
    // For Windows, which walks the stack: where the part with a frame is, and what it does to the stack.
    ".long 10b - skull_vest_part",
    ".long 11b - skull_vest_part",
    ".long 12f - skull_vest_part",
    ".p2align 2",
    "12: .byte 1, 5, 2, 0, 5, 0x72, 1, 0x30",
    "skull_vest_part_end:",
    words = const WORDS,
    w0 = const WORD[0] * 8,
    w1 = const WORD[1] * 8,
    at0 = const AT[0],
    at1 = const AT[1],
    size = const SIZE,
);
unsafe extern "C" {
    static skull_vest_part: u8;
    static skull_vest_part_values: u8;
    static skull_vest_part_end: u8;
}

/// What the method writes down (in the memory that is never freed).
#[repr(C)]
pub struct Notes {
    /// How often each picture was answered.
    pub reads: [AtomicU32; 2],
    /// Reads of a part of them, or of more: those bring the game's own.
    pub others: AtomicU32,
    _0: u32,
    /// Where the store's table is, once the store was read.
    pub table: AtomicU64,
}

/// Whether a layer has put its own functions there, and the engine's table still names the game's.
pub fn there(base: usize) -> bool {
    read(base + PART, 8).is_some_and(|b| b != PART_BEGINS)
        && read_u64(base + PART_SLOT) == Some((base + PART) as u64)
        && read_u64(base + PIECE_SLOT) == Some((base + PIECE) as u64)
}

/// Our method in front of `part`, in memory that is never freed (a thread may be in it, or the layer in our pictures, when
/// the plugin is unloaded), and its notes.
pub fn method(part: usize, piece: usize, pictures: [&[u8; SIZE]; 2]) -> Option<(usize, &'static Notes)> {
    // SAFETY: new memory of our own, filled before anything else knows it; the method's bytes lie between its marks and
    // name nothing outside of them.
    unsafe {
        let (from, values, end) = (&raw const skull_vest_part, &raw const skull_vest_part_values, &raw const skull_vest_part_end);
        let (bytes, values) = (end.offset_from_unsigned(from), values.offset_from_unsigned(from));
        let data = VirtualAlloc(std::ptr::null(), SIZE * 2 + 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE).cast::<u8>();
        let page = VirtualAlloc(std::ptr::null(), 0x1000, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE).cast::<u8>();
        if data.is_null() || page.is_null() || bytes > 0x1000 {
            return None;
        }
        for (i, p) in pictures.iter().enumerate() {
            std::ptr::copy_nonoverlapping(p.as_ptr(), data.add(i * SIZE), SIZE);
        }
        let notes = data.add(SIZE * 2);
        std::ptr::copy_nonoverlapping(from, page, bytes);
        let [a, b] = stock_words();
        let filled = [a[0], a[1], b[0], b[1], part as u64, piece as u64, notes as u64, data as u64, PLAIN];
        page.add(values).cast::<[u64; 9]>().write_unaligned(filled);
        let mut was = 0;
        if VirtualProtect(page.cast(), 0x1000, PAGE_EXECUTE_READ, &mut was) == 0 {
            return None;
        }
        // (Only for whoever walks the stack: it works without.)
        RtlAddFunctionTable(page.add(values + size_of_val(&filled)).cast::<IMAGE_RUNTIME_FUNCTION_ENTRY>(), 1, page as u64);
        Some((page as usize, &*notes.cast::<Notes>()))
    }
}

impl Notes {
    /// Where the interface store's table is: only once the store was read, and is the one we know.
    pub fn seen(&self) -> Option<u64> {
        Some(self.table.load(Ordering::Relaxed)).filter(|&t| t != 0)
    }
}

#[cfg(test)]
#[path = "layer_tests.rs"]
pub mod tests;
