use std::hash::{Hash, Hasher};
use std::sync::Arc;

use iced::Subscription;
use iced::futures::stream;
use nirvana_core::Nirvana;
use tokio::sync::broadcast::error::RecvError;

/// Emits after every change to the config or the database, made by this
/// process or by another one.
pub(super) fn subscription(nirvana: &Arc<Nirvana>) -> Subscription<()> {
    Subscription::run_with(Watch(nirvana.clone()), |watch| {
        stream::unfold(watch.0.changes(), |mut changes| async move {
            match changes.recv().await {
                Ok(_) | Err(RecvError::Lagged(_)) => Some(((), changes)),
                Err(RecvError::Closed) => None,
            }
        })
    })
}

/// Emits when another GUI started and asked this one to show itself.
pub(super) fn show_requests(nirvana: &Arc<Nirvana>) -> Subscription<()> {
    Subscription::run_with(Watch(nirvana.clone()), |watch| {
        stream::unfold(watch.0.show_requests(), |mut shows| async move {
            match shows.recv().await {
                Ok(_) | Err(RecvError::Lagged(_)) => Some(((), shows)),
                Err(RecvError::Closed) => None,
            }
        })
    })
}

/// Identifies the subscription by the `Nirvana` it watches.
struct Watch(Arc<Nirvana>);

impl Hash for Watch {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}
