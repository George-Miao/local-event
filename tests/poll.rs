use std::{
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    task::{Context, Wake, Waker},
};

use local_event::Event;

#[derive(Default)]
struct Counter(AtomicUsize);

impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn repoll_wakes_only_the_latest_task() {
    let event = Event::new();
    let mut listener = event.listen();
    let first = Arc::new(Counter::default());
    let last = Arc::new(Counter::default());
    let a = Waker::from(first.clone());
    let b = Waker::from(last.clone());

    for waker in [&a, &a, &b, &b] {
        let mut cx = Context::from_waker(waker);
        assert!(Pin::new(&mut listener).poll(&mut cx).is_pending());
    }

    event.notify(1);
    assert_eq!(first.0.load(Ordering::Relaxed), 0);
    assert_eq!(last.0.load(Ordering::Relaxed), 1);
    let mut cx = Context::from_waker(&b);
    assert!(Pin::new(&mut listener).poll(&mut cx).is_ready());
}
