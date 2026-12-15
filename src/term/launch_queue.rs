//! Starting terminals a few at a time. A shell's startup scripts (a profile,
//! an rc file, version managers, prompt themes) take a second or more of CPU;
//! restoring dozens of tabs at once would run all of them together and leave
//! every tab, the one in front included, waiting a minute or longer.
//!
//! A terminal holds a `Slot` from just before its program starts until the
//! program is ready (its first prompt, its exit, or a time limit; the widget
//! decides). Terminals on screen get one at once; hidden ones wait until fewer
//! than `limit` are starting, oldest first. A waiting terminal that comes on
//! screen goes ahead of the rest as soon as `poke` is called.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

pub struct LaunchQueue {
    state: Rc<RefCell<State>>,
}

struct State {
    limit: usize,
    /// Slots handed out and not yet dropped.
    running: usize,
    waiting: Vec<Waiter>,
    next_id: u64,
}

struct Waiter {
    id: u64,
    visible: Box<dyn Fn() -> bool>,
    wake: async_channel::Sender<()>,
}

/// Permission to be starting. Dropping it lets the next terminal start.
pub struct Slot {
    state: Weak<RefCell<State>>,
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(state) = self.state.upgrade() {
            {
                let mut state = state.borrow_mut();
                state.running = state.running.saturating_sub(1);
            }
            pump(&state);
        }
    }
}

/// Takes a waiter out of the queue when its `acquire` is dropped before it
/// gets a slot, and gives back a slot that was granted but never collected.
struct Pending {
    state: Weak<RefCell<State>>,
    id: u64,
    collected: bool,
}

impl Drop for Pending {
    fn drop(&mut self) {
        if self.collected {
            return;
        }
        let Some(state) = self.state.upgrade() else {
            return;
        };
        let granted = {
            let mut state = state.borrow_mut();
            let before = state.waiting.len();
            let id = self.id;
            state.waiting.retain(|w| w.id != id);
            let granted = state.waiting.len() == before;
            if granted {
                state.running = state.running.saturating_sub(1);
            }
            granted
        };
        if granted {
            pump(&state);
        }
    }
}

impl LaunchQueue {
    pub fn new(limit: usize) -> Self {
        Self {
            state: Rc::new(RefCell::new(State {
                limit: limit.max(1),
                running: 0,
                waiting: Vec::new(),
                next_id: 0,
            })),
        }
    }

    /// Waits for a slot. `visible` says whether the terminal is on screen
    /// now; it is asked again whenever a slot frees up or `poke` is called.
    pub async fn acquire(&self, visible: impl Fn() -> bool + 'static) -> Slot {
        let (wake, woken) = async_channel::bounded(1);
        let id = {
            let mut state = self.state.borrow_mut();
            if visible() || (state.waiting.is_empty() && state.running < state.limit) {
                state.running += 1;
                return Slot {
                    state: Rc::downgrade(&self.state),
                };
            }
            let id = state.next_id;
            state.next_id += 1;
            state.waiting.push(Waiter {
                id,
                visible: Box::new(visible),
                wake,
            });
            id
        };
        let mut pending = Pending {
            state: Rc::downgrade(&self.state),
            id,
            collected: false,
        };
        // The sender lives in the queue until this waiter is granted, so the
        // only wake-up is a grant.
        let _ = woken.recv().await;
        pending.collected = true;
        Slot {
            state: Rc::downgrade(&self.state),
        }
    }

    /// A waiting terminal may have come on screen: let it start now.
    pub fn poke(&self) {
        pump(&self.state);
    }

    #[cfg(test)]
    fn counts(&self) -> (usize, usize) {
        let state = self.state.borrow();
        (state.running, state.waiting.len())
    }
}

/// Hands out slots: to every waiter on screen, then to the oldest hidden
/// ones while fewer than `limit` are starting.
fn pump(state: &Rc<RefCell<State>>) {
    let mut state = state.borrow_mut();
    let mut i = 0;
    while i < state.waiting.len() {
        if (state.waiting[i].visible)() {
            let waiter = state.waiting.remove(i);
            grant(&mut state, waiter);
        } else {
            i += 1;
        }
    }
    while state.running < state.limit && !state.waiting.is_empty() {
        let waiter = state.waiting.remove(0);
        grant(&mut state, waiter);
    }
}

fn grant(state: &mut State, waiter: Waiter) {
    // A full or closed channel means the waiter is gone; its `Pending` has
    // nothing left to undo once it is out of `waiting`.
    if waiter.wake.try_send(()).is_ok() {
        state.running += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::future::Future;
    use std::pin::Pin;
    use std::task::{Context, Poll, Waker};

    type Acquire = Pin<Box<dyn Future<Output = Slot>>>;

    fn poll(future: &mut Acquire) -> Option<Slot> {
        match future
            .as_mut()
            .poll(&mut Context::from_waker(Waker::noop()))
        {
            Poll::Ready(slot) => Some(slot),
            Poll::Pending => None,
        }
    }

    fn acquire(queue: &LaunchQueue, visible: &Rc<Cell<bool>>) -> Acquire {
        let visible = visible.clone();
        let queue = LaunchQueue {
            state: queue.state.clone(),
        };
        Box::pin(async move { queue.acquire(move || visible.get()).await })
    }

    #[test]
    fn hidden_terminals_start_a_few_at_a_time_in_order() {
        let queue = LaunchQueue::new(2);
        let hidden = Rc::new(Cell::new(false));
        let mut tabs: Vec<Acquire> = (0..4).map(|_| acquire(&queue, &hidden)).collect();
        let first = poll(&mut tabs[0]).expect("free slot");
        let _second = poll(&mut tabs[1]).expect("free slot");
        assert!(poll(&mut tabs[2]).is_none());
        assert!(poll(&mut tabs[3]).is_none());
        assert_eq!(queue.counts(), (2, 2));

        drop(first);
        assert!(poll(&mut tabs[3]).is_none(), "oldest waiter goes first");
        let _third = poll(&mut tabs[2]).expect("next in line");
        assert_eq!(queue.counts(), (2, 1));
    }

    #[test]
    fn terminals_on_screen_never_wait() {
        let queue = LaunchQueue::new(1);
        let hidden = Rc::new(Cell::new(false));
        let shown = Rc::new(Cell::new(true));
        let _busy = poll(&mut acquire(&queue, &hidden)).expect("free slot");
        let mut waiting = acquire(&queue, &hidden);
        assert!(poll(&mut waiting).is_none());

        let _front = poll(&mut acquire(&queue, &shown)).expect("on screen starts at once");
        assert_eq!(queue.counts(), (2, 1));
    }

    #[test]
    fn a_waiting_terminal_brought_on_screen_goes_ahead() {
        let queue = LaunchQueue::new(1);
        let hidden = Rc::new(Cell::new(false));
        let later = Rc::new(Cell::new(false));
        let _busy = poll(&mut acquire(&queue, &hidden)).expect("free slot");
        let mut older = acquire(&queue, &hidden);
        let mut newer = acquire(&queue, &later);
        assert!(poll(&mut older).is_none() && poll(&mut newer).is_none());

        later.set(true);
        queue.poke();
        let _newer = poll(&mut newer).expect("on screen now");
        assert!(poll(&mut older).is_none());
    }

    #[test]
    fn closing_a_tab_gives_back_its_place_or_slot() {
        let queue = LaunchQueue::new(1);
        let hidden = Rc::new(Cell::new(false));
        let busy = poll(&mut acquire(&queue, &hidden)).expect("free slot");
        let mut closed = acquire(&queue, &hidden);
        let mut next = acquire(&queue, &hidden);
        assert!(poll(&mut closed).is_none() && poll(&mut next).is_none());

        // Granted but never collected: the slot passes on.
        drop(busy);
        assert_eq!(queue.counts(), (1, 1));
        drop(closed);
        let _next = poll(&mut next).expect("slot passed on");
        assert_eq!(queue.counts(), (1, 0));

        // Dropped while still waiting: it simply leaves the queue.
        let mut gone = acquire(&queue, &hidden);
        assert!(poll(&mut gone).is_none());
        drop(gone);
        assert_eq!(queue.counts(), (1, 0));
    }
}
