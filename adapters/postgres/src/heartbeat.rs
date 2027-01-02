// SPDX-License-Identifier: AGPL-3.0-or-later
//! The regular comparison between the database and the witness store.
//!
//! Each beat leaves the same time in both. A database that no longer knows the
//! last beat was set back, and the store closes. This covers all households and
//! all records, but only back to the last beat: a shorter step back is found by
//! the witness of a parenting plan or not at all.
use crate::witness_store::{Floor, StoreError, WitnessStore};
use crate::{ConnectError, Credential, LocalEndpoint, ParentingConnection};
use goreecloud_family_core::storage_bridge::PortFailure;
use postgres::Row;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(10);
const HEARTBEAT: &str =
    "SELECT left(verdict,16),beat_epoch,beat_micros FROM family.heartbeat($1::bigint,$2::bigint)";

/// What the database said about itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Beat {
    Sound,
    /// The database no longer knows what the store remembers. The store is
    /// closed now and stays closed until an operator starts a new epoch.
    RolledBack,
    /// A restored, copied or promoted database. It refuses everything by itself
    /// until an operator starts a new epoch.
    NewLineage,
    /// The server clock is behind the last beat. The database refuses what
    /// depends on it until the clock has caught up.
    ClockBehind,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BeatError {
    Connect(ConnectError),
    /// No usable answer. This is an outage and not a sign of a rollback.
    NoAnswer,
    Store(StoreError),
}
impl From<StoreError> for BeatError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}
impl From<PortFailure> for BeatError {
    fn from(_: PortFailure) -> Self {
        Self::NoAnswer
    }
}

/// A connection of the heartbeat login, which may do nothing else.
pub struct ClockConnection(ParentingConnection);
impl ClockConnection {
    pub fn open(
        endpoint: &LocalEndpoint,
        credential: &Credential,
        deadline: Instant,
    ) -> Result<Self, ConnectError> {
        ParentingConnection::open(endpoint, credential, deadline).map(Self)
    }
    /// One comparison. The store learns of a sound beat only after the database
    /// has committed it, so a crash in between cannot raise a false alarm.
    pub fn beat(&mut self, store: &WitnessStore) -> Result<Beat, BeatError> {
        if store.is_closed()? {
            return Err(StoreError::Closed.into());
        }
        let known = store.floor()?;
        let (verdict, epoch, micros) = self
            .0
            .run(
                HEARTBEAT,
                vec![
                    crate::number(known.epoch())?,
                    crate::number(known.micros())?,
                ],
                read,
            )?
            .ok_or(BeatError::NoAnswer)?;
        match verdict.as_deref() {
            Some("sound") => {
                let seen = decode(epoch, micros)
                    .filter(|s| s.epoch() >= known.epoch() && s.micros() >= known.micros())
                    .ok_or(BeatError::NoAnswer)?;
                store.beaten(seen)?;
                Ok(Beat::Sound)
            }
            Some("rolled_back") => {
                store.close()?;
                Ok(Beat::RolledBack)
            }
            Some("lineage") => Ok(Beat::NewLineage),
            Some("clock") => Ok(Beat::ClockBehind),
            _ => Err(BeatError::NoAnswer),
        }
    }
}
type Answer = (Option<String>, Option<i64>, Option<i64>);
fn read(row: &Row) -> Result<Answer, postgres::Error> {
    Ok((row.try_get(0)?, row.try_get(1)?, row.try_get(2)?))
}
fn decode(epoch: Option<i64>, micros: Option<i64>) -> Option<Floor> {
    Floor::new(epoch?.try_into().ok()?, micros?.try_into().ok()?)
}

/// The latest result, and when the last sound beat was.
#[derive(Clone, Copy, Debug)]
pub struct Pulse {
    pub latest: Result<Beat, BeatError>,
    pub last_sound: Option<Instant>,
}
/// Beats at once and then at a fixed interval, with a new connection each time.
/// It stops when it is dropped. An outage never stops it and never closes the
/// store: the service decides how long it goes on without a sound beat.
pub struct Pacemaker {
    stop: Option<SyncSender<()>>,
    thread: Option<JoinHandle<()>>,
    pulse: Arc<Mutex<Option<Pulse>>>,
}
impl Pacemaker {
    /// The interval is the longest step back that may stay unnoticed for
    /// records. It has to be between one second and one hour.
    pub fn start(
        endpoint: LocalEndpoint,
        credential: Credential,
        store: Arc<WitnessStore>,
        every: Duration,
    ) -> Result<Self, StoreError> {
        if !(Duration::from_secs(1)..=Duration::from_secs(3600)).contains(&every) {
            return Err(StoreError::InvalidRequest);
        }
        let pulse = Arc::new(Mutex::new(None));
        let (stop, stopped) = mpsc::sync_channel(1);
        let shared = Arc::clone(&pulse);
        let thread = thread::Builder::new()
            .name("family-heartbeat".into())
            .spawn(move || {
                let mut last_sound = None;
                loop {
                    let latest =
                        ClockConnection::open(&endpoint, &credential, Instant::now() + PATIENCE)
                            .map_err(BeatError::Connect)
                            .and_then(|mut c| c.beat(&store));
                    if latest == Ok(Beat::Sound) {
                        last_sound = Some(Instant::now());
                    }
                    *shared.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(Pulse { latest, last_sound });
                    if stopped.recv_timeout(every) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .map_err(|_| StoreError::Broken)?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
            pulse,
        })
    }
    /// Nothing until the first beat has ended.
    pub fn pulse(&self) -> Option<Pulse> {
        *self.pulse.lock().unwrap_or_else(|e| e.into_inner())
    }
}
impl Drop for Pacemaker {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
