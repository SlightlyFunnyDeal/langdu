//! That seeding the device makes a sampled run repeat itself.
//!
//! The test runs in a process of its own. A device's generator is global to
//! the process, and cargo runs a binary's tests in parallel, so any other test
//! drawing from that generator, including every one that initialises a model,
//! would consume the very numbers this one checks are the same twice.

use burn::prelude::*;

use crate::test_process::in_own_process;
use crate::tts::sampling::Filters;

const DRAWS: usize = 32;

fn draws(seed: u64, device: &Device) -> Vec<i32> {
    let filters = Filters {
        temperature: 1.0,
        top_k: 0,
        top_p: 1.0,
    };
    device.seed(seed);

    (0..DRAWS)
        .map(|_| {
            let logits = Tensor::<2>::from_floats([[1.0, 0.5, 0.25, 0.0, -0.5]], device);
            filters
                .draw(logits)
                .into_data()
                .as_slice::<i32>()
                .expect("int data")[0]
        })
        .collect()
}

#[test]
fn a_seeded_run_repeats_itself_and_a_different_seed_does_not() {
    in_own_process(
        "tts::tests::seeded::a_seeded_run_repeats_itself_and_a_different_seed_does_not",
        || {
            let device = Device::flex();

            let first = draws(7, &device);
            let again = draws(7, &device);
            let other = draws(8, &device);

            assert_eq!(first, again, "the same seed drew differently");
            assert_ne!(first, other, "two seeds drew identically");
            assert!(
                first.iter().any(|token| *token != first[0]),
                "a run that never varies is not sampling: {first:?}"
            );
        },
    );
}
