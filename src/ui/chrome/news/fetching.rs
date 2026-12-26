//! Fetching every feed followed, each on a thread of its own and read
//! there, so one slow site holds up nothing but itself and the frame waits
//! on none of them.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};

use crate::client::background;
use crate::client::news::{Listing, parse};
use crate::client::wake;
use bevy_ecs::prelude::{Commands, ResMut, Resource};
use rust_i18n::t;

use super::reach::NewsReach;
use super::state::News;
use crate::ui::chrome::toast::Toasts;
use crate::ui::queue::tasks::{TaskId, TaskKind, TaskStatus, Tasks};

/// What a feed's thread sends: the feed's address, and what its fetch came
/// to. By address rather than place, since a feed may be stopped following
/// while its fetch is under way and the places after it move up.
type Fetched = (String, Result<Listing, String>);

/// A fetch of every feed in flight, and listed on the jobs while it is,
/// until each thread has been heard from or its row is cancelled.
#[derive(Resource)]
pub struct NewsFetch {
    done: Mutex<Receiver<Fetched>>,
    task: TaskId,
    asked: usize,
    heard: usize,
    failed: usize,
}

#[cfg(test)]
impl NewsFetch {
    /// A fetch of `feeds` feeds standing in flight, listed in `tasks`,
    /// answered by whatever the returned end sends, which is what the
    /// threads would have done.
    pub fn standing(tasks: &mut Tasks, feeds: usize) -> (Self, std::sync::mpsc::Sender<Fetched>) {
        let (says, done) = std::sync::mpsc::channel();
        let task = tasks.start(TaskKind::Refresh { feeds });
        let fetch = Self {
            done: Mutex::new(done),
            task,
            asked: feeds,
            heard: 0,
            failed: 0,
        };
        (fetch, says)
    }
}

/// Starts fetching every feed `news` follows, unless a fetch is under way,
/// and lists it in `tasks`.
///
/// # Errors
///
/// A fetch is under way, or no thread could be started for one.
pub fn start_fetch(
    news: &mut News,
    reach: &NewsReach,
    is_fetching: bool,
    tasks: &mut Tasks,
    commands: &mut Commands,
) -> Result<(), String> {
    if is_fetching {
        return Err(t!("news.already").into_owned());
    }
    let urls = news.feed_urls();
    if urls.is_empty() {
        return Ok(());
    }
    let (task, stop) = tasks.start_stoppable(TaskKind::Refresh { feeds: urls.len() });
    let (says, done) = wake::channel();
    for url in &urls {
        let (says, reach, url, stop) = (says.clone(), reach.clone(), url.clone(), stop.clone());
        let started = background::start_async("langdu-news", async move {
            let listing = fetched(&reach, &url, &stop).await;
            let _ = says.send((url, listing));
        });
        if started.is_err() {
            tasks.end(task, TaskStatus::Failed);
            return Err(t!("news.no-thread").into_owned());
        }
    }
    commands.insert_resource(NewsFetch {
        done: Mutex::new(done),
        task,
        asked: urls.len(),
        heard: 0,
        failed: 0,
    });
    Ok(())
}

/// What the feed at `url` lists now, its body kept for the next session
/// unless the fetch was `stopped` meanwhile: a cancelled refresh takes
/// nothing after it, in this session or the next.
async fn fetched(reach: &NewsReach, url: &str, stopped: &AtomicBool) -> Result<Listing, String> {
    let body = reach.web().get(url).await?;
    let listing = parse(&body)?;
    if let Some(bodies) = &reach.bodies
        && !stopped.load(Ordering::Relaxed)
        && !bodies.keep(url, &body)
    {
        tracing::warn!(url, "a feed's body was not kept");
    }
    Ok(listing)
}

/// Takes up every feed heard from since the last frame, noting how many
/// on its row, and once every thread has finished, says how many failed. A
/// fetch cancelled on the jobs keeps the feeds it took and takes no more.
pub fn settle_news(
    fetching: Option<ResMut<NewsFetch>>,
    mut news: ResMut<News>,
    mut tasks: ResMut<Tasks>,
    mut toasts: ResMut<Toasts>,
    mut commands: Commands,
) {
    let Some(mut fetching) = fetching else {
        return;
    };
    if !tasks.is_running(fetching.task) {
        commands.remove_resource::<NewsFetch>();
        return;
    }
    loop {
        let heard = fetching
            .done
            .lock()
            .map_or(Err(TryRecvError::Disconnected), |done| done.try_recv());
        match heard {
            Ok((url, fetched)) => {
                fetching.failed += usize::from(fetched.is_err());
                fetching.heard += 1;
                news.take(&url, fetched);
                let note = format!("{}/{}", fetching.heard, fetching.asked);
                tasks.note(fetching.task, note);
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => break,
        }
    }
    tasks.end(fetching.task, TaskStatus::Done);
    match fetching.failed {
        0 => {}
        1 => toasts.warn(t!("news.failed.one", count = 1)),
        count => toasts.warn(t!("news.failed.other", count = count)),
    }
    commands.remove_resource::<NewsFetch>();
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::{NewsReach, fetched};
    use crate::client::background::wait;
    use crate::client::news::Bodies;
    use crate::ui::test_harness::temp_dir;

    /// A feed answering after its refresh was cancelled is not kept for the
    /// next session; one answering before is.
    #[test]
    fn a_stopped_refresh_keeps_no_body() {
        let body = r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>t</title></feed>"#;
        let url = "https://news.example/feed";
        for (stopped, kept) in [(true, 0), (false, 1)] {
            let dir = temp_dir(&format!("kept-{stopped}"));
            let mut reach = NewsReach::canned(&[(url, body)]);
            reach.bodies = Some(Bodies::at(dir.clone()));

            let stopped_by = AtomicBool::new(stopped);
            let listing = wait(fetched(&reach, url, &stopped_by)).expect("it waits");
            listing.expect("it parses");

            let held = std::fs::read_dir(&dir).map_or(0, Iterator::count);
            assert_eq!(held, kept, "stopped: {stopped}");
        }
    }
}
