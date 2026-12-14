// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pure civil-day parenting schedule projection for synthetic fixtures.
//! Not a custody decision, permission check, proposal workflow or timed exchange engine.

const MAX_YEAR: u16 = 9999;
const MAX_PATTERN: usize = 56;
const MAX_EXCEPTIONS: usize = 128;
const MAX_PROJECTION: i32 = 366;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CivilDay(i32);

fn leap(year: u16) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn month_length(year: u16, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap(year) => 29,
        2 => 28,
        _ => 0,
    }
}

impl CivilDay {
    pub fn from_ymd(year: u16, month: u8, day: u8) -> Option<Self> {
        if year == 0 || year > MAX_YEAR || day == 0 || day > month_length(year, month) {
            return None;
        }
        let y = i32::from(year) - 1;
        let before_year = 365 * y + y / 4 - y / 100 + y / 400;
        let before_month: i32 = (1..month).map(|m| i32::from(month_length(year, m))).sum();
        Some(Self(before_year + before_month + i32::from(day) - 1))
    }

    pub fn checked_add_days(self, days: i32) -> Option<Self> {
        let ordinal = self.0.checked_add(days)?;
        let max = Self::from_ymd(MAX_YEAR, 12, 31)?.0;
        (0..=max).contains(&ordinal).then_some(Self(ordinal))
    }

    pub fn ymd(self) -> (u16, u8, u8) {
        let (mut low, mut high) = (1u16, MAX_YEAR);
        while low < high {
            let mid = low + (high - low).div_ceil(2);
            if Self::from_ymd(mid, 1, 1).expect("valid year") <= self {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        let mut day = self.0 - Self::from_ymd(low, 1, 1).expect("valid year").0;
        let mut month = 1;
        while day >= i32::from(month_length(low, month)) {
            day -= i32::from(month_length(low, month));
            month += 1;
        }
        (low, month, (day + 1) as u8)
    }
}

/// Neutral display slots, deliberately not account, household or guardian identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CareSlot {
    A,
    B,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScheduleException {
    pub first: CivilDay,
    pub last: CivilDay,
    pub slot: CareSlot,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScheduleError {
    InvalidPattern,
    InvalidException,
    OverlappingExceptions,
    TooManyExceptions,
    OutsidePlan,
    InvalidWindow,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProjectedDay {
    pub day: CivilDay,
    pub slot: CareSlot,
    pub exception: bool,
    /// Assignment differs from the previous scheduled civil day, not proof of a handoff.
    pub assignment_changed: bool,
}

/// Input must already be an authorized, agreed schedule snapshot in any future service.
/// Construction validates calendar consistency only and grants no access.
pub struct ParentingSchedule {
    anchor: CivilDay,
    pattern: Vec<CareSlot>,
    exceptions: Vec<ScheduleException>,
}

impl ParentingSchedule {
    pub fn new(
        anchor: CivilDay,
        pattern: Vec<CareSlot>,
        mut exceptions: Vec<ScheduleException>,
    ) -> Result<Self, ScheduleError> {
        if pattern.is_empty() || pattern.len() > MAX_PATTERN {
            return Err(ScheduleError::InvalidPattern);
        }
        if exceptions.len() > MAX_EXCEPTIONS {
            return Err(ScheduleError::TooManyExceptions);
        }
        if exceptions
            .iter()
            .any(|e| e.first < anchor || e.last < e.first)
        {
            return Err(ScheduleError::InvalidException);
        }
        exceptions.sort_unstable_by_key(|e| e.first);
        if exceptions.windows(2).any(|w| w[0].last >= w[1].first) {
            return Err(ScheduleError::OverlappingExceptions);
        }
        Ok(Self {
            anchor,
            pattern,
            exceptions,
        })
    }

    pub(crate) fn with_exception(
        &self,
        exception: ScheduleException,
    ) -> Result<Self, ScheduleError> {
        let mut exceptions = self.exceptions.clone();
        exceptions.push(exception);
        Self::new(self.anchor, self.pattern.clone(), exceptions)
    }

    pub fn assignment(&self, day: CivilDay) -> Result<(CareSlot, bool), ScheduleError> {
        if day < self.anchor {
            return Err(ScheduleError::OutsidePlan);
        }
        let index = self.exceptions.partition_point(|e| e.first <= day);
        if index > 0 {
            let e = self.exceptions[index - 1];
            if day <= e.last {
                return Ok((e.slot, true));
            }
        }
        let offset = (day.0 - self.anchor.0) as usize;
        Ok((self.pattern[offset % self.pattern.len()], false))
    }

    /// Inclusive bounded window. No partial result for out-of-plan or invalid windows.
    pub fn project(
        &self,
        first: CivilDay,
        last: CivilDay,
    ) -> Result<Vec<ProjectedDay>, ScheduleError> {
        if first < self.anchor {
            return Err(ScheduleError::OutsidePlan);
        }
        let count = last.0 - first.0 + 1;
        if !(1..=MAX_PROJECTION).contains(&count) {
            return Err(ScheduleError::InvalidWindow);
        }
        let mut previous = first
            .checked_add_days(-1)
            .and_then(|day| self.assignment(day).ok())
            .map(|(slot, _)| slot);
        let mut days = Vec::with_capacity(count as usize);
        for offset in 0..count {
            let day = first
                .checked_add_days(offset)
                .ok_or(ScheduleError::InvalidWindow)?;
            let (slot, exception) = self.assignment(day)?;
            days.push(ProjectedDay {
                day,
                slot,
                exception,
                assignment_changed: previous.is_some_and(|p| p != slot),
            });
            previous = Some(slot);
        }
        Ok(days)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CareSlot::{A, B};
    fn day(y: u16, m: u8, d: u8) -> CivilDay {
        CivilDay::from_ymd(y, m, d).unwrap()
    }
    fn anchor() -> CivilDay {
        day(2026, 12, 14)
    }
    fn at(offset: i32) -> CivilDay {
        anchor().checked_add_days(offset).unwrap()
    }
    fn exception(first: i32, last: i32, slot: CareSlot) -> ScheduleException {
        ScheduleException {
            first: at(first),
            last: at(last),
            slot,
        }
    }
    #[test]
    fn valid_gregorian_dates_round_trip() {
        for y in [1, 4, 100, 400, 1900, 2000, 2024, 2026, 9999] {
            for m in 1..=12 {
                for d in 1..=month_length(y, m) {
                    assert_eq!(day(y, m, d).ymd(), (y, m, d));
                }
            }
        }
    }
    #[test]
    fn invalid_dates_and_overflow_rejected() {
        for (y, m, d) in [
            (0, 1, 1),
            (10000, 1, 1),
            (2026, 0, 1),
            (2026, 13, 1),
            (2026, 1, 0),
            (2026, 4, 31),
            (1900, 2, 29),
            (2026, 2, 29),
        ] {
            assert!(CivilDay::from_ymd(y, m, d).is_none());
        }
        assert!(day(1, 1, 1).checked_add_days(-1).is_none());
        assert!(day(9999, 12, 31).checked_add_days(1).is_none());
        assert!(anchor().checked_add_days(i32::MAX).is_none());
        assert!(anchor().checked_add_days(i32::MIN).is_none());
    }
    #[test]
    fn crosses_leap_month_and_year() {
        assert_eq!(day(2024, 2, 28).checked_add_days(1), Some(day(2024, 2, 29)));
        assert_eq!(day(2024, 2, 29).checked_add_days(1), Some(day(2024, 3, 1)));
        assert_eq!(day(2026, 12, 31).checked_add_days(1), Some(day(2027, 1, 1)));
    }
    #[test]
    fn alternating_weeks_and_window_boundary() {
        let p =
            ParentingSchedule::new(anchor(), [vec![A; 7], vec![B; 7]].concat(), vec![]).unwrap();
        assert_eq!(p.assignment(at(14)), Ok((A, false)));
        let days = p.project(at(7), at(14)).unwrap();
        assert_eq!(
            days.iter().map(|d| d.slot).collect::<Vec<_>>(),
            [B, B, B, B, B, B, B, A]
        );
        assert!(days[0].assignment_changed);
        assert!(!days[1].assignment_changed);
        assert!(days[7].assignment_changed);
        assert!(!p.project(anchor(), anchor()).unwrap()[0].assignment_changed);
    }
    #[test]
    fn two_two_three_rotates() {
        let p = ParentingSchedule::new(
            anchor(),
            vec![A, A, B, B, A, A, A, B, B, A, A, B, B, B],
            vec![],
        )
        .unwrap();
        let days = p.project(anchor(), at(27)).unwrap();
        assert_eq!(
            &days[..14].iter().map(|d| d.slot).collect::<Vec<_>>(),
            &[A, A, B, B, A, A, A, B, B, A, A, B, B, B]
        );
        assert_eq!(days[..14].iter().filter(|d| d.slot == A).count(), 7);
        assert_eq!(days[14].slot, A);
    }
    #[test]
    fn alternating_weekends_with_weekday_care() {
        let p = ParentingSchedule::new(
            anchor(),
            vec![A, A, A, A, B, B, B, A, A, A, A, A, A, A],
            vec![],
        )
        .unwrap();
        assert_eq!(p.assignment(at(4)), Ok((B, false)));
        assert_eq!(p.assignment(at(11)), Ok((A, false)));
        assert_eq!(p.assignment(at(18)), Ok((B, false)));
    }
    #[test]
    fn exceptions_override_without_shifting_cycle() {
        let p = ParentingSchedule::new(
            anchor(),
            vec![A, B],
            vec![exception(8, 9, B), exception(2, 4, B)],
        )
        .unwrap();
        let days = p.project(at(1), at(6)).unwrap();
        assert_eq!(
            days.iter().map(|d| d.slot).collect::<Vec<_>>(),
            [B, B, B, B, B, A]
        );
        assert_eq!(
            days.iter().map(|d| d.exception).collect::<Vec<_>>(),
            [false, true, true, true, false, false]
        );
        assert!(!days[1].assignment_changed);
        assert!(days[5].assignment_changed);
        assert_eq!(p.assignment(at(10)), Ok((A, false)));
    }
    #[test]
    fn exception_at_anchor_and_adjacent_ranges() {
        let p = ParentingSchedule::new(
            anchor(),
            vec![A],
            vec![exception(0, 1, B), exception(2, 2, A)],
        )
        .unwrap();
        let days = p.project(at(0), at(3)).unwrap();
        assert!(!days[0].assignment_changed);
        assert!(days[2].assignment_changed);
        assert!(days[2].exception);
        assert!(!days[3].exception);
    }
    #[test]
    fn invalid_or_overlapping_exceptions_rejected() {
        for (es, error) in [
            (vec![exception(-1, 0, B)], ScheduleError::InvalidException),
            (vec![exception(3, 2, B)], ScheduleError::InvalidException),
            (
                vec![exception(3, 4, B), exception(1, 3, A)],
                ScheduleError::OverlappingExceptions,
            ),
            (
                vec![exception(1, 1, A), exception(1, 1, A)],
                ScheduleError::OverlappingExceptions,
            ),
        ] {
            assert!(matches!(ParentingSchedule::new(anchor(),vec![A],es),Err(e) if e==error));
        }
    }
    #[test]
    fn bounds_and_before_anchor_fail_closed() {
        assert!(matches!(
            ParentingSchedule::new(anchor(), vec![], vec![]),
            Err(ScheduleError::InvalidPattern)
        ));
        assert!(matches!(
            ParentingSchedule::new(anchor(), vec![A; 57], vec![]),
            Err(ScheduleError::InvalidPattern)
        ));
        assert!(matches!(
            ParentingSchedule::new(anchor(), vec![A], vec![exception(1, 1, A); 129]),
            Err(ScheduleError::TooManyExceptions)
        ));
        let p = ParentingSchedule::new(anchor(), vec![A; 56], vec![]).unwrap();
        assert_eq!(p.assignment(at(-1)), Err(ScheduleError::OutsidePlan));
        assert_eq!(p.project(at(-1), at(0)), Err(ScheduleError::OutsidePlan));
        assert_eq!(p.project(at(1), at(0)), Err(ScheduleError::InvalidWindow));
        assert_eq!(p.project(at(0), at(366)), Err(ScheduleError::InvalidWindow));
        assert_eq!(p.project(at(0), at(365)).unwrap().len(), 366);
    }
    #[test]
    fn calendar_projection_stays_date_based_across_dst_and_year() {
        let start = day(2026, 10, 31);
        let p = ParentingSchedule::new(start, vec![A, B], vec![]).unwrap();
        let days = p.project(start, day(2026, 11, 2)).unwrap();
        assert_eq!(
            days.iter().map(|x| x.day.ymd()).collect::<Vec<_>>(),
            [(2026, 10, 31), (2026, 11, 1), (2026, 11, 2)]
        );
        assert_eq!(days.iter().map(|x| x.slot).collect::<Vec<_>>(), [A, B, A]);
    }
    #[test]
    fn max_date_projects_without_incrementing_past_end() {
        let end = day(9999, 12, 31);
        let p = ParentingSchedule::new(end, vec![A], vec![]).unwrap();
        assert_eq!(p.project(end, end).unwrap().len(), 1);
    }
}
