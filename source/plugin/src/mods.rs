//! Reading the game, and its natives.
pub mod metaped;
pub mod natives;

pub fn read<const N: usize>(at: usize) -> Option<[u8; N]> {
    crate::data::read(at, N)?.try_into().ok()
}
pub fn read_u32(at: usize) -> Option<u32> {
    read(at).map(u32::from_le_bytes)
}
pub fn read_u64(at: usize) -> Option<u64> {
    read(at).map(u64::from_le_bytes)
}
