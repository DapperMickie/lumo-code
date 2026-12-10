use std::future::Future;
use std::time::Duration;

/// Waits between retries. Injected so tests run the backoff without real time passing.
pub trait Sleep: Sync {
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send;
}

/// Runtime-agnostic: `futures-timer` drives the delay from its own thread.
pub struct TimerSleep;

impl Sleep for TimerSleep {
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send {
        futures_timer::Delay::new(duration)
    }
}

impl<Z: Sleep> Sleep for &Z {
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send {
        (**self).sleep(duration)
    }
}
