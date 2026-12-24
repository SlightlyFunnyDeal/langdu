//! The queue of work a voice is asked for: which chapters, of which kind,
//! in what order, and how far each has got.

pub mod job;
pub mod jobs;
pub mod kept;
#[cfg(test)]
mod tests;
