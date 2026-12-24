use application::Home;
use domain::Retention;
use std::{
    future::Future,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const A_MINUTE: Duration = Duration::from_secs(60);

pub(crate) async fn every_minute<F: Future<Output = ()>>(
    clock: impl Fn() -> SystemTime,
    mut tick: impl FnMut(SystemTime) -> F,
) {
    loop {
        tokio::time::sleep(until_next_minute(clock())).await;
        tick(clock()).await;
    }
}

fn until_next_minute(now: SystemTime) -> Duration {
    let since_epoch = now.duration_since(UNIX_EPOCH).unwrap_or_default();
    let into_the_minute =
        Duration::from_nanos((since_epoch.as_nanos() % A_MINUTE.as_nanos()) as u64);
    A_MINUTE - into_the_minute
}

pub(crate) async fn tick(home: &Home, at: SystemTime, retention: Retention) {
    for failure in home.run_due_automations(at).await {
        eprintln!("a timed automation failed: {failure}");
    }
    forget_old_history(home, at, retention);
    for failure in home.back_up_if_due(at).await {
        eprintln!("{failure}");
    }
}

pub(crate) fn forget_old_history(home: &Home, at: SystemTime, retention: Retention) {
    if let Err(failure) = home.forget_history(at, retention) {
        eprintln!("forgetting old history failed: {failure}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::{Arc, Mutex},
        time::{Duration, UNIX_EPOCH},
    };
    use tokio::time::Instant;

    #[test]
    fn the_next_minute_starts_at_its_first_second() {
        let at = |seconds: u64, nanos: u32| UNIX_EPOCH + Duration::new(seconds, nanos);
        assert_eq!(until_next_minute(at(120, 0)), Duration::from_secs(60));
        assert_eq!(until_next_minute(at(150, 0)), Duration::from_secs(30));
        assert_eq!(
            until_next_minute(at(179, 500_000_000)),
            Duration::from_millis(500)
        );
        assert_eq!(
            until_next_minute(UNIX_EPOCH - Duration::from_secs(1)),
            Duration::from_secs(60)
        );
    }

    #[tokio::test(start_paused = true)]
    async fn it_ticks_at_the_start_of_every_minute() {
        let started = Instant::now();
        let clock = move || UNIX_EPOCH + Duration::from_secs(45) + started.elapsed();
        let ticks = Arc::new(Mutex::new(Vec::new()));
        let recorded = ticks.clone();
        tokio::spawn(every_minute(clock, move |at| {
            recorded.lock().unwrap().push(at);
            std::future::ready(())
        }));

        for _ in 0..1500 {
            tokio::time::advance(Duration::from_millis(100)).await;
        }

        let minutes: Vec<_> = ticks
            .lock()
            .unwrap()
            .iter()
            .map(|at| at.duration_since(UNIX_EPOCH).unwrap().as_secs())
            .collect();
        assert_eq!(minutes, [60, 120, 180]);
    }
}
