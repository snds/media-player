//! A merge state kept in step with a store. Handles repeats and re-timed events.

use crate::event::Event;
use crate::merge::State;
use crate::rules::Rules;
use crate::store::{StoreError, SyncStore};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Inserted {
    New,
    /// Already known with this time. Nothing changed. This is what makes retries safe.
    Duplicate,
    /// Known with another time: the server re-timed it, so this copy replaces the old.
    Retimed,
}

#[derive(Debug)]
pub struct Replica<S> {
    store: S,
    state: State,
}

impl<S: SyncStore> Replica<S> {
    pub fn new(store: S, rules: Rules) -> Replica<S> {
        Replica {
            store,
            state: State::new(rules),
        }
    }

    /// Rebuild the merge state from what the store holds: the log, then any queued
    /// event the log no longer has because a purge removed it. A queued copy never
    /// replaces a logged one: the logged copy may carry the server's new time.
    pub fn load(store: S, rules: Rules) -> Result<Replica<S>, StoreError> {
        let mut r = Replica::new(store, rules);
        r.rebuild(rules)?;
        Ok(r)
    }

    /// Forget the merge state and work it out again from what the store holds now, as
    /// [`Replica::load`] does. For after the store itself changed underneath, such as a
    /// profile switch.
    pub(crate) fn rebuild(&mut self, rules: Rules) -> Result<(), StoreError> {
        self.state = State::new(rules);
        for e in self.store.all_events()? {
            self.state.apply(&e);
        }
        for e in self.store.queue()? {
            if self.store.event_hlc(e.id)?.is_none() {
                self.insert(&e)?;
            }
        }
        Ok(())
    }

    /// Bring in an event from elsewhere. Safe to call any number of times.
    pub fn insert(&mut self, e: &Event) -> Result<Inserted, StoreError> {
        match self.store.event_hlc(e.id)? {
            Some(hlc) if hlc == e.hlc => Ok(Inserted::Duplicate),
            Some(_) => {
                self.store.put_event(e)?;
                let target = e.target();
                self.state.clear_target(&target);
                for known in self.store.events_for(&target)? {
                    self.state.apply(&known);
                }
                Ok(Inserted::Retimed)
            }
            None => {
                self.store.put_event(e)?;
                self.state.apply(e);
                Ok(Inserted::New)
            }
        }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub(crate) fn state_mut(&mut self) -> &mut State {
        &mut self.state
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    pub(crate) fn store_mut(&mut self) -> &mut S {
        &mut self.store
    }

    pub fn into_store(self) -> S {
        self.store
    }
}
