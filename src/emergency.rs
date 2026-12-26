//! Synthetic emergency disclosure projection; no actual health data or export transport.
use crate::{
    authorize, AccountId, Action, DataClass, Decision, Grant, HouseholdId, ProfileId, Scope,
    Session, Target,
};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Field {
    DisplayLabel,
    EmergencyContact,
    AllergySummary,
    CareNote,
}
impl Field {
    fn source(self) -> DataClass {
        match self {
            Self::DisplayLabel => DataClass::Profile,
            Self::EmergencyContact => DataClass::Emergency,
            Self::AllergySummary | Self::CareNote => DataClass::Health,
        }
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CardError {
    InvalidSelection,
    Unavailable,
}
// Deliberately no Debug implementation for disclosure payloads.
pub struct CardLine {
    pub field: Field,
    pub value: &'static str,
}
pub struct CardPreview {
    pub child: ProfileId,
    pub lines: Vec<CardLine>,
}

/// All values are fictional, not medical facts. In production the source and
/// membership must come from authoritative storage, never caller assertions.
pub struct FixtureCard {
    household: HouseholdId,
    child: ProfileId,
    members: BTreeSet<AccountId>,
    fields: Vec<(Field, &'static str)>,
}
impl FixtureCard {
    pub fn synthetic(
        household: HouseholdId,
        child: ProfileId,
        members: impl IntoIterator<Item = AccountId>,
    ) -> Self {
        Self {
            household,
            child,
            members: members.into_iter().collect(),
            fields: vec![
                (Field::DisplayLabel, "Fictional child label"),
                (
                    Field::EmergencyContact,
                    "Fictional contact placeholder; no phone number",
                ),
                (
                    Field::AllergySummary,
                    "Fictional allergy placeholder; status unknown",
                ),
                (
                    Field::CareNote,
                    "Fictional care-note placeholder; no instructions",
                ),
            ],
        }
    }

    /// Preview is treated as potential disclosure: require both read and export
    /// for Emergency and each selected source class, plus recent step-up.
    /// No partial response, implicit fields, or actual export is performed.
    pub fn preview(
        &self,
        session: &Session,
        child: ProfileId,
        fields: &[Field],
        confirmed: bool,
        now: u64,
        grants: &[Grant],
    ) -> Result<CardPreview, CardError> {
        let selected: BTreeSet<_> = fields.iter().copied().collect();
        if !confirmed || selected.is_empty() || selected.len() != fields.len() || selected.len() > 4
        {
            return Err(CardError::InvalidSelection);
        }
        if child != self.child
            || session.household != self.household
            || !self.members.contains(&session.account)
        {
            return Err(CardError::Unavailable);
        }
        let classes: BTreeSet<_> = selected
            .iter()
            .map(|f| f.source())
            .chain([DataClass::Emergency])
            .collect();
        for class in classes {
            let target = Target {
                household: self.household,
                scopes: vec![Scope::Child(self.child)],
                class,
            };
            for action in [Action::Read, Action::Export] {
                if authorize(session, &target, action, now, grants) != Decision::Allow {
                    return Err(CardError::Unavailable);
                }
            }
        }
        let lines: Vec<_> = self
            .fields
            .iter()
            .filter(|(field, _)| selected.contains(field))
            .map(|(field, value)| CardLine {
                field: *field,
                value,
            })
            .collect();
        if lines.len() != selected.len() {
            return Err(CardError::Unavailable);
        }
        Ok(CardPreview {
            child: self.child,
            lines,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const H: HouseholdId = HouseholdId(1);
    const A: AccountId = AccountId(1);
    const C: ProfileId = ProfileId(10);
    fn card() -> FixtureCard {
        FixtureCard::synthetic(H, C, [A])
    }
    fn session() -> Session {
        Session {
            account: A,
            household: H,
            active: true,
            step_up_at: Some(900),
        }
    }
    fn grant(class: DataClass) -> Grant {
        Grant {
            account: A,
            household: H,
            scope: Scope::Child(C),
            classes: [class].into_iter().collect(),
            actions: [Action::Read, Action::Export].into_iter().collect(),
            starts_at: 800,
            expires_at: 1200,
            revoked: false,
        }
    }
    fn grants() -> Vec<Grant> {
        [DataClass::Emergency, DataClass::Profile, DataClass::Health]
            .into_iter()
            .map(grant)
            .collect()
    }
    #[test]
    fn exact_selected_fields_only() {
        let p = card()
            .preview(
                &session(),
                C,
                &[Field::CareNote, Field::DisplayLabel],
                true,
                1000,
                &grants(),
            )
            .unwrap();
        assert_eq!(
            p.lines.iter().map(|x| x.field).collect::<Vec<_>>(),
            vec![Field::DisplayLabel, Field::CareNote]
        );
        assert!(p.lines.iter().all(|x| x.value.starts_with("Fictional")));
    }
    #[test]
    fn explicit_confirmation_and_selection_required() {
        for (fields, confirmed) in [
            (vec![], true),
            (vec![Field::CareNote], false),
            (vec![Field::CareNote, Field::CareNote], true),
        ] {
            assert_eq!(
                card()
                    .preview(&session(), C, &fields, confirmed, 1000, &grants())
                    .err(),
                Some(CardError::InvalidSelection)
            );
        }
    }
    #[test]
    fn all_or_nothing_without_source_grant() {
        let g = [grant(DataClass::Emergency), grant(DataClass::Profile)];
        assert_eq!(
            card()
                .preview(
                    &session(),
                    C,
                    &[Field::DisplayLabel, Field::AllergySummary],
                    true,
                    1000,
                    &g
                )
                .err(),
            Some(CardError::Unavailable)
        );
        assert!(card()
            .preview(&session(), C, &[Field::DisplayLabel], true, 1000, &g)
            .is_ok());
    }
    #[test]
    fn no_emergency_grant() {
        assert_eq!(
            card()
                .preview(
                    &session(),
                    C,
                    &[Field::CareNote],
                    true,
                    1000,
                    &[grant(DataClass::Health)]
                )
                .err(),
            Some(CardError::Unavailable)
        );
    }
    #[test]
    fn requires_read_and_export() {
        for missing in [Action::Read, Action::Export] {
            let mut g = grants();
            g[2].actions.remove(&missing);
            assert_eq!(
                card()
                    .preview(&session(), C, &[Field::CareNote], true, 1000, &g)
                    .err(),
                Some(CardError::Unavailable)
            );
        }
    }
    #[test]
    fn denies_stale_future_and_missing_step_up() {
        for t in [None, Some(699), Some(1001)] {
            let mut s = session();
            s.step_up_at = t;
            assert_eq!(
                card()
                    .preview(&s, C, &[Field::EmergencyContact], true, 1000, &grants())
                    .err(),
                Some(CardError::Unavailable)
            );
        }
    }
    #[test]
    fn denies_wrong_child_household_membership_and_inactive() {
        let c = card();
        let mut s = session();
        assert_eq!(
            c.preview(
                &s,
                ProfileId(11),
                &[Field::DisplayLabel],
                true,
                1000,
                &grants()
            )
            .err(),
            Some(CardError::Unavailable)
        );
        s.household = HouseholdId(2);
        assert_eq!(
            c.preview(&s, C, &[Field::DisplayLabel], true, 1000, &grants())
                .err(),
            Some(CardError::Unavailable)
        );
        s = session();
        s.account = AccountId(2);
        assert_eq!(
            c.preview(&s, C, &[Field::DisplayLabel], true, 1000, &grants())
                .err(),
            Some(CardError::Unavailable)
        );
        s = session();
        s.active = false;
        assert_eq!(
            c.preview(&s, C, &[Field::DisplayLabel], true, 1000, &grants())
                .err(),
            Some(CardError::Unavailable)
        );
    }
    #[test]
    fn revocation_expiry_and_household_grant_not_wildcard() {
        let mut g = grants();
        g[0].revoked = true;
        assert_eq!(
            card()
                .preview(&session(), C, &[Field::EmergencyContact], true, 1000, &g)
                .err(),
            Some(CardError::Unavailable)
        );
        g = grants();
        g[0].expires_at = 1000;
        assert_eq!(
            card()
                .preview(&session(), C, &[Field::EmergencyContact], true, 1000, &g)
                .err(),
            Some(CardError::Unavailable)
        );
        g = grants();
        g[0].scope = Scope::Household;
        assert_eq!(
            card()
                .preview(&session(), C, &[Field::EmergencyContact], true, 1000, &g)
                .err(),
            Some(CardError::Unavailable)
        );
    }
    #[test]
    fn absent_selected_field_never_returns_partial() {
        let mut c = card();
        c.fields.retain(|(f, _)| *f != Field::CareNote);
        assert_eq!(
            c.preview(
                &session(),
                C,
                &[Field::DisplayLabel, Field::CareNote],
                true,
                1000,
                &grants()
            )
            .err(),
            Some(CardError::Unavailable)
        );
    }
}
