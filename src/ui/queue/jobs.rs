//! The queue as the app holds it: the client's jobs, as a resource.

use bevy_derive::{Deref, DerefMut};
use bevy_ecs::prelude::Resource;

pub use crate::client::queue::jobs::{Job, JobId, JobKind, JobStatus};

/// Every job, in the order the reader arranged them.
#[derive(Debug, Default, Resource, Deref, DerefMut)]
pub struct Jobs(pub crate::client::queue::jobs::Jobs);
