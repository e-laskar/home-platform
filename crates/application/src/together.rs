use std::{
    future::{Future, poll_fn},
    task::Poll,
};

/// Waits for all of these at the same time, so a slow one does not delay the others.
/// Results come in the order they are ready.
pub(crate) async fn together<T>(futures: impl Iterator<Item = impl Future<Output = T>>) -> Vec<T> {
    let mut waiting: Vec<_> = futures.map(Box::pin).collect();
    let mut results = Vec::with_capacity(waiting.len());
    poll_fn(|context| {
        waiting.retain_mut(|future| match future.as_mut().poll(context) {
            Poll::Ready(result) => {
                results.push(result);
                false
            }
            Poll::Pending => true,
        });
        if waiting.is_empty() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    })
    .await;
    results
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        pin::pin,
        task::{Context, Waker},
    };

    #[test]
    fn all_start_before_any_is_done() {
        let started = Cell::new(0);
        let waits_for_all = |name: &'static str| {
            let started = &started;
            let mut new = true;
            poll_fn(move |_| {
                if std::mem::take(&mut new) {
                    started.set(started.get() + 1);
                }
                if started.get() == 3 {
                    Poll::Ready(name)
                } else {
                    Poll::Pending
                }
            })
        };
        let mut all = pin!(together(["a", "b", "c"].into_iter().map(waits_for_all)));
        let mut context = Context::from_waker(Waker::noop());

        assert_eq!(all.as_mut().poll(&mut context), Poll::Pending);
        assert_eq!(
            all.as_mut().poll(&mut context),
            Poll::Ready(vec!["c", "a", "b"])
        );
    }
}
