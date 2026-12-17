use std::hash::Hash;

use dashmap::{DashMap, Entry};
use tokio::sync::broadcast::{Sender, channel, error::RecvError};

use crate::types::throttled::Throttled;

use super::Resolver;

pub type SenderMap<R> =
    DashMap<<R as Resolver>::Input, Sender<Result<<R as Resolver>::Output, ()>>>;

pub type ThrottledResolver<R> = Throttled<R, SenderMap<R>>;

/// Removes the pending entry if the leader future is dropped before it finishes, so that
/// followers see a closed channel instead of waiting forever.
struct PendingGuard<'a, R>
where
    R: Resolver,
    R::Input: Hash + Eq + Sized,
{
    pending: &'a SenderMap<R>,
    input: &'a R::Input,
    armed: bool,
}

impl<R> Drop for PendingGuard<'_, R>
where
    R: Resolver,
    R::Input: Hash + Eq + Sized,
{
    fn drop(&mut self) {
        if self.armed {
            self.pending.remove(self.input);
        }
    }
}

impl<R> Resolver for Throttled<R, SenderMap<R>>
where
    R: Resolver + Send + Sync + 'static,
    R::Input: Clone + Hash + Eq + Send + Sync + 'static,
    R::Output: Clone + Send + Sync + 'static,
{
    type Input = R::Input;
    type Output = Option<R::Output>;
    type Error = R::Error;

    async fn resolve(&self, input: &Self::Input) -> Result<Self::Output, Self::Error> {
        loop {
            match self.pending.entry(input.clone()) {
                Entry::Occupied(occupied) => {
                    // Subscribe before releasing the shard guard, so the leader cannot send
                    // between the lookup and the subscription.
                    let mut rx = occupied.get().subscribe();
                    drop(occupied);
                    match rx.recv().await {
                        Ok(Ok(output)) => return Ok(Some(output)),
                        Ok(Err(())) | Err(RecvError::Lagged(_)) => {
                            // The leader failed. Do not turn its failure into `Ok(None)`,
                            // which callers (and the cache) would read as "not found":
                            // retry directly so this caller sees its own result or error.
                            return self.inner.resolve(input).await.map(Some);
                        }
                        Err(RecvError::Closed) => continue,
                    }
                }
                Entry::Vacant(vacant) => {
                    let (tx, _) = channel(1);
                    vacant.insert(tx.clone());
                    let mut guard: PendingGuard<'_, R> =
                        PendingGuard { pending: &self.pending, input, armed: true };
                    let result = self.inner.resolve(input).await;
                    match &result {
                        Ok(output) => {
                            let _ = tx.send(Ok(output.clone()));
                        }
                        Err(_) => {
                            let _ = tx.send(Err(()));
                        }
                    }
                    self.pending.remove(input);
                    guard.armed = false;
                    return result.map(Some);
                }
            }
        }
    }
}
