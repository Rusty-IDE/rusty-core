//! What an ARM program has in its registers, with instructions written by hand.

use super::{
    super::{instructions::instructions, open_program::open_program},
    LINUX_ARM,
};

/// Where the code of the test program begins. There is room for twelve instructions.
const START: u64 = 0x165C;

const PAGE_0_IN_X0: u32 = 0xF0FF_FFE0;
const PAGE_0_IN_X19: u32 = 0xF0FF_FFF3;
/// add x0, x0, #0x636
const ADD_TO_X0: u32 = 0x9118_D800;
/// add x0, x19, #0x636
const X19_PLUS: u32 = 0x9118_DA60;
/// ldr x1, [x0, #8]
const LOAD_FROM_X0: u32 = 0xF940_0401;
/// str q0, [x0, #0x10]
const STORE_16_BYTES: u32 = 0x3D80_0400;
/// ldp x1, x0, [sp]
const LOAD_TWO: u32 = 0xA940_03E1;
const CALL_NEXT: u32 = 0x9400_0001;

/// The address that the last of these reaches.
fn last_reaches(code: &[u32]) -> Option<u64> {
    let mut program = open_program(LINUX_ARM.to_vec(), None).expect("it is one");
    let place = program.section_at(START).expect("it is code").bytes.start;
    let words = program.data[place..].as_chunks_mut::<4>().0;
    for (word, bytes) in code.iter().zip(words) {
        *bytes = word.to_le_bytes();
    }
    let mut all = instructions(&program, START).expect("it is ARM");
    all.nth(code.len() - 1).expect("it is there").reaches
}

#[test]
fn an_address_is_put_together_in_steps() {
    assert_eq!(last_reaches(&[PAGE_0_IN_X0]), None);
    assert_eq!(last_reaches(&[PAGE_0_IN_X0, ADD_TO_X0]), Some(0x636));
    let load = [PAGE_0_IN_X0, ADD_TO_X0, LOAD_FROM_X0];
    assert_eq!(last_reaches(&load), Some(0x63E));
    let store = [PAGE_0_IN_X0, ADD_TO_X0, STORE_16_BYTES];
    assert_eq!(last_reaches(&store), Some(0x646));
}

#[test]
fn what_a_register_held_is_forgotten_when_it_is_filled_again() {
    assert_eq!(last_reaches(&[PAGE_0_IN_X0, LOAD_TWO, ADD_TO_X0]), None);
    let twice = [PAGE_0_IN_X0, LOAD_FROM_X0, LOAD_FROM_X0];
    assert_eq!(last_reaches(&twice), Some(8), "x0 was only read");
}

#[test]
fn a_call_keeps_only_the_registers_it_has_to_keep() {
    assert_eq!(last_reaches(&[PAGE_0_IN_X0, CALL_NEXT, ADD_TO_X0]), None);
    let kept = [PAGE_0_IN_X19, CALL_NEXT, X19_PLUS];
    assert_eq!(last_reaches(&kept), Some(0x636));
}
