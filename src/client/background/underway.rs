//! Futures under way in a page of a browser, which no runtime drives: each is
//! asked after once a frame, until it is done.

use std::pin::Pin;
use std::task::{Context, Waker};

/// Work that sends what it comes to itself.
type Work = Pin<Box<dyn Future<Output = ()> + Send>>;

/// The work under way, in the order it was started.
#[derive(Default)]
pub(super) struct Underway(Vec<Work>);

impl Underway {
    /// None yet.
    pub(super) const fn new() -> Self {
        Self(Vec::new())
    }

    pub(super) fn add(&mut self, work: impl Future<Output = ()> + Send + 'static) {
        self.0.push(Box::pin(work));
    }

    /// Asks after each, letting go of those that are done.
    pub(super) fn ask(&mut self) {
        let mut context = Context::from_waker(Waker::noop());
        self.0
            .retain_mut(|work| work.as_mut().poll(&mut context).is_pending());
    }

    /// Takes up `started`, the work begun while this was being asked after.
    pub(super) fn follow(&mut self, started: &mut Self) {
        self.0.append(&mut started.0);
    }
}

#[cfg(test)]
mod tests {
    use std::future::poll_fn;
    use std::sync::mpsc;
    use std::task::Poll;

    use super::Underway;

    /// What is ready the `frames`th time it is asked after.
    async fn ready_after(mut frames: u8) {
        poll_fn(|_| {
            frames -= 1;
            if frames == 0 {
                Poll::Ready(())
            } else {
                Poll::Pending
            }
        })
        .await;
    }

    /// Work that waits is asked again at the next frame and no more once it
    /// is done, and work beside it is not held up meanwhile.
    #[test]
    fn each_is_asked_after_until_it_is_done() {
        let (says, heard) = mpsc::channel();
        let mut underway = Underway::new();
        for (name, frames) in [("slow", 3), ("quick", 1)] {
            let says = says.clone();
            underway.add(async move {
                ready_after(frames).await;
                says.send(name).expect("the test listens");
            });
        }

        let mut frames: Vec<Vec<&str>> = Vec::new();
        for _ in 0..4 {
            underway.ask();
            frames.push(heard.try_iter().collect());
        }

        assert_eq!(frames, [vec!["quick"], vec![], vec!["slow"], vec![]]);
    }

    /// What was begun meanwhile is asked after from the next frame, beside
    /// what is still under way.
    #[test]
    fn what_was_begun_meanwhile_follows() {
        let (says, heard) = mpsc::channel();
        let begun = |name| {
            let says = says.clone();
            async move {
                ready_after(2).await;
                says.send(name).expect("the test listens");
            }
        };
        let (mut underway, mut started) = (Underway::new(), Underway::new());
        underway.add(begun("first"));
        underway.ask();
        started.add(begun("second"));

        underway.follow(&mut started);
        underway.ask();
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["first"]);
        underway.ask();
        assert_eq!(heard.try_iter().collect::<Vec<_>>(), ["second"]);
    }
}
