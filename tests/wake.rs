use std::{
    cell::Cell,
    future::Future,
    pin::Pin,
    rc::Rc,
    sync::Arc,
    task::{Context, Wake, Waker},
    time::Duration,
};

use compio::runtime::{Runtime, spawn};
use local_event::{Event, EventListener};

trait GenericEvent: 'static {
    type Listener: Future<Output = ()>;

    fn new() -> Self;
    fn listen(&self) -> Self::Listener;
    fn notify_all(&self);
}

impl GenericEvent for local_event::Event {
    type Listener = local_event::EventListener;

    fn new() -> Self {
        Self::new()
    }

    fn listen(&self) -> Self::Listener {
        self.listen()
    }

    fn notify_all(&self) {
        self.notify(usize::MAX);
    }
}

impl GenericEvent for event_listener::Event {
    type Listener = event_listener::EventListener;

    fn new() -> Self {
        Self::new()
    }

    fn listen(&self) -> Self::Listener {
        self.listen()
    }

    fn notify_all(&self) {
        self.notify(usize::MAX);
    }
}

async fn wake_count<E: GenericEvent>() -> u64 {
    fn spawn_listener<E: GenericEvent>(event: &Rc<E>, counter: &Rc<Cell<u64>>) {
        let event = Rc::clone(event);
        let counter = Rc::clone(counter);

        spawn(async move {
            for _ in 0..1_000 {
                event.listen().await;
                counter.update(|count| count + 1);
            }
        })
        .detach();
    }

    let event = Rc::new(E::new());
    let counter = Rc::new(Cell::new(0));

    spawn_listener(&event, &counter);
    spawn_listener(&event, &counter);

    compio::time::sleep(Duration::from_millis(100)).await;
    event.notify_all();
    compio::time::sleep(Duration::from_millis(100)).await;

    counter.get()
}

#[test]
fn notification_wakes_each_listener_once() {
    Runtime::new().unwrap().block_on(async {
        let local = wake_count::<local_event::Event>().await;
        let upstream = wake_count::<event_listener::Event>().await;

        assert_eq!(local, upstream);
        assert_eq!(local, 2);
    });
}

#[test]
fn wake_can_reenter_event() {
    thread_local! {
        static EVENT: Event = Event::new();
        static PEER: EventListener = EVENT.with(Event::listen);
        static NEXT: Cell<Option<EventListener>> = const { Cell::new(None) };
    }

    struct Reenter;

    impl Wake for Reenter {
        fn wake(self: Arc<Self>) {
            assert!(PEER.with(EventListener::is_notified));
            EVENT.with(|event| {
                NEXT.set(Some(event.listen()));
                // Both notifications must already count toward this request.
                event.notify(2);
            });
        }
    }

    let event = EVENT.with(Clone::clone);
    let waker = Waker::from(Arc::new(Reenter));
    let mut cx = Context::from_waker(&waker);
    let mut first = event.listen();
    assert!(Pin::new(&mut first).poll(&mut cx).is_pending());
    // Register an unpolled listener after the one that will wake.
    assert!(!PEER.with(EventListener::is_notified));
    event.notify_all();

    let mut second = NEXT.take().unwrap();
    assert!(Pin::new(&mut second).poll(&mut cx).is_pending());
    drop(first);
    assert!(Pin::new(&mut second).poll(&mut cx).is_ready());

    let mut third = NEXT.take().unwrap();
    assert!(Pin::new(&mut third).poll(&mut cx).is_pending());
    event.notify_additional(1);
    assert!(third.is_notified());
    assert!(!NEXT.take().unwrap().is_notified());
}
