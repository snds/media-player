//! The metadata cache in the facade (CORE-031): cache-first reads, refreshes, server events,
//! and the profile rule. The full rules are `core/docs/sync-rules.md` section 18.
//!
//! **The profile rule.** A cached answer is shown only to the profile it was fetched for, and
//! only while the core knows for certain which profile this device is on. Three guards hold it:
//!
//! 1. A read names the profile ([`Inner::current_profile`]); the cache never returns another
//!    profile's record.
//! 2. A profile switch first sets the profile to unknown, on disk too, and only then asks the
//!    server. While it is unknown, every `Catalogue` screen shows nothing cached, and each one
//!    shown is told to read again. So there is no moment when the new profile could read the
//!    old one's answers, even if the app stops half way.
//! 3. Every refresh notes the epoch it started in. The epoch moves on at every profile or
//!    server change, and an answer that comes back in a later epoch is thrown away: the
//!    server may have answered it for either profile. It is neither kept nor shown.

use super::{Core, Inner, RoundReport, problem_entry, store_problem};
use crate::remote;
use crate::types::*;
use core_api_client::events::{LiveEvent, ReceivedEvent};
use core_api_client::generated as api;
use core_api_client::{ApiClient, ApiError, PlainHttp, wipe_secret};
use core_diagnostics::{Level, LogEntry};
use core_store::{CacheOwner, CacheQuery, Change, ChangedItem};
use core_sync::ProfileId;
use std::sync::Arc;

/// The page size asked for. The server's most; later pages aren't cached yet.
const PAGE: u32 = 200;

/// The store's form of a query.
pub(super) fn to_cache(query: &CatalogueQuery) -> CacheQuery {
    match query {
        CatalogueQuery::Libraries => CacheQuery::Libraries,
        CatalogueQuery::LibraryItems {
            library_id,
            parent_id,
        } => CacheQuery::LibraryItems {
            library_id: library_id.clone(),
            parent_id: parent_id.clone(),
        },
        CatalogueQuery::Item { item_id } => CacheQuery::Item {
            item_id: item_id.clone(),
        },
        CatalogueQuery::Home => CacheQuery::Home,
        CatalogueQuery::Search { text } => CacheQuery::Search { text: text.clone() },
    }
}

fn from_cache(query: &CacheQuery) -> CatalogueQuery {
    match query {
        CacheQuery::Libraries => CatalogueQuery::Libraries,
        CacheQuery::LibraryItems {
            library_id,
            parent_id,
        } => CatalogueQuery::LibraryItems {
            library_id: library_id.clone(),
            parent_id: parent_id.clone(),
        },
        CacheQuery::Item { item_id } => CatalogueQuery::Item {
            item_id: item_id.clone(),
        },
        CacheQuery::Home => CatalogueQuery::Home,
        CacheQuery::Search { text } => CatalogueQuery::Search { text: text.clone() },
    }
}

/// What a server event changes in the cache, if anything.
pub(super) fn change_for(event: &ReceivedEvent) -> Option<Change> {
    Some(match &event.event {
        LiveEvent::LibraryChanged(l) => Change::LibraryChanged {
            library_id: l.library_id.clone(),
            // A change this build doesn't know counts as one to the contents: the cautious
            // side.
            contents: !matches!(
                l.change,
                api::LibraryChangeView::Created | api::LibraryChangeView::Updated
            ),
        },
        LiveEvent::ItemsChanged(i) => Change::ItemsChanged {
            library_id: i.library_id.clone(),
            items: i
                .items
                .iter()
                .map(|item| ChangedItem {
                    id: item.id.clone(),
                    parent_id: item.parent_id.clone(),
                    // As above: only `updated` is known to add nothing.
                    added: item.change != api::ItemChangeView::Updated,
                })
                .collect(),
        },
        LiveEvent::ScanProgressed(s) => match s.state {
            api::ScanStateView::Finished | api::ScanStateView::Ended => Change::ScanEnded {
                library_id: s.library_id.clone(),
            },
            api::ScanStateView::Running | api::ScanStateView::Other => return None,
        },
        LiveEvent::WatchStateChanged(_) => Change::WatchStateChanged,
        LiveEvent::Ready(_) | LiveEvent::Closing(_) | LiveEvent::Unknown { .. } => return None,
    })
}

fn fetch(client: &ApiClient<PlainHttp>, query: &CacheQuery) -> Result<String, ApiError> {
    match query {
        CacheQuery::Libraries => client.libraries_json(Some(PAGE)),
        CacheQuery::LibraryItems {
            library_id,
            parent_id,
        } => client.library_items_json(library_id, parent_id.as_deref(), Some(PAGE)),
        CacheQuery::Item { item_id } => client.item_json(item_id),
        CacheQuery::Home => client.home_json(None),
        CacheQuery::Search { text } => client.search_json(text, Some(PAGE)),
    }
}

fn catalogue_problem(e: ApiError) -> CoreError {
    CoreError::from_catalogue(
        e.error_code(),
        format!("This couldn't be brought up to date from the server. ({e})"),
    )
}

fn cache_line(now: u64, what: &str, e: &core_sync::StoreError) -> LogEntry {
    LogEntry::new(
        now,
        Level::Warn,
        "cache",
        &format!("The metadata cache couldn't {what}. ({})", e.detail),
    )
}

/// The server refused before changing anything, so the profile is still the one before.
fn refused(e: &ApiError) -> bool {
    matches!(e, ApiError::Problem { status, .. } | ApiError::Status { status } if (400..500).contains(status))
        || matches!(e, ApiError::NotSignedIn | ApiError::BadInput(_))
}

impl Inner {
    /// The profile whose answers may show now: the one the server last confirmed for the
    /// server this core uses. `None` while no server is named, or nobody knows for certain.
    pub(super) fn current_profile(&self) -> Option<String> {
        let link = self.link.as_ref()?;
        let owner = self.catalogue.owner()?;
        (owner.server_url == link.url)
            .then(|| owner.profile.clone())
            .flatten()
    }

    /// Tells every `Catalogue` screen shown so far to read again.
    pub(super) fn touch_catalogue(&mut self) {
        let shown: Vec<CatalogueQuery> = self.catalogue_shown.values().cloned().collect();
        for query in shown {
            self.touch(ScreenId::Catalogue { query });
        }
    }

    fn touch_cached(&mut self, query: &CacheQuery) {
        self.touch(ScreenId::Catalogue {
            query: from_cache(query),
        });
    }

    /// A new profile, or none, on `server_url`, kept in the store. The epoch moves on, so
    /// nothing fetched before counts, and every screen reads again.
    pub(super) fn set_profile(
        &mut self,
        server_url: &str,
        profile: Option<String>,
        now: u64,
        log: &mut Vec<LogEntry>,
    ) {
        self.catalogue_epoch += 1;
        self.catalogue_problems.clear();
        let owner = CacheOwner {
            server_url: server_url.to_owned(),
            profile,
        };
        let Inner {
            engine, catalogue, ..
        } = self;
        if let Err(e) = catalogue.set_owner(engine.store_mut(), Some(owner.clone())) {
            log.push(cache_line(now, "keep the profile", &e));
            // Never show answers under a profile the store couldn't record: forget them all.
            let _ = catalogue.clear(engine.store_mut());
            catalogue.reset();
        }
        if let Some(profile) = &owner.profile {
            // Events for it may have been missed while it wasn't on.
            if let Err(e) = catalogue.invalidate_profile(engine.store_mut(), profile) {
                log.push(cache_line(now, "mark answers stale", &e));
            }
        }
        self.touch_catalogue();
    }

    /// The server `UseServer` named. A cache filled from another server is cleared first
    /// (CORE-169's path for a server switch): its answers belong to that server's accounts.
    pub(super) fn adopt_server(&mut self, server_url: &str, now: u64, log: &mut Vec<LogEntry>) {
        let other = self
            .catalogue
            .owner()
            .is_some_and(|o| o.server_url != server_url);
        if other {
            self.clear_catalogue(now, log);
        }
    }

    /// Forgets every cached answer, for a server switch or a sign-out.
    pub(super) fn clear_catalogue(&mut self, now: u64, log: &mut Vec<LogEntry>) {
        self.catalogue_epoch += 1;
        self.catalogue_problems.clear();
        let Inner {
            engine, catalogue, ..
        } = self;
        if let Err(e) = catalogue.clear(engine.store_mut()) {
            log.push(cache_line(now, "be cleared", &e));
        }
        catalogue.reset();
        self.touch_catalogue();
    }

    /// Marks stale what a server event touched, and tells those screens.
    pub(super) fn catalogue_change(&mut self, change: &Change, now: u64, log: &mut Vec<LogEntry>) {
        let Inner {
            engine, catalogue, ..
        } = self;
        match catalogue.invalidate(engine.store_mut(), change) {
            Ok(marked) => {
                for (_, query) in marked {
                    self.touch_cached(&query);
                }
            }
            Err(e) => log.push(cache_line(now, "mark answers stale", &e)),
        }
    }

    /// The `Catalogue` screen, from the cache, for the profile on now.
    pub(super) fn catalogue_view(&mut self, query: CatalogueQuery, now: u64) -> ViewState {
        let cache_query = to_cache(&query);
        let key = cache_query.key();
        self.catalogue_shown.insert(key.clone(), query.clone());
        let problem = self.catalogue_problems.get(&key).cloned();
        let cached = match self.current_profile() {
            Some(profile) => self
                .catalogue
                .read(self.engine.store_mut(), &profile, &cache_query)
                .ok()
                .flatten(),
            None => None,
        };
        let age_secs = cached
            .as_ref()
            .map(|c| u32::try_from(now.saturating_sub(c.fetched_ms) / 1000).unwrap_or(u32::MAX));
        ViewState::Catalogue {
            query,
            stale: cached.as_ref().is_some_and(|c| c.stale),
            body_json: cached.map(|c| c.body),
            age_secs,
            problem,
        }
    }

    fn set_catalogue_problem(&mut self, query: &CatalogueQuery, problem: Option<CoreError>) {
        let key = to_cache(query).key();
        let before = match &problem {
            Some(p) => self.catalogue_problems.insert(key, p.clone()),
            None => self.catalogue_problems.remove(&key),
        };
        if before != problem {
            self.touch(ScreenId::Catalogue {
                query: query.clone(),
            });
        }
    }

    /// What a refresh brought, for `profile`. The caller has checked the epoch.
    fn catalogue_answer(
        &mut self,
        query: &CatalogueQuery,
        profile: &str,
        answer: Result<String, ApiError>,
        problem: impl Fn(ApiError) -> CoreError,
        now: u64,
        log: &mut Vec<LogEntry>,
    ) {
        let cache_query = to_cache(query);
        let Inner {
            engine, catalogue, ..
        } = self;
        let store = engine.store_mut();
        let (touched, problem) = match answer {
            Ok(body) => match catalogue.store(store, profile, &cache_query, &body, now) {
                Ok(stored) => {
                    let mut touched: Vec<CacheQuery> =
                        stored.evicted.into_iter().map(|(_, q)| q).collect();
                    if stored.changed {
                        touched.push(cache_query);
                    }
                    (touched, None)
                }
                Err(e) => {
                    log.push(cache_line(now, "keep an answer", &e));
                    (vec![], Some(store_problem(&e)))
                }
            },
            Err(e) => {
                // Outside its time windows (SRV-037), the profile sees nothing at all, cached or
                // not. A missing item or library is forgotten: it's gone, or out of reach now.
                let gone = if e.code() == Some("POLICY.OUTSIDE_TIME_WINDOW") {
                    catalogue.forget_profile(store, profile)
                } else if matches!(&e, ApiError::Problem { status: 404, .. }) {
                    let removed = catalogue.remove(store, profile, &cache_query);
                    removed.map(|was| {
                        was.then(|| (profile.to_owned(), cache_query))
                            .into_iter()
                            .collect()
                    })
                } else {
                    Ok(vec![])
                };
                let touched = gone.unwrap_or_else(|e| {
                    log.push(cache_line(now, "forget an answer", &e));
                    vec![]
                });
                (
                    touched.into_iter().map(|(_, q)| q).collect(),
                    Some(problem(e)),
                )
            }
        };
        for query in &touched {
            self.touch_cached(query);
        }
        self.set_catalogue_problem(query, problem);
    }
}

/// Why a refresh stopped before it had an answer to keep.
enum Stopped {
    /// The epoch moved on: what it would bring is thrown away, and shows nothing.
    Overtaken,
    Problem(CoreError),
}

impl Core {
    /// `Action::RefreshCatalogue`.
    pub(super) fn refresh_catalogue(&self, query: CatalogueQuery) {
        let now = self.now_ms();
        let mut lines = Vec::new();
        let started = {
            let mut inner = self.lock();
            inner
                .catalogue_shown
                .insert(to_cache(&query).key(), query.clone());
            match &inner.link {
                None => Err(remote::not_linked()),
                Some(link) => {
                    let (client, url) = (Arc::clone(&link.client), link.url.clone());
                    inner.adopt_server(&url, now, &mut lines);
                    Ok((client, url, inner.catalogue_epoch, inner.current_profile()))
                }
            }
        };
        let outcome = match started {
            Err(problem) => Err(Stopped::Problem(problem)),
            Ok((client, url, epoch, known)) => match known {
                Some(profile) => Ok((client, profile, epoch)),
                None => self
                    .learn_profile(&client, &url, epoch)
                    .map(|(profile, epoch)| (client, profile, epoch)),
            },
        };
        let (client, profile, epoch) = match outcome {
            Ok(ready) => ready,
            Err(Stopped::Overtaken) => return self.write_log(lines),
            Err(Stopped::Problem(problem)) => {
                let problem = self.scrubbed(problem);
                self.lock().set_catalogue_problem(&query, Some(problem));
                return self.write_log(lines);
            }
        };
        let answer = fetch(&client, &to_cache(&query));
        let now = self.now_ms();
        let mut inner = self.lock();
        // Guard 3: the profile, or the server, changed while the answer was on its way. The
        // server may have answered for either profile, so it's kept for neither.
        if inner.catalogue_epoch != epoch || inner.current_profile().as_deref() != Some(&profile) {
            drop(inner);
            lines.push(LogEntry::new(
                now,
                Level::Info,
                "cache",
                "A catalogue answer arrived after the profile changed, so it was thrown away.",
            ));
            return self.write_log(lines);
        }
        let secrets = self.secrets().clone();
        inner.catalogue_answer(
            &query,
            &profile,
            answer,
            |e| {
                let CoreError::Failed {
                    code,
                    severity,
                    retryable,
                    user_text,
                    fix,
                } = catalogue_problem(e);
                CoreError::Failed {
                    code,
                    severity,
                    retryable,
                    user_text: super::blank(&user_text, &secrets),
                    fix,
                }
            },
            now,
            &mut lines,
        );
        drop(inner);
        self.write_log(lines);
    }

    /// Asks the server which profile this device is on, and keeps it, unless the epoch moved
    /// on meanwhile.
    fn learn_profile(
        &self,
        client: &ApiClient<PlainHttp>,
        url: &str,
        epoch: u64,
    ) -> Result<(String, u64), Stopped> {
        let session = client
            .session()
            .map_err(|e| Stopped::Problem(catalogue_problem(e)))?;
        let now = self.now_ms();
        let mut lines = Vec::new();
        let mut inner = self.lock();
        if inner.catalogue_epoch != epoch {
            return Err(Stopped::Overtaken);
        }
        inner.set_profile(url, Some(session.profile.id.clone()), now, &mut lines);
        let epoch = inner.catalogue_epoch;
        drop(inner);
        self.write_log(lines);
        Ok((session.profile.id, epoch))
    }

    /// `Action::SwitchProfile`. For the cache, the steps are in the module docs: unknown
    /// first, then the server, then the new profile. Sync moves with it (sync rules, section
    /// 19), with no sync round running meanwhile:
    ///
    /// 1. Playback stops, saving where it got to, under the profile it was watched on.
    /// 2. If anything is unsent, one round sends it while the server is still on this
    ///    profile. A failure doesn't stop the switch: step 4 keeps what didn't go.
    /// 3. Changes made before this device first synced name no server profile yet, and the
    ///    first round would count them for whichever profile is on. If some are still
    ///    unsent, the switch is refused and nothing changes.
    /// 4. When the server confirms the new profile, sync moves to it: what is unsent is set
    ///    aside under the profile before, and the new profile's own set-aside changes come
    ///    back. A refused switch leaves sync as it was. Any other failure may or may not have
    ///    reached the server, so the next round asks it first.
    pub(super) fn switch_profile(&self, profile_id: String, pin: Option<String>) {
        if let Some(pin) = &pin {
            self.keep_secret(pin);
        }
        let _one_switch = self
            .profile_switch
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let _no_round = self
            .sync_round
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Err(problem) = self.send_before_switch() {
            if let Some(pin) = pin {
                wipe_secret(pin);
            }
            return self.show_problem(problem);
        }
        let now = self.now_ms();
        let mut lines = Vec::new();
        let started = {
            let mut inner = self.lock();
            match &inner.link {
                None => None,
                Some(link) => {
                    let (client, url) = (Arc::clone(&link.client), link.url.clone());
                    inner.adopt_server(&url, now, &mut lines);
                    let before = inner.current_profile();
                    // Guard 2: unknown before anything goes to the server.
                    inner.set_profile(&url, None, now, &mut lines);
                    Some((client, url, before, inner.catalogue_epoch))
                }
            }
        };
        self.write_log(lines);
        let Some((client, url, before, epoch)) = started else {
            if let Some(pin) = pin {
                wipe_secret(pin);
            }
            return self.show_problem(remote::not_linked());
        };
        let answer = client.switch_profile(&profile_id, pin.as_deref());
        if let Some(pin) = pin {
            wipe_secret(pin);
        }
        let now = self.now_ms();
        let mut lines = Vec::new();
        let mut inner = self.lock();
        if inner.catalogue_epoch != epoch {
            // Signed out, or another server, meanwhile: nothing to put back.
            return;
        }
        let problem = match answer {
            Ok(session) => {
                inner.set_profile(&url, Some(session.profile.id), now, &mut lines);
                // Sync moves only once it has bound to this server's numbers; until then
                // its next round binds to whichever profile is on.
                let bound = inner.bound_to.as_deref() == Some(url.as_str());
                let moved = match u64::try_from(session.profile.sync_id) {
                    Ok(to) if bound => inner.move_sync_to(ProfileId(to)).map_err(|e| {
                        // The server moved and sync couldn't: the next round tries again.
                        inner.sync_profile_unsure = true;
                        store_problem(&e)
                    }),
                    Ok(_) => Ok(()),
                    Err(_) => {
                        inner.sync_profile_unsure = true;
                        Ok(())
                    }
                };
                moved.err()
            }
            Err(e) => {
                // Refused: the server didn't move it, so the profile before still holds. Any
                // other failure may or may not have reached the server, so it stays unknown
                // until a refresh asks the server, and sync asks before its next round.
                if refused(&e) {
                    inner.set_profile(&url, before, now, &mut lines);
                } else {
                    inner.sync_profile_unsure = true;
                }
                Some(CoreError::from_catalogue(
                    e.error_code(),
                    format!("The profile couldn't be changed. ({e})"),
                ))
            }
        };
        drop(inner);
        self.write_log(lines);
        if let Some(problem) = problem {
            self.show_problem(problem);
        }
    }

    /// Steps 1 to 3 of [`Core::switch_profile`]: playback stops, what is unsent goes if it
    /// can, and changes made before the first sync must have gone. The caller holds the sync
    /// round's lock.
    fn send_before_switch(&self) -> Result<(), CoreError> {
        let now = self.now_ms();
        let mut lines = Vec::new();
        let unsent = {
            let mut inner = self.lock();
            inner.end_session(now, &mut lines);
            match inner.link {
                Some(_) => inner.engine.queue_status().map_or(0, |s| s.len),
                None => 0,
            }
        };
        let mut why = None;
        if unsent > 0 {
            let mut report = RoundReport::default();
            why = self.sync_round(&mut report).err();
            let mut inner = self.lock();
            for item in std::mem::take(&mut report.items) {
                inner.touch(ScreenId::PlayState { item });
            }
            inner.touch(ScreenId::SyncStatus);
        }
        let (left, bound) = {
            let inner = self.lock();
            let left = inner.engine.queue_status().map_or(0, |s| s.len);
            let bound = match &inner.link {
                Some(link) => inner.bound_to.as_deref() == Some(link.url.as_str()),
                None => true,
            };
            (left, bound)
        };
        if let Some(why) = &why {
            let note = format!(
                "{left} changes couldn't be sent before the profile changed; they're kept for \
                 when this profile is on again."
            );
            lines.push(problem_entry(why, now));
            lines.push(LogEntry::new(now, Level::Warn, "sync", &note));
        }
        self.write_log(lines);
        if left > 0 && !bound {
            return Err(unsent_before_first_sync(left, why.as_ref()));
        }
        Ok(())
    }
}

/// Changes made before this device first synced, still unsent, stop a profile switch: they
/// name no server profile yet, so they'd be counted for the new one (sync rules, section 19).
fn unsent_before_first_sync(count: usize, why: Option<&CoreError>) -> CoreError {
    let what = if count == 1 {
        "1 change made on this device hasn't".to_owned()
    } else {
        format!("{count} changes made on this device haven't")
    };
    let why = why.map_or(String::new(), |CoreError::Failed { user_text, .. }| {
        format!(" ({user_text})")
    });
    CoreError::from_catalogue(
        core_errors::ErrorCode::UnsentChanges,
        format!(
            "{what} reached the server yet, so the profile wasn't changed: they'd count for \
             the wrong profile. Try again when the server can be reached.{why}"
        ),
    )
}
