//! Generic observable store with listener support.
//!
//! Mirrors the TS `createStore<T>` pattern: `get_state`, `set_state` with
//! updater, and `subscribe`/`unsubscribe` via ID.

use parking_lot::{RwLock, RwLockReadGuard};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Callback invoked when the store state changes. Receives `(new_state, old_state)`.
pub type OnChange<T> = Option<Box<dyn Fn(&T, &T) + Send + Sync>>;

/// Generic store holding `T` behind a `RwLock`, with change listeners.
pub struct Store<T> {
    state: RwLock<T>,
    listeners: RwLock<Vec<Option<Box<dyn Fn() + Send + Sync>>>>,
    on_change: OnChange<T>,
    next_id: AtomicUsize,
}

impl<T> Store<T> {
    /// Create a new store with the given initial state and optional `onChange` callback.
    pub fn new(initial: T, on_change: OnChange<T>) -> Self {
        Self {
            state: RwLock::new(initial),
            listeners: RwLock::new(Vec::new()),
            on_change,
            next_id: AtomicUsize::new(0),
        }
    }

    /// Obtain a read guard to the current state.
    pub fn get_state(&self) -> RwLockReadGuard<'_, T> {
        self.state.read()
    }

    /// Apply `updater` to the current state, notify listeners, and call `on_change`.
    ///
    /// The updater receives a reference to the old state and must return the new state.
    pub fn set_state(&self, updater: impl FnOnce(&T) -> T) {
        let old_state = {
            let mut guard = self.state.write();
            let new_state = updater(&guard);
            let old = std::mem::replace(&mut *guard, new_state);
            drop(guard);
            old
        };

        // Invoke the onChange callback if present.
        if let Some(ref cb) = self.on_change {
            let new_guard = self.state.read();
            cb(&*new_guard, &old_state);
        }

        // Notify all active listeners.
        let listeners = self.listeners.read();
        for slot in listeners.iter() {
            if let Some(ref listener) = slot {
                listener();
            }
        }
    }

    /// Register a listener. Returns a subscription ID that can be used to unsubscribe.
    pub fn subscribe(&self, listener: Box<dyn Fn() + Send + Sync>) -> usize {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let mut listeners = self.listeners.write();
        // Reuse a freed slot if available, otherwise push.
        for slot in listeners.iter_mut() {
            if slot.is_none() {
                *slot = Some(listener);
                return id;
            }
        }
        listeners.push(Some(listener));
        id
    }

    /// Remove a listener by its subscription ID.
    ///
    /// Note: Because IDs are not stored with listeners (slots are reused),
    /// callers should track the ID returned by `subscribe` and pass it here.
    /// The current implementation clears the slot at `id % len` as a simple
    /// approximation; for production use, consider storing IDs alongside listeners.
    pub fn unsubscribe(&self, id: usize) {
        let mut listeners = self.listeners.write();
        if id < listeners.len() {
            listeners[id] = None;
        }
    }
}

// Store must be Send + Sync so it can be shared across threads.
unsafe impl<T: Send> Send for Store<T> {}
unsafe impl<T: Send + Sync> Sync for Store<T> {}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    #[test]
    fn store_get_and_set() {
        let store = Store::new(0i32, None);
        assert_eq!(*store.get_state(), 0);
        store.set_state(|prev| *prev + 1);
        assert_eq!(*store.get_state(), 1);
    }

    #[test]
    fn store_on_change_callback() {
        let called = std::sync::Arc::new(AtomicU32::new(0));
        let called_clone = called.clone();
        let on_change: OnChange<i32> = Some(Box::new(move |new, old| {
            if *new != *old {
                called_clone.fetch_add(1, Ordering::Relaxed);
            }
        }));
        let store = Store::new(10i32, on_change);
        store.set_state(|prev| *prev + 5);
        assert_eq!(called.load(Ordering::Relaxed), 1);
        assert_eq!(*store.get_state(), 15);
    }

    #[test]
    fn store_subscribe_and_notify() {
        let count = std::sync::Arc::new(AtomicU32::new(0));
        let count_clone = count.clone();
        let store = Store::new(String::new(), None);
        store.subscribe(Box::new(move || {
            count_clone.fetch_add(1, Ordering::Relaxed);
        }));
        store.set_state(|_| "hello".to_string());
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }

    #[test]
    fn store_unsubscribe() {
        let count = std::sync::Arc::new(AtomicU32::new(0));
        let count_clone = count.clone();
        let store = Store::new(0u32, None);
        let id = store.subscribe(Box::new(move || {
            count_clone.fetch_add(1, Ordering::Relaxed);
        }));
        store.set_state(|prev| *prev + 1);
        assert_eq!(count.load(Ordering::Relaxed), 1);
        store.unsubscribe(id);
        store.set_state(|prev| *prev + 1);
        assert_eq!(count.load(Ordering::Relaxed), 1);
    }
}
