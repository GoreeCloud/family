// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remembers outside the database how far its authority state had come.
//!
//! A database that is set back to an older disk state gives withdrawn access
//! back and cannot notice it. This store can, as long as it is not part of the
//! same disk, snapshot or backup. It holds random identifiers and counters, no
//! names and no family data. The file is protected by its folder's permissions;
//! the checksum finds damage, not tampering.
use goreecloud_family_core::parenting_plan::{PlanRevision, PlanScope, ProposalRef, Resolution};
use goreecloud_family_core::parenting_schedule::ScheduleException;
use goreecloud_family_core::parenting_storage::{
    AuthorityStamp, AuthorityWitness, Calendar, CalendarQuery, ParentingPort, StorageError,
    TerminalReceipt, ValidatedParenting, MAX_STAMP,
};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read, Write as _};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Most plans one store accepts. It is rewritten as a whole on every change.
pub const MAX_PLANS: usize = 4096;
const MAX_BYTES: u64 = 1 << 20;
const HEADER: &str = "goreecloud-family-witness 1";
const FILE: &str = "witness";
const NEXT: &str = "witness.next";
const LOCK: &str = "witness.lock";

/// The least that a sound database must have reached: its epoch, and the time
/// of its last heartbeat in microseconds since 1970. After a restore, these are
/// the two values that `family.begin_epoch` asks for.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Floor {
    epoch: u64,
    micros: u64,
}
impl Floor {
    pub fn new(epoch: u64, micros: u64) -> Option<Self> {
        ((1..=MAX_STAMP).contains(&epoch) && micros <= MAX_STAMP).then_some(Self { epoch, micros })
    }
    pub fn epoch(self) -> u64 {
        self.epoch
    }
    pub fn micros(self) -> u64 {
        self.micros
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StoreError {
    /// The folder is missing, a link, someone else's, or open to other users.
    UnsafeFolder,
    /// No stored witness. If there used to be one, start a new epoch.
    Missing,
    AlreadyExists,
    /// Another process, or another part of this one, holds the store.
    InUse,
    /// The file is not exactly what this store writes.
    Damaged,
    /// Writing failed. Nothing is trusted until the store is opened again.
    Broken,
    /// No sound heartbeat since the store was opened.
    NotConfirmed,
    /// A rollback was found. Only a new epoch opens the store again.
    Closed,
    UnknownPlan,
    InvalidRequest,
    Full,
}

#[derive(Clone, Debug, Eq, PartialEq)]
struct State {
    closed: bool,
    floor: Floor,
    plans: BTreeMap<[u128; 3], AuthorityStamp>,
}
impl State {
    fn render(&self) -> String {
        let mut s = format!(
            "{HEADER}\nstate {}\nfloor {} {}\n",
            if self.closed { "closed" } else { "open" },
            self.floor.epoch,
            self.floor.micros
        );
        for ([household, child, plan], stamp) in &self.plans {
            let _ = writeln!(
                s,
                "plan {household:032x} {child:032x} {plan:032x} {} {}",
                stamp.epoch(),
                stamp.version()
            );
        }
        let sum = crc32(s.as_bytes());
        let _ = writeln!(s, "check {sum:08x}");
        s
    }
    /// Accepts only what `render` would write, byte for byte.
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines().skip(1);
        let closed = lines.next()? == "state closed";
        let mut floor = lines.next()?.strip_prefix("floor ")?.split(' ');
        let floor = Floor::new(floor.next()?.parse().ok()?, floor.next()?.parse().ok()?)?;
        let mut plans = BTreeMap::new();
        for line in lines {
            let Some(rest) = line.strip_prefix("plan ") else {
                break;
            };
            let mut w = rest.split(' ');
            let mut id = || u128::from_str_radix(w.next()?, 16).ok().filter(|v| *v != 0);
            let key = [id()?, id()?, id()?];
            let stamp = AuthorityStamp::new(w.next()?.parse().ok()?, w.next()?.parse().ok()?)?;
            plans.insert(key, stamp);
        }
        let state = Self {
            closed,
            floor,
            plans,
        };
        (state.plans.len() <= MAX_PLANS && state.render() == text).then_some(state)
    }
}
/// CRC-32 as used by zip files. It recognizes damage and is not a signature.
fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0, |crc: u32, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

struct Inner {
    state: State,
    confirmed: bool,
    broken: bool,
}
/// One store belongs to one database and is held by one process at a time.
pub struct WitnessStore {
    folder: PathBuf,
    inner: Mutex<Inner>,
    // Held, not read: the system releases the lock when the process ends.
    _lock: File,
}
impl WitnessStore {
    /// For a new database, or after a lost store together with a new epoch.
    /// Never overwrites an existing store.
    pub fn create(folder: &Path, floor: Floor) -> Result<Self, StoreError> {
        let lock = hold(folder)?;
        if fs::symlink_metadata(folder.join(FILE)).is_ok() {
            return Err(StoreError::AlreadyExists);
        }
        let state = State {
            closed: false,
            floor,
            plans: BTreeMap::new(),
        };
        write(folder, &state).map_err(|_| StoreError::Broken)?;
        Ok(Self::with(folder, lock, state))
    }
    pub fn open(folder: &Path) -> Result<Self, StoreError> {
        let lock = hold(folder)?;
        let path = folder.join(FILE);
        let meta = fs::symlink_metadata(&path).map_err(|_| StoreError::Missing)?;
        if !meta.is_file() || meta.len() > MAX_BYTES {
            return Err(StoreError::Damaged);
        }
        let mut text = String::new();
        File::open(&path)
            .and_then(|f| f.take(MAX_BYTES).read_to_string(&mut text))
            .map_err(|_| StoreError::Damaged)?;
        let state = State::parse(&text).ok_or(StoreError::Damaged)?;
        Ok(Self::with(folder, lock, state))
    }
    fn with(folder: &Path, lock: File, state: State) -> Self {
        Self {
            folder: folder.to_path_buf(),
            inner: Mutex::new(Inner {
                state,
                confirmed: false,
                broken: false,
            }),
            _lock: lock,
        }
    }
    /// A panic elsewhere cannot leave a half-made state: changes are swapped in
    /// whole, after they are on disk.
    fn inner(&self) -> Result<MutexGuard<'_, Inner>, StoreError> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if inner.broken {
            return Err(StoreError::Broken);
        }
        Ok(inner)
    }
    fn save(&self, inner: &mut Inner, state: State) -> Result<(), StoreError> {
        if state != inner.state {
            if write(&self.folder, &state).is_err() {
                inner.broken = true;
                return Err(StoreError::Broken);
            }
            inner.state = state;
        }
        Ok(())
    }
    pub fn floor(&self) -> Result<Floor, StoreError> {
        Ok(self.inner()?.state.floor)
    }
    pub fn is_closed(&self) -> Result<bool, StoreError> {
        Ok(self.inner()?.state.closed)
    }
    /// Starts remembering a plan. Only for a plan that was just created: for an
    /// older one, changes before this moment are not covered.
    pub fn enroll(&self, scope: PlanScope) -> Result<(), StoreError> {
        let key = key(scope);
        if key.contains(&0) {
            return Err(StoreError::InvalidRequest);
        }
        let mut inner = self.inner()?;
        if inner.state.closed {
            return Err(StoreError::Closed);
        }
        if inner.state.plans.contains_key(&key) {
            return Err(StoreError::AlreadyExists);
        }
        if inner.state.plans.len() >= MAX_PLANS {
            return Err(StoreError::Full);
        }
        let mut next = inner.state.clone();
        let first = AuthorityStamp::new(next.floor.epoch, 1).ok_or(StoreError::InvalidRequest)?;
        next.plans.insert(key, first);
        self.save(&mut inner, next)
    }
    /// What the database must at least have reached. Take it before asking: an
    /// answer may be older than what someone else learns in the meantime.
    pub fn witness(&self, scope: PlanScope) -> Result<AuthorityWitness, StoreError> {
        let inner = self.inner()?;
        if inner.state.closed {
            return Err(StoreError::Closed);
        }
        if !inner.confirmed {
            return Err(StoreError::NotConfirmed);
        }
        let known = *inner
            .state
            .plans
            .get(&key(scope))
            .ok_or(StoreError::UnknownPlan)?;
        // A new epoch counts for every plan, also for those not read since.
        let least =
            AuthorityStamp::new(inner.state.floor.epoch, 1).ok_or(StoreError::InvalidRequest)?;
        Ok(AuthorityWitness::resume(scope, known.max(least)))
    }
    /// Stores what an accepted answer showed. An older value changes nothing.
    pub fn remember(&self, scope: PlanScope, seen: AuthorityStamp) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        if inner.state.closed {
            return Err(StoreError::Closed);
        }
        let known = *inner
            .state
            .plans
            .get(&key(scope))
            .ok_or(StoreError::UnknownPlan)?;
        if seen <= known {
            return Ok(());
        }
        let mut next = inner.state.clone();
        next.plans.insert(key(scope), seen);
        next.floor.epoch = next.floor.epoch.max(seen.epoch());
        self.save(&mut inner, next)
    }
    pub(crate) fn beaten(&self, seen: Floor) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        if inner.state.closed {
            return Err(StoreError::Closed);
        }
        let mut next = inner.state.clone();
        next.floor.epoch = next.floor.epoch.max(seen.epoch);
        next.floor.micros = next.floor.micros.max(seen.micros);
        self.save(&mut inner, next)?;
        inner.confirmed = true;
        Ok(())
    }
    /// Refuses everything from now on, also after a restart.
    pub fn close(&self) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        let mut next = inner.state.clone();
        next.closed = true;
        self.save(&mut inner, next)
    }
    /// For the trusted operator, after `family.begin_epoch` returned this epoch
    /// and the grants were compared with their authoritative source. The time
    /// may be lower than before, because a wrong clock may be the reason for the
    /// new epoch. A sound heartbeat is needed before anything is answered.
    pub fn reopen(&self, started: Floor) -> Result<(), StoreError> {
        let mut inner = self.inner()?;
        if started.epoch <= inner.state.floor.epoch {
            return Err(StoreError::InvalidRequest);
        }
        let mut next = inner.state.clone();
        next.closed = false;
        next.floor = started;
        inner.confirmed = false;
        self.save(&mut inner, next)
    }
}
fn key(s: PlanScope) -> [u128; 3] {
    [s.household, s.child, s.plan]
}
/// Checks that only this user can enter the folder, and takes its lock.
fn hold(folder: &Path) -> Result<File, StoreError> {
    let unsafe_folder = |_| StoreError::UnsafeFolder;
    let meta = fs::symlink_metadata(folder).map_err(unsafe_folder)?;
    if !folder.is_absolute() || !meta.is_dir() || meta.mode() & 0o077 != 0 {
        return Err(StoreError::UnsafeFolder);
    }
    let path = folder.join(LOCK);
    if fs::symlink_metadata(&path).is_ok_and(|m| !m.is_file()) {
        return Err(StoreError::UnsafeFolder);
    }
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .open(&path)
        .map_err(unsafe_folder)?;
    // The lock file belongs to whoever made it, so its owner is this user.
    if lock.metadata().map_err(unsafe_folder)?.uid() != meta.uid() {
        return Err(StoreError::UnsafeFolder);
    }
    lock.try_lock().map_err(|e| match e {
        TryLockError::WouldBlock => StoreError::InUse,
        TryLockError::Error(_) => StoreError::UnsafeFolder,
    })?;
    Ok(lock)
}
/// The old file stays complete until the new one is complete on disk.
fn write(folder: &Path, state: &State) -> std::io::Result<()> {
    let next = folder.join(NEXT);
    match fs::remove_file(&next) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)?;
    file.write_all(state.render().as_bytes())?;
    file.sync_all()?;
    fs::rename(&next, folder.join(FILE))?;
    File::open(folder)?.sync_all()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WitnessedError {
    Storage(StorageError),
    Store(StoreError),
}
impl From<StorageError> for WitnessedError {
    fn from(e: StorageError) -> Self {
        Self::Storage(e)
    }
}
impl From<StoreError> for WitnessedError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}
/// Parenting storage whose answers are released only after the store remembers
/// them. What nobody was told may be forgotten; what somebody was told may not.
pub struct WitnessedParenting<'a, P> {
    port: &'a mut P,
    store: &'a WitnessStore,
}
impl<'a, P: ParentingPort> WitnessedParenting<'a, P> {
    pub fn new(port: &'a mut P, store: &'a WitnessStore) -> Self {
        Self { port, store }
    }
    fn through<T>(
        &mut self,
        scope: PlanScope,
        changes: bool,
        ask: impl FnOnce(&mut ValidatedParenting<'_, P>) -> Result<T, StorageError>,
    ) -> Result<T, WitnessedError> {
        let mut witness = self.store.witness(scope)?;
        let answer = ask(&mut ValidatedParenting::new(self.port, &mut witness));
        match answer {
            Ok(value) => {
                let seen = witness.highest().ok_or(StorageError::InvalidResponse)?;
                match self.store.remember(scope, seen) {
                    Ok(()) => Ok(value),
                    // The change is made but not remembered. Claiming success
                    // would promise something that a rollback could undo unseen.
                    Err(_) if changes => Err(StorageError::UncertainWrite.into()),
                    Err(e) => Err(e.into()),
                }
            }
            Err(StorageError::AuthorityRolledBack) => {
                // If this cannot be written, the store is broken and refuses too.
                let _ = self.store.close();
                Err(StorageError::AuthorityRolledBack.into())
            }
            Err(e) => Err(e.into()),
        }
    }
    pub fn calendar(&mut self, query: CalendarQuery) -> Result<Calendar, WitnessedError> {
        self.through(query.scope, false, |p| p.calendar(query))
    }
    pub fn receipt(&mut self, reference: ProposalRef) -> Result<TerminalReceipt, WitnessedError> {
        self.through(reference.base.scope, false, |p| p.receipt(reference))
    }
    pub fn propose(
        &mut self,
        base: PlanRevision,
        exception: ScheduleException,
    ) -> Result<ProposalRef, WitnessedError> {
        self.through(base.scope, true, |p| p.propose(base, exception))
    }
    pub fn resolve(
        &mut self,
        reference: ProposalRef,
        decision: Resolution,
    ) -> Result<PlanRevision, WitnessedError> {
        self.through(reference.base.scope, true, |p| {
            p.resolve(reference, decision)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use goreecloud_family_core::parenting_schedule::{CareSlot, CivilDay};
    use goreecloud_family_core::parenting_storage::{DecodedCalendar, DecodedReceipt};
    use goreecloud_family_core::storage_bridge::PortFailure;
    use std::os::unix::fs::{symlink, PermissionsExt};

    const S: PlanScope = PlanScope {
        household: 1,
        child: 2,
        plan: 3,
    };
    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("fws-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir(&d).unwrap();
        fs::set_permissions(&d, fs::Permissions::from_mode(0o700)).unwrap();
        d
    }
    fn floor(epoch: u64, micros: u64) -> Floor {
        Floor::new(epoch, micros).unwrap()
    }
    fn stamp(epoch: u64, version: u64) -> AuthorityStamp {
        AuthorityStamp::new(epoch, version).unwrap()
    }
    fn ready(name: &str) -> (PathBuf, WitnessStore) {
        let d = folder(name);
        let s = WitnessStore::create(&d, floor(3, 10)).unwrap();
        s.enroll(S).unwrap();
        s.beaten(floor(3, 20)).unwrap();
        (d, s)
    }
    fn known(s: &WitnessStore) -> Option<AuthorityStamp> {
        s.witness(S).unwrap().highest()
    }

    #[test]
    fn checksum_is_the_common_one() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }
    #[test]
    fn everything_survives_a_restart() {
        let (d, s) = ready("restart");
        s.remember(S, stamp(3, 9)).unwrap();
        drop(s);
        let s = WitnessStore::open(&d).unwrap();
        assert_eq!(s.floor(), Ok(floor(3, 20)));
        assert_eq!(s.witness(S), Err(StoreError::NotConfirmed));
        s.beaten(floor(3, 21)).unwrap();
        assert_eq!(known(&s), Some(stamp(3, 9)));
        assert_eq!(s.enroll(S), Err(StoreError::AlreadyExists));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn nothing_ever_goes_down() {
        let (d, s) = ready("monotone");
        s.remember(S, stamp(3, 9)).unwrap();
        s.remember(S, stamp(3, 4)).unwrap();
        s.beaten(floor(2, 5)).unwrap();
        assert_eq!(
            (known(&s), s.floor()),
            (Some(stamp(3, 9)), Ok(floor(3, 20)))
        );
        // A new epoch counts for a plan that nobody has read since.
        s.beaten(floor(4, 30)).unwrap();
        assert_eq!(known(&s), Some(stamp(4, 1)));
        s.remember(S, stamp(5, 2)).unwrap();
        assert_eq!(s.floor(), Ok(floor(5, 30)));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn closed_stays_closed_until_a_higher_epoch() {
        let (d, s) = ready("closed");
        s.close().unwrap();
        drop(s);
        let s = WitnessStore::open(&d).unwrap();
        for r in [
            s.beaten(floor(9, 99)),
            s.remember(S, stamp(9, 9)),
            s.enroll(PlanScope { plan: 4, ..S }),
            s.witness(S).map(|_| ()),
        ] {
            assert_eq!(r, Err(StoreError::Closed));
        }
        assert_eq!(s.reopen(floor(3, 99)), Err(StoreError::InvalidRequest));
        s.reopen(floor(4, 5)).unwrap();
        assert_eq!(s.witness(S), Err(StoreError::NotConfirmed));
        s.beaten(floor(4, 6)).unwrap();
        assert_eq!(known(&s), Some(stamp(4, 1)));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_lost_or_second_store_is_not_made_up() {
        let d = folder("lost");
        assert_eq!(WitnessStore::open(&d).err(), Some(StoreError::Missing));
        let s = WitnessStore::create(&d, floor(1, 0)).unwrap();
        assert_eq!(WitnessStore::open(&d).err(), Some(StoreError::InUse));
        s.beaten(floor(1, 1)).unwrap();
        assert_eq!(s.witness(S), Err(StoreError::UnknownPlan));
        assert_eq!(s.remember(S, stamp(1, 1)), Err(StoreError::UnknownPlan));
        assert_eq!(
            s.enroll(PlanScope { child: 0, ..S }),
            Err(StoreError::InvalidRequest)
        );
        drop(s);
        assert_eq!(
            WitnessStore::create(&d, floor(1, 0)).err(),
            Some(StoreError::AlreadyExists)
        );
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_a_private_folder_will_do() {
        let d = folder("private");
        let open = |p: &Path| WitnessStore::create(p, floor(1, 0)).err();
        for mode in [0o750, 0o701, 0o770] {
            fs::set_permissions(&d, fs::Permissions::from_mode(mode)).unwrap();
            assert_eq!(open(&d), Some(StoreError::UnsafeFolder));
        }
        fs::set_permissions(&d, fs::Permissions::from_mode(0o700)).unwrap();
        let link = d.join("link");
        symlink(&d, &link).unwrap();
        assert_eq!(open(&link), Some(StoreError::UnsafeFolder));
        assert_eq!(open(&d.join("absent")), Some(StoreError::UnsafeFolder));
        assert_eq!(open(Path::new(".")), Some(StoreError::UnsafeFolder));
        symlink("/dev/null", d.join(LOCK)).unwrap();
        assert_eq!(open(&d), Some(StoreError::UnsafeFolder));
        fs::remove_file(d.join(LOCK)).unwrap();
        let s = WitnessStore::create(&d, floor(1, 0)).unwrap();
        for f in [FILE, LOCK] {
            assert_eq!(fs::metadata(d.join(f)).unwrap().mode() & 0o777, 0o600);
        }
        drop(s);
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn any_damage_is_refused() {
        let (d, s) = ready("damage");
        s.remember(S, stamp(3, 9)).unwrap();
        drop(s);
        let path = d.join(FILE);
        let good = fs::read(&path).unwrap();
        let refused = |bytes: &[u8]| {
            fs::write(&path, bytes).unwrap();
            WitnessStore::open(&d).err() == Some(StoreError::Damaged)
        };
        for n in 0..good.len() {
            assert!(refused(&good[..n]), "cut at {n}");
            let mut bad = good.clone();
            bad[n] ^= 1;
            assert!(refused(&bad), "changed at {n}");
        }
        assert!(refused(&[&good[..], b"\n"].concat()));
        assert!(refused(&vec![b'x'; MAX_BYTES as usize + 1]));
        // A correct checksum does not excuse another spelling or a double line.
        let text = String::from_utf8(good.clone()).unwrap();
        let body = &text[..text.rfind("check ").unwrap()];
        let plan = body.lines().last().unwrap();
        for wrong in [
            body.replace("floor 3", "floor 03"),
            body.replace("floor 3", "floor +3"),
            body.replace("state open", "state maybe"),
            format!("{body}{plan}\n"),
        ] {
            let sum = crc32(wrong.as_bytes());
            assert!(refused(format!("{wrong}check {sum:08x}\n").as_bytes()));
        }
        assert!(!refused(&good));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_crash_while_writing_leaves_the_old_store() {
        let (d, s) = ready("crash");
        drop(s);
        fs::write(d.join(NEXT), "half a fi").unwrap();
        let s = WitnessStore::open(&d).unwrap();
        s.beaten(floor(3, 40)).unwrap();
        drop(s);
        assert_eq!(WitnessStore::open(&d).unwrap().floor(), Ok(floor(3, 40)));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_full_store_still_opens() {
        let d = folder("full");
        let s = WitnessStore::create(&d, floor(MAX_STAMP, MAX_STAMP)).unwrap();
        {
            let mut inner = s.inner().unwrap();
            let mut next = inner.state.clone();
            for n in 0..MAX_PLANS as u128 {
                next.plans.insert(
                    [u128::MAX, u128::MAX, u128::MAX - n],
                    stamp(MAX_STAMP, MAX_STAMP),
                );
            }
            s.save(&mut inner, next).unwrap();
        }
        assert_eq!(s.enroll(S), Err(StoreError::Full));
        drop(s);
        assert!(WitnessStore::open(&d).is_ok());
        fs::remove_dir_all(d).unwrap();
    }

    /// Answers with one stamp, and lets something happen while it is asked.
    struct Port<'a> {
        stamp: (i64, i64),
        meanwhile: &'a dyn Fn(),
        changed: bool,
    }
    impl ParentingPort for Port<'_> {
        fn calendar(&mut self, q: CalendarQuery) -> Result<Option<DecodedCalendar>, PortFailure> {
            (self.meanwhile)();
            Ok(Some(DecodedCalendar {
                scope: q.scope,
                epoch: self.stamp.0,
                authority_version: self.stamp.1,
                revision: 1,
                days: vec![goreecloud_family_core::parenting_storage::DecodedDay {
                    day: q.first.ymd(),
                    slot: "A".into(),
                    exception: false,
                    assignment_changed: false,
                }],
                requests: vec![],
            }))
        }
        fn receipt(&mut self, _: ProposalRef) -> Result<Option<DecodedReceipt>, PortFailure> {
            Err(PortFailure)
        }
        fn propose(
            &mut self,
            _: PlanRevision,
            _: ScheduleException,
            _: AuthorityStamp,
        ) -> Result<Option<i64>, PortFailure> {
            self.changed = true;
            (self.meanwhile)();
            Ok(Some(1))
        }
        fn resolve(
            &mut self,
            _: ProposalRef,
            _: Resolution,
            _: AuthorityStamp,
        ) -> Result<Option<i64>, PortFailure> {
            Err(PortFailure)
        }
    }
    fn today() -> CalendarQuery {
        let day = CivilDay::from_ymd(2027, 1, 2).unwrap();
        CalendarQuery {
            scope: S,
            first: day,
            last: day,
        }
    }
    fn ask(p: &mut Port<'_>, s: &WitnessStore) -> Result<Calendar, WitnessedError> {
        WitnessedParenting::new(p, s).calendar(today())
    }
    fn propose(p: &mut Port<'_>, s: &WitnessStore) -> Result<ProposalRef, WitnessedError> {
        let day = today().first;
        WitnessedParenting::new(p, s).propose(
            PlanRevision {
                scope: S,
                revision: 1,
            },
            ScheduleException {
                first: day,
                last: day,
                slot: CareSlot::B,
            },
        )
    }

    #[test]
    fn answers_are_stored_before_they_are_released() {
        let (d, s) = ready("released");
        let mut p = Port {
            stamp: (3, 7),
            meanwhile: &|| (),
            changed: false,
        };
        assert!(ask(&mut p, &s).is_ok());
        assert!(fs::read_to_string(d.join(FILE)).unwrap().contains(" 3 7\n"));
        assert!(propose(&mut p, &s).is_ok());
        assert!(fs::read_to_string(d.join(FILE)).unwrap().contains(" 3 8\n"));
        p.stamp = (3, 7);
        assert_eq!(
            ask(&mut p, &s),
            Err(StorageError::AuthorityRolledBack.into())
        );
        assert_eq!(s.is_closed(), Ok(true));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_slow_reader_is_not_taken_for_a_rollback() {
        let (d, s) = ready("slow");
        // Someone else decides while this answer is on its way.
        let meanwhile = || s.remember(S, stamp(3, 8)).unwrap();
        let mut p = Port {
            stamp: (3, 7),
            meanwhile: &meanwhile,
            changed: false,
        };
        assert!(ask(&mut p, &s).is_ok());
        assert_eq!((s.is_closed(), known(&s)), (Ok(false), Some(stamp(3, 8))));
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn an_answer_is_held_back_when_the_store_closes_meanwhile() {
        let (d, s) = ready("meanwhile");
        let close = || s.close().unwrap();
        let mut p = Port {
            stamp: (3, 1),
            meanwhile: &close,
            changed: false,
        };
        // Even an answer that teaches nothing new.
        assert_eq!(ask(&mut p, &s), Err(StoreError::Closed.into()));
        assert_eq!(propose(&mut p, &s), Err(StoreError::Closed.into()));
        assert!(!p.changed, "a closed store sends nothing");
        fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_change_that_cannot_be_remembered_is_uncertain() {
        let (d, s) = ready("unwritable");
        let vanish = || fs::remove_dir_all(&d).unwrap();
        let mut p = Port {
            stamp: (3, 7),
            meanwhile: &vanish,
            changed: false,
        };
        assert_eq!(
            propose(&mut p, &s),
            Err(StorageError::UncertainWrite.into())
        );
        assert!(p.changed);
        for r in [
            s.floor().map(|_| ()),
            s.beaten(floor(3, 50)),
            s.witness(S).map(|_| ()),
            s.reopen(floor(9, 9)),
        ] {
            assert_eq!(r, Err(StoreError::Broken));
        }
    }
}
