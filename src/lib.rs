//! Synthetic, in-memory policy model; not a production authentication boundary.
#![forbid(unsafe_code)]

pub mod api;
pub mod collaboration;
pub mod emergency;
pub mod inbox;
pub mod invitations;
pub mod parenting_plan;
pub mod parenting_schedule;
pub mod parenting_storage;
pub mod repository;
pub mod request_lifecycle;
pub mod storage_bridge;
pub mod storage_contract;
pub mod transfer;

use std::collections::BTreeSet;

macro_rules! id {
    ($name:ident) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
        pub struct $name(pub u128);
    };
}
id!(HouseholdId);
id!(AccountId);
id!(ProfileId);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum DataClass {
    Profile,
    Schedule,
    Task,
    Note,
    Health,
    Injury,
    Identity,
    Document,
    Emergency,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Action {
    Read,
    Write,
    Export,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Scope {
    Household,
    Child(ProfileId),
}

/// Construct only from authoritative, server-resolved metadata, never request claims.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Target {
    pub household: HouseholdId,
    pub scopes: Vec<Scope>,
    pub class: DataClass,
}
#[derive(Clone, Debug)]
pub struct Grant {
    pub account: AccountId,
    pub household: HouseholdId,
    pub scope: Scope,
    pub classes: BTreeSet<DataClass>,
    pub actions: BTreeSet<Action>,
    pub starts_at: u64,
    pub expires_at: u64,
    pub revoked: bool,
}
/// Synthetic verified-session input. Production must derive this from an authenticated
/// server session and re-read current membership/grants on every request.
pub struct Session {
    pub account: AccountId,
    pub household: HouseholdId,
    pub active: bool,
    pub step_up_at: Option<u64>,
}
pub const STEP_UP_MAX_AGE: u64 = 300;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    Allow,
    Deny,
}

pub fn authorize(
    session: &Session,
    target: &Target,
    action: Action,
    now: u64,
    grants: &[Grant],
) -> Decision {
    if !session.active
        || session.household != target.household
        || target.scopes.is_empty()
        || target.scopes.len() > 64
        || (target.scopes.contains(&Scope::Household) && target.scopes.len() != 1)
    {
        return Decision::Deny;
    }
    // Household scope is not a wildcard; each linked child needs an explicit grant.
    let mut seen = BTreeSet::new();
    for scope in &target.scopes {
        if let Scope::Child(id) = scope {
            if !seen.insert(id) {
                return Decision::Deny;
            }
        }
    }
    if action == Action::Export || target.class == DataClass::Identity {
        match session.step_up_at {
            Some(t) if t <= now && now - t <= STEP_UP_MAX_AGE => (),
            _ => return Decision::Deny,
        }
    }
    let allowed = target.scopes.iter().all(|scope| {
        grants.iter().any(|g| {
            g.account == session.account
                && g.household == target.household
                && g.scope == *scope
                && !g.revoked
                && g.starts_at <= now
                && now < g.expires_at
                && g.classes.contains(&target.class)
                && g.actions.contains(&action)
        })
    });
    if allowed {
        Decision::Allow
    } else {
        Decision::Deny
    }
}

/// Stable, content-free notification preview. Never accept record titles or notes.
pub fn notification_preview(class: DataClass) -> &'static str {
    match class {
        DataClass::Schedule => "Family schedule reminder",
        DataClass::Task => "Family task reminder",
        _ => "Family reminder",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: HouseholdId = HouseholdId(1);
    const A: AccountId = AccountId(1);
    const C1: Scope = Scope::Child(ProfileId(10));
    const C2: Scope = Scope::Child(ProfileId(11));
    fn session() -> Session {
        Session {
            account: A,
            household: H,
            active: true,
            step_up_at: Some(900),
        }
    }
    fn target(scopes: Vec<Scope>, class: DataClass) -> Target {
        Target {
            household: H,
            scopes,
            class,
        }
    }
    fn grant(scope: Scope) -> Grant {
        Grant {
            account: A,
            household: H,
            scope,
            classes: [DataClass::Schedule, DataClass::Identity]
                .into_iter()
                .collect(),
            actions: [Action::Read, Action::Export].into_iter().collect(),
            starts_at: 800,
            expires_at: 1100,
            revoked: false,
        }
    }
    fn check(s: &Session, t: &Target, a: Action, g: &[Grant]) -> Decision {
        authorize(s, t, a, 1000, g)
    }
    #[test]
    fn explicit_child_read() {
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Schedule),
                Action::Read,
                &[grant(C1)]
            ),
            Decision::Allow
        );
    }
    #[test]
    fn no_grants() {
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Schedule),
                Action::Read,
                &[]
            ),
            Decision::Deny
        );
    }
    #[test]
    fn sibling_isolation() {
        assert_eq!(
            check(
                &session(),
                &target(vec![C2], DataClass::Schedule),
                Action::Read,
                &[grant(C1)]
            ),
            Decision::Deny
        );
    }
    #[test]
    fn all_linked_children_required() {
        let t = target(vec![C1, C2], DataClass::Schedule);
        assert_eq!(
            check(&session(), &t, Action::Read, &[grant(C1)]),
            Decision::Deny
        );
        assert_eq!(
            check(&session(), &t, Action::Read, &[grant(C1), grant(C2)]),
            Decision::Allow
        );
    }
    #[test]
    fn household_not_wildcard() {
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Schedule),
                Action::Read,
                &[grant(Scope::Household)]
            ),
            Decision::Deny
        );
    }
    #[test]
    fn household_scope_explicit() {
        assert_eq!(
            check(
                &session(),
                &target(vec![Scope::Household], DataClass::Schedule),
                Action::Read,
                &[grant(Scope::Household)]
            ),
            Decision::Allow
        );
    }
    #[test]
    fn malformed_scopes() {
        for scopes in [
            vec![],
            vec![C1, C1],
            vec![Scope::Household, C1],
            vec![C1; 65],
        ] {
            assert_eq!(
                check(
                    &session(),
                    &target(scopes, DataClass::Schedule),
                    Action::Read,
                    &[grant(C1), grant(Scope::Household)]
                ),
                Decision::Deny
            );
        }
    }
    #[test]
    fn cross_household_target() {
        let mut t = target(vec![C1], DataClass::Schedule);
        t.household = HouseholdId(2);
        assert_eq!(
            check(&session(), &t, Action::Read, &[grant(C1)]),
            Decision::Deny
        );
    }
    #[test]
    fn wrong_account_and_household_grants() {
        let t = target(vec![C1], DataClass::Schedule);
        let mut g = grant(C1);
        g.account = AccountId(2);
        assert_eq!(check(&session(), &t, Action::Read, &[g]), Decision::Deny);
        let mut g = grant(C1);
        g.household = HouseholdId(2);
        assert_eq!(check(&session(), &t, Action::Read, &[g]), Decision::Deny);
    }
    #[test]
    fn inactive_session() {
        let mut s = session();
        s.active = false;
        assert_eq!(
            check(
                &s,
                &target(vec![C1], DataClass::Schedule),
                Action::Read,
                &[grant(C1)]
            ),
            Decision::Deny
        );
    }
    #[test]
    fn class_and_action_isolation() {
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Health),
                Action::Read,
                &[grant(C1)]
            ),
            Decision::Deny
        );
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Schedule),
                Action::Write,
                &[grant(C1)]
            ),
            Decision::Deny
        );
    }
    #[test]
    fn revoked_expired_future_grants() {
        let t = target(vec![C1], DataClass::Schedule);
        for g in [
            Grant {
                revoked: true,
                ..grant(C1)
            },
            Grant {
                expires_at: 1000,
                ..grant(C1)
            },
            Grant {
                starts_at: 1001,
                ..grant(C1)
            },
        ] {
            assert_eq!(check(&session(), &t, Action::Read, &[g]), Decision::Deny);
        }
    }
    #[test]
    fn step_up_identity_and_export() {
        for t in [None, Some(699), Some(1001)] {
            let mut s = session();
            s.step_up_at = t;
            assert_eq!(
                check(
                    &s,
                    &target(vec![C1], DataClass::Identity),
                    Action::Read,
                    &[grant(C1)]
                ),
                Decision::Deny
            );
            assert_eq!(
                check(
                    &s,
                    &target(vec![C1], DataClass::Schedule),
                    Action::Export,
                    &[grant(C1)]
                ),
                Decision::Deny
            );
        }
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Identity),
                Action::Read,
                &[grant(C1)]
            ),
            Decision::Allow
        );
    }
    #[test]
    fn step_up_boundary() {
        let mut s = session();
        s.step_up_at = Some(700);
        assert_eq!(
            check(
                &s,
                &target(vec![C1], DataClass::Schedule),
                Action::Export,
                &[grant(C1)]
            ),
            Decision::Allow
        );
    }
    #[test]
    fn step_up_does_not_grant_permissions() {
        assert_eq!(
            check(
                &session(),
                &target(vec![C1], DataClass::Health),
                Action::Export,
                &[grant(C1)]
            ),
            Decision::Deny
        );
    }
    #[test]
    fn redacted_previews() {
        for class in [
            DataClass::Health,
            DataClass::Injury,
            DataClass::Identity,
            DataClass::Document,
            DataClass::Emergency,
            DataClass::Note,
            DataClass::Profile,
        ] {
            assert_eq!(notification_preview(class), "Family reminder");
        }
    }
}
