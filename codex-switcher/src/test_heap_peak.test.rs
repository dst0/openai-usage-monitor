use super::peak_heap_bytes;
use std::hint::black_box;

const MIB: usize = 1 << 20;

#[test]
fn a_block_held_inside_the_operation_counts_its_size() {
    let ((), peak) = peak_heap_bytes(|| {
        black_box(vec![0u8; MIB]);
    });
    assert!((MIB..MIB + 4096).contains(&peak), "peak {peak}");
}

#[test]
fn growth_by_realloc_counts_the_old_and_new_block_at_once() {
    let mut buffer = Vec::<u8>::with_capacity(MIB / 2);
    let ((), peak) = peak_heap_bytes(|| {
        buffer.reserve_exact(MIB);
        black_box(&buffer);
    });
    assert!(peak >= MIB, "peak {peak}");
}
