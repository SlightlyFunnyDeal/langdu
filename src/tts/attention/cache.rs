//! The keys and values a stack has attended, in a buffer allocated once.

use burn::prelude::*;
use burn::tensor::s;

/// The keys and values of the positions attended so far.
///
/// One buffer per cache, allocated at the first append and sized to what the
/// pass may reach, each step written into it in place. Growing by
/// concatenation instead asks for a fresh, slightly longer buffer per layer
/// per step, which is a run of sizes a pooled allocator has nothing to
/// reuse: on an 8GB card a sentence of a few hundred frames walks it to
/// exhaustion.
#[derive(Debug, Clone)]
pub struct KeyValueCache {
    entries: Option<(Tensor<4>, Tensor<4>)>,
    capacity: usize,
    len: usize,
}

impl KeyValueCache {
    /// An empty cache reaching `capacity` positions.
    ///
    /// Nothing is allocated until the first append, which is what says how
    /// many rows and heads of what width the buffer holds.
    #[must_use]
    pub const fn new(capacity: usize) -> Self {
        Self {
            entries: None,
            capacity,
            len: 0,
        }
    }

    /// Positions the cache holds, which is where the next ones start.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Positions the cache was built to reach.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Whether no position has been cached.
    #[must_use]
    #[cfg(test)]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Forgets every cached position, readying the cache for an unrelated
    /// sequence.
    ///
    /// The buffer is kept: a caller clearing between frames wants the
    /// positions back rather than the allocation.
    pub const fn clear(&mut self) {
        self.len = 0;
    }

    /// Writes `keys` and `values` at the positions after what is held, and
    /// hands back the whole buffers.
    ///
    /// Past [`Self::len`] the buffers are zeros, which the mask forbids. The
    /// caller attends over the whole of them rather than over what is
    /// written, so that every tensor a step allocates is the same shape at
    /// the last position as at the first.
    ///
    /// Taking the buffers out of the cache before writing is what makes the
    /// write happen in place: burn copies first unless the handle is held
    /// once, so a caller keeping a returned buffer across the next append
    /// would silently pay for a copy of the whole cache.
    ///
    /// # Panics
    ///
    /// Panics if the appended positions run past the capacity, which is a
    /// state built for a shorter pass than the one running on it.
    pub(super) fn append(&mut self, keys: Tensor<4>, values: Tensor<4>) -> (Tensor<4>, Tensor<4>) {
        let appended = keys.dims()[2];
        assert!(
            self.len + appended <= self.capacity,
            "{appended} positions after {} run past a cache reaching {}",
            self.len,
            self.capacity
        );

        let (cached_keys, cached_values) = self.entries.take().unwrap_or_else(|| {
            (
                buffer_like(&keys, self.capacity),
                buffer_like(&values, self.capacity),
            )
        });

        let written = s![.., .., self.len..self.len + appended];
        let keys = cached_keys.slice_assign(written, keys);
        let values = cached_values.slice_assign(written, values);
        self.len += appended;

        self.entries = Some((keys.clone(), values.clone()));
        (keys, values)
    }
}

/// A buffer of `capacity` positions, shaped like the keys or values it will
/// be filled from.
///
/// Zeros rather than uninitialised memory: a forbidden score is `-inf` and
/// weighs exactly zero, but the value it weighs is still multiplied, and
/// zero times a NaN is a NaN.
fn buffer_like(filling: &Tensor<4>, capacity: usize) -> Tensor<4> {
    let [rows, heads, _, head_dim] = filling.dims();

    Tensor::zeros([rows, heads, capacity, head_dim], &filling.device())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn positions(count: usize) -> Tensor<4> {
        Tensor::ones([1, 2, count, 4], &Device::flex())
    }

    /// The buffer is allocated once at the capacity and written into, so
    /// what a cache reaches never depends on what has been put in it.
    #[test]
    fn appending_fills_a_buffer_of_the_capacity() {
        let mut cache = KeyValueCache::new(5);
        assert!(cache.is_empty());

        let (keys, values) = cache.append(positions(2), positions(2));

        assert_eq!(keys.dims(), [1, 2, 5, 4]);
        assert_eq!(values.dims(), [1, 2, 5, 4]);
        assert_eq!(cache.len(), 2);
        assert_eq!(cache.capacity(), 5);
        assert!(!cache.is_empty());
    }

    /// What is written lands after what was there, and what is not written
    /// stays the zeros the mask forbids.
    #[test]
    fn each_append_lands_after_the_last() {
        let mut cache = KeyValueCache::new(4);
        let _ = cache.append(positions(1), positions(1));

        let (keys, _) = cache.append(positions(2), positions(2));

        assert_eq!(cache.len(), 3);
        let held = keys.into_data();
        let held = held.as_slice::<f32>().expect("f32 data");
        let written: Vec<f32> = held.chunks(4).map(|position| position[0]).collect();
        assert_eq!(written, [1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 0.0]);
    }

    /// A clear is for the positions rather than the allocation, so the
    /// buffer it was reaching is still the buffer it reaches.
    #[test]
    fn clearing_keeps_the_buffer_it_reaches() {
        let mut cache = KeyValueCache::new(3);
        let _ = cache.append(positions(2), positions(2));

        cache.clear();

        assert!(cache.is_empty());
        assert_eq!(cache.capacity(), 3);
        assert_eq!(cache.append(positions(1), positions(1)).0.dims()[2], 3);
    }

    /// A cache is built for the pass that runs on it, so running past it is
    /// a state sized wrongly rather than a condition to be handled.
    #[test]
    #[should_panic(expected = "run past a cache reaching 2")]
    fn appending_past_the_capacity_panics() {
        let mut cache = KeyValueCache::new(2);

        let _ = cache.append(positions(3), positions(3));
    }
}
