//! Punch and note storage (SPEC.md §2.1, §2.3, §6.1).
//!
//! Owns the `Punch`/`PunchKind`/`Note` types and every read/write over
//! the `punches`/`notes`/`days_off` tables. Every local-to-UTC conversion
//! takes the time zone as an explicit parameter — there is no ambient
//! zone and no hidden clock read anywhere in this module.

use std::fmt;

use jiff::Timestamp;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::{AmbiguousOffset, TimeZone};
use rusqlite::Connection;

use crate::time::floor_to_minute;

use crate::date::WeekId;
use crate::week::clamp_target;

/// Canonical UTC-instant text format (§2.3/§4.3): always
/// `2026-09-12T13:05:00Z` — fixed-width, zero-padded, `Z`-suffixed.
/// `punches_for_date`'s `ORDER BY at_utc` (a lexical comparison on a
/// `TEXT` column) is only chronologically correct because every row uses
/// this exact format. `Timestamp`'s `Display` and `to_string()` are RFC
/// 3339 and may print fractional seconds, so the write path never uses
/// them.
const UTC_FMT: &str = "%Y-%m-%dT%H:%M:%SZ";

/// Canonical local-date text format (§2.3).
const DATE_FMT: &str = "%Y-%m-%d";

fn fmt_utc(at: Timestamp) -> String {
    at.strftime(UTC_FMT).to_string()
}

fn fmt_date(d: Date) -> String {
    d.strftime(DATE_FMT).to_string()
}

fn parse_utc(s: &str, column: &'static str) -> Result<Timestamp, StorageError> {
    s.parse::<Timestamp>()
        .map_err(|_| StorageError::CorruptRow {
            column,
            value: s.to_string(),
        })
}

fn parse_date(s: &str, column: &'static str) -> Result<Date, StorageError> {
    Date::strptime(DATE_FMT, s).map_err(|_| StorageError::CorruptRow {
        column,
        value: s.to_string(),
    })
}

/// Which side of a stint a punch is (§1.3).
///
/// `Ord` is load-bearing beyond this module: `Start` must order before
/// `End` so the §4.3 step-1 tie-break at an identical instant pairs
/// cleanly (E14), and `stint.rs` imports this type directly rather than
/// declaring its own copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PunchKind {
    Start,
    End,
}

impl PunchKind {
    /// The exact text stored in `punches.kind` (matches §2.3's CHECK).
    pub fn as_str(self) -> &'static str {
        match self {
            PunchKind::Start => "start",
            PunchKind::End => "end",
        }
    }

    /// Inverse of `as_str`; unknown text is a data-integrity error rather
    /// than a panic, since the CHECK constraint could in principle be
    /// bypassed by an externally-edited DB file.
    #[allow(
        clippy::should_implement_trait,
        reason = "an inherent from_str returning StorageError, not std::str::FromStr"
    )]
    pub fn from_str(s: &str) -> Result<Self, StorageError> {
        match s {
            "start" => Ok(PunchKind::Start),
            "end" => Ok(PunchKind::End),
            other => Err(StorageError::CorruptRow {
                column: "kind",
                value: other.to_string(),
            }),
        }
    }
}

/// One stored start/end event, read back.
///
/// The full row, typed: an ordered instant (UTC), the local calendar date
/// it was recorded against, a start/end kind, and an insertion-order
/// tiebreaker (`id`). `Copy` because every field already is, and stint
/// pairing moves these around freely.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Punch {
    /// `punches.id`. Surrogate key, monotonically increasing with
    /// insertion (AUTOINCREMENT) — the insertion-order tiebreaker used
    /// when two punches share an identical `at_utc` (§4.3 step 1, E14).
    pub id: i64,

    /// The instant, in UTC. Minute-granular: seconds and nanoseconds are
    /// always zero (§4.1).
    pub at_utc: Timestamp,

    /// The local calendar date this punch belongs to (§2.1/§2.3). Not
    /// derivable from `at_utc` by string slicing — its own stored column,
    /// computed app-side at insert.
    pub date: Date,

    /// Whether this is a `start` or an `end` event (§1.3).
    pub kind: PunchKind,
}

/// One stored work-log entry, read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// `notes.id`, AUTOINCREMENT. Secondary insertion-order tiebreaker.
    pub id: i64,

    /// The local calendar date this note is attached to (§2.3) — a note
    /// is attached to a day, not an instant, so there is no `at_utc`.
    pub date: Date,

    /// The note text, already trimmed of leading/trailing whitespace
    /// (§2.3). Never empty (§6.1 rejects that at insert).
    pub body: String,

    /// `notes.created_at_utc` — the primary insertion-order sort key for
    /// same-day notes (§2.3). Not displayed anywhere in MVP output.
    pub created_at_utc: Timestamp,
}

/// Failures surfaced by this module.
#[derive(Debug)]
pub enum StorageError {
    /// A `rusqlite` failure (constraint violation, closed connection,
    /// missing table, ...) propagated verbatim.
    Db(rusqlite::Error),

    /// A stored column failed to parse back into its typed form —
    /// data-integrity issue, not something a normal insert can produce.
    CorruptRow { column: &'static str, value: String },

    /// §6.1: a note body that is empty, or entirely whitespace, was
    /// rejected before the trim. Nothing was written.
    EmptyNote,

    /// §2.1's spring-forward gap: the given local wall-clock time does
    /// not correspond to any real instant on that date in `tz`. Nothing
    /// was written.
    NonexistentLocalTime { local: DateTime },

    /// A delete was attempted against an internal id that doesn't exist
    /// (already deleted, or external DB tampering — SPEC.md §2.2 puts
    /// concurrent access out of scope, so this is defensive, not a
    /// concurrency feature).
    /// Nothing was written.
    NotFound { id: i64 },
}

impl fmt::Display for StorageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StorageError::Db(source) => write!(f, "database error: {source}"),
            StorageError::CorruptRow { column, value } => {
                write!(f, "corrupt stored value in column {column}: {value:?}")
            }
            StorageError::EmptyNote => {
                write!(f, "note body is empty or whitespace-only")
            }
            StorageError::NonexistentLocalTime { local } => write!(
                f,
                "local time {} does not exist (spring-forward DST gap)",
                local.strftime("%Y-%m-%d %H:%M:%S")
            ),
            StorageError::NotFound { id } => write!(f, "no row found with id {id}"),
        }
    }
}

impl std::error::Error for StorageError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            StorageError::Db(source) => Some(source),
            StorageError::CorruptRow { .. }
            | StorageError::EmptyNote
            | StorageError::NonexistentLocalTime { .. }
            | StorageError::NotFound { .. } => None,
        }
    }
}

impl From<rusqlite::Error> for StorageError {
    fn from(source: rusqlite::Error) -> Self {
        StorageError::Db(source)
    }
}

/// Write-path core: local wall-clock `(date, time)` in `tz` → `(at_utc,
/// date)`, per §4.1's step-by-step conversion.
fn to_utc_and_date(
    local_date: Date,
    local_time: Time,
    tz: &TimeZone,
) -> Result<(Timestamp, Date), StorageError> {
    // Force minute granularity defensively (§4.1): "no seconds precision
    // anywhere".
    let local_time = Time::new(local_time.hour(), local_time.minute(), 0, 0)
        .expect("hour and minute of a valid Time form a valid Time");
    let local = local_date.to_datetime(local_time);

    let at_utc = real_instant(local, tz).ok_or(StorageError::NonexistentLocalTime { local })?;
    // Deliberately round-tripped through the timezone rather than reusing
    // `local_date` verbatim — §2.3 specifies `date` as "computed app-side
    // at insert from `at_utc` + local timezone".
    let date = tz.to_datetime(at_utc).date();
    Ok((at_utc, date))
}

/// The instant `local` names in `tz` (§2.1). A repeated local time takes
/// the earlier pass. `None` means a DST gap skipped the time.
fn real_instant(local: DateTime, tz: &TimeZone) -> Option<Timestamp> {
    let ambiguous = tz.to_ambiguous_timestamp(local);
    match ambiguous.offset() {
        AmbiguousOffset::Gap { .. } => None,
        AmbiguousOffset::Unambiguous { .. } | AmbiguousOffset::Fold { .. } => Some(
            ambiguous
                .earlier()
                .expect("a typed local time on an accepted date is a valid instant"),
        ),
    }
}

/// Build a `Punch` from a local wall-clock date/time without touching a
/// DB. Uses the same conversion path `insert_punch` uses, so hand-built
/// fixtures (`stint.rs`'s tests) cannot drift from what real storage
/// produces.
pub fn punch_from_local(
    id: i64,
    kind: PunchKind,
    local_date: Date,
    local_time: Time,
    tz: &TimeZone,
) -> Result<Punch, StorageError> {
    let (at_utc, date) = to_utc_and_date(local_date, local_time, tz)?;
    Ok(Punch {
        id,
        at_utc,
        date,
        kind,
    })
}

/// Insert a start/end punch for a local wall-clock date+time (§2.1).
/// Returns the new row's `id`.
pub fn insert_punch(
    conn: &Connection,
    kind: PunchKind,
    local_date: Date,
    local_time: Time,
    tz: &TimeZone,
) -> Result<i64, StorageError> {
    let (at_utc, date) = to_utc_and_date(local_date, local_time, tz)?;
    conn.execute(
        "INSERT INTO punches (at_utc, \"date\", kind) VALUES (?1, ?2, ?3)",
        (fmt_utc(at_utc), fmt_date(date), kind.as_str()),
    )?;
    Ok(conn.last_insert_rowid())
}

/// Collapse every maximal run of `\r`/`\n` in `s` to exactly one ASCII
/// space; every other character (including other whitespace such as
/// space/tab, and Unicode line separators U+2028/U+2029) passes through
/// untouched (SPEC §2.3). Intended to run on an already-trimmed body, so it
/// only ever needs to handle *embedded* runs, not leading/trailing ones.
fn normalize_newlines(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\r' || c == '\n' {
            while matches!(chars.peek(), Some('\r' | '\n')) {
                chars.next();
            }
            out.push(' ');
        } else {
            out.push(c);
        }
    }
    out
}

/// Insert a work-log note for a local calendar date (§2.3/§6.1).
///
/// `body` is raw user text; rejected (§6.1) if empty or whitespace-only
/// *before* trimming, otherwise trimmed and stored. `now_utc` is the
/// injected current instant used for `created_at_utc` (never a hidden
/// a clock read). Returns the new row's `id`.
pub fn insert_note(
    conn: &Connection,
    local_date: Date,
    body: &str,
    now_utc: Timestamp,
) -> Result<i64, StorageError> {
    if body.trim().is_empty() {
        return Err(StorageError::EmptyNote);
    }
    let stored = normalize_newlines(body.trim());
    let now_utc = floor_to_minute(now_utc);
    conn.execute(
        "INSERT INTO notes (\"date\", body, created_at_utc) VALUES (?1, ?2, ?3)",
        (fmt_date(local_date), stored, fmt_utc(now_utc)),
    )?;
    Ok(conn.last_insert_rowid())
}

/// Insert a punch and, if `note_body` is `Some`, a note for the same
/// local date, atomically (§6.1: a rejected note leaves no orphaned
/// punch). Validates the note body before opening any transaction, so
/// rejection costs nothing and nothing is ever written on that path.
pub fn insert_punch_with_note(
    conn: &mut Connection,
    kind: PunchKind,
    local_date: Date,
    local_time: Time,
    tz: &TimeZone,
    note_body: Option<&str>,
    now_utc: Timestamp,
) -> Result<(i64, Option<i64>), StorageError> {
    if let Some(body) = note_body
        && body.trim().is_empty()
    {
        return Err(StorageError::EmptyNote);
    }

    let tx = conn.transaction()?;
    let punch_id = insert_punch(&tx, kind, local_date, local_time, tz)?;
    let note_id = match note_body {
        Some(body) => Some(insert_note(&tx, local_date, body, now_utc)?),
        None => None,
    };
    tx.commit()?;
    Ok((punch_id, note_id))
}

fn map_punch_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, String, String, String)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}

fn punch_from_row(
    id: i64,
    at_utc: String,
    date: String,
    kind: String,
) -> Result<Punch, StorageError> {
    Ok(Punch {
        id,
        at_utc: parse_utc(&at_utc, "at_utc")?,
        date: parse_date(&date, "date")?,
        kind: PunchKind::from_str(&kind)?,
    })
}

/// All punches for a local calendar date, sorted by instant; ties at an
/// identical instant are broken first by kind (`start` before `end`), then
/// by `id` (insertion order) — SPEC.md §4.3 step 1. Empty `Vec`, never
/// an error, for a date with no rows.
pub fn punches_for_date(conn: &Connection, date: Date) -> Result<Vec<Punch>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, at_utc, \"date\", kind FROM punches WHERE \"date\" = ?1 \
         ORDER BY at_utc ASC, CASE kind WHEN 'start' THEN 0 ELSE 1 END ASC, id ASC",
    )?;
    let rows = stmt.query_map((fmt_date(date),), map_punch_row)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, at_utc, date, kind) = row?;
        out.push(punch_from_row(id, at_utc, date, kind)?);
    }
    Ok(out)
}

/// All punches whose local `date` falls within `[from, to]` inclusive,
/// same ordering contract as `punches_for_date` extended across dates.
pub fn punches_in_range(
    conn: &Connection,
    from: Date,
    to: Date,
) -> Result<Vec<Punch>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, at_utc, \"date\", kind FROM punches \
         WHERE \"date\" BETWEEN ?1 AND ?2 \
         ORDER BY \"date\" ASC, at_utc ASC, CASE kind WHEN 'start' THEN 0 ELSE 1 END ASC, id ASC",
    )?;
    let rows = stmt.query_map((fmt_date(from), fmt_date(to)), map_punch_row)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, at_utc, date, kind) = row?;
        out.push(punch_from_row(id, at_utc, date, kind)?);
    }
    Ok(out)
}

/// Delete the punch with the given internal `id` and return the row
/// as it was immediately before deletion (for the delete command's
/// recreate-echo). `id` is the internal DB surrogate key
/// (`Punch::id`), never the ephemeral per-listing position computed
/// by the `delete` command — that resolution happens in the caller.
/// `StorageError::NotFound` if no row with that id exists; nothing is
/// written on that path. Deleting one row never touches any other row
/// (enforced by the `WHERE id = ?1` filter, verified by test).
pub fn delete_punch(conn: &Connection, id: i64) -> Result<Punch, StorageError> {
    let result = conn.query_row(
        "DELETE FROM punches WHERE id = ?1 RETURNING id, at_utc, \"date\", kind",
        (id,),
        map_punch_row,
    );
    match result {
        Ok((id, at_utc, date, kind)) => punch_from_row(id, at_utc, date, kind),
        Err(rusqlite::Error::QueryReturnedNoRows) => Err(StorageError::NotFound { id }),
        Err(source) => Err(StorageError::Db(source)),
    }
}

fn map_note_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<(i64, String, String, String)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
}

fn note_from_row(
    id: i64,
    date: String,
    body: String,
    created_at_utc: String,
) -> Result<Note, StorageError> {
    Ok(Note {
        id,
        date: parse_date(&date, "date")?,
        body,
        created_at_utc: parse_utc(&created_at_utc, "created_at_utc")?,
    })
}

/// All notes for a local calendar date, in insertion order
/// (`created_at_utc ASC, id ASC`). Empty `Vec`, never an error, for a
/// date with no rows.
pub fn notes_for_date(conn: &Connection, date: Date) -> Result<Vec<Note>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, \"date\", body, created_at_utc FROM notes \
         WHERE \"date\" = ?1 ORDER BY created_at_utc ASC, id ASC",
    )?;
    let rows = stmt.query_map((fmt_date(date),), map_note_row)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, date, body, created_at_utc) = row?;
        out.push(note_from_row(id, date, body, created_at_utc)?);
    }
    Ok(out)
}

/// All notes whose local `date` falls within `[from, to]` inclusive,
/// ascending by date, then in insertion order (`created_at_utc ASC, id
/// ASC`) within a date, the order `notes_for_date` uses. Empty `Vec` for
/// a range with no rows, or when `from > to`.
pub fn notes_in_range(conn: &Connection, from: Date, to: Date) -> Result<Vec<Note>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT id, \"date\", body, created_at_utc FROM notes \
         WHERE \"date\" BETWEEN ?1 AND ?2 \
         ORDER BY \"date\" ASC, created_at_utc ASC, id ASC",
    )?;
    let rows = stmt.query_map((fmt_date(from), fmt_date(to)), map_note_row)?;
    let mut out = Vec::new();
    for row in rows {
        let (id, date, body, created_at_utc) = row?;
        out.push(note_from_row(id, date, body, created_at_utc)?);
    }
    Ok(out)
}

/// Delete the note with the given internal `id` and return the row as
/// it was immediately before deletion (for the delete command's
/// recreate-echo). `id` is the internal DB surrogate key (`Note::id`),
/// never the ephemeral per-listing position — that resolution happens
/// in the caller. `StorageError::NotFound` if no row with that id
/// exists; nothing is written on that path. Deleting one row never
/// touches any other row (enforced by the `WHERE id = ?1` filter,
/// verified by test).
pub fn delete_note(conn: &Connection, id: i64) -> Result<Note, StorageError> {
    let result = conn.query_row(
        "DELETE FROM notes WHERE id = ?1 RETURNING id, \"date\", body, created_at_utc",
        (id,),
        map_note_row,
    );
    match result {
        Ok((id, date, body, created_at_utc)) => note_from_row(id, date, body, created_at_utc),
        Err(rusqlite::Error::QueryReturnedNoRows) => Err(StorageError::NotFound { id }),
        Err(source) => Err(StorageError::Db(source)),
    }
}

/// The earliest local date with any punch or note data, across all
/// history. `None` if the database is empty.
pub fn earliest_data_date(conn: &Connection) -> Result<Option<Date>, StorageError> {
    let min: Option<String> = conn.query_row(
        "SELECT MIN(d) FROM ( \
            SELECT \"date\" AS d FROM punches \
            UNION ALL \
            SELECT \"date\" AS d FROM notes \
         )",
        [],
        |row| row.get(0),
    )?;
    match min {
        Some(s) => Ok(Some(parse_date(&s, "date")?)),
        None => Ok(None),
    }
}

/// Target overrides for weeks in `[from, to]` inclusive, ascending. Keys
/// are `YYYY-WW`, so text order is chronological. A stored key that is
/// not a valid week id is a `CorruptRow`; a legal `0` override is kept.
/// A value above 168h reads as 168h; the row is not changed.
pub fn week_targets_in_range(
    conn: &Connection,
    from: WeekId,
    to: WeekId,
) -> Result<Vec<(WeekId, i64)>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT week_id, target_minutes FROM week_targets \
         WHERE week_id BETWEEN ?1 AND ?2 ORDER BY week_id ASC",
    )?;
    let rows = stmt.query_map((from.to_key(), to.to_key()), |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (key, minutes) = row?;
        let week = WeekId::from_key(&key).map_err(|_| StorageError::CorruptRow {
            column: "week_id",
            value: key,
        })?;
        out.push((week, clamp_target(minutes)));
    }
    Ok(out)
}

/// Mark `date` as a day off. Marking a date that is already off succeeds
/// and changes nothing.
pub fn insert_day_off(conn: &Connection, date: Date) -> Result<(), StorageError> {
    conn.execute(
        "INSERT OR IGNORE INTO days_off (\"date\") VALUES (?1)",
        (fmt_date(date),),
    )?;
    Ok(())
}

/// Unmark `date`. `true` when a row existed, `false` when the date was
/// not marked. Only that date's row is touched.
pub fn delete_day_off(conn: &Connection, date: Date) -> Result<bool, StorageError> {
    let removed = conn.execute(
        "DELETE FROM days_off WHERE \"date\" = ?1",
        (fmt_date(date),),
    )?;
    Ok(removed > 0)
}

/// Days off in `[from, to]` inclusive, ascending. Empty `Vec` for a range
/// with no rows, or when `from > to`. A stored value that is not a valid
/// date is a `CorruptRow` on column `date`.
pub fn days_off_in_range(
    conn: &Connection,
    from: Date,
    to: Date,
) -> Result<Vec<Date>, StorageError> {
    let mut stmt = conn.prepare(
        "SELECT \"date\" FROM days_off \
         WHERE \"date\" BETWEEN ?1 AND ?2 ORDER BY \"date\" ASC",
    )?;
    let bounds = (fmt_date(from), fmt_date(to));
    let rows = stmt.query_map(bounds, |row| row.get::<_, String>(0))?;
    let raw = rows.collect::<Result<Vec<_>, _>>()?;
    raw.iter().map(|s| parse_date(s, "date")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::test_support::{GAP_AT_MIDNIGHT_RULE, new_york, ts, warsaw, zone};
    use jiff::civil;

    fn test_db() -> Connection {
        let mut conn = Connection::open_in_memory().expect("open in-memory db");
        db::apply_migrations(&mut conn).expect("apply migrations");
        conn
    }

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y as i16, m as i8, day as i8).expect("valid date")
    }

    fn t(h: u32, m: u32) -> Time {
        Time::new(h as i8, m as i8, 0, 0).expect("valid time")
    }

    fn utc(y: i32, mo: u32, day: u32, h: u32, mi: u32, s: u32) -> Timestamp {
        ts(y, mo, day, h, mi, s)
    }

    fn raw_kind(conn: &Connection, id: i64) -> String {
        conn.query_row("SELECT kind FROM punches WHERE id = ?1", (id,), |r| {
            r.get(0)
        })
        .expect("row exists")
    }

    fn raw_at_utc(conn: &Connection, id: i64) -> String {
        conn.query_row("SELECT at_utc FROM punches WHERE id = ?1", (id,), |r| {
            r.get(0)
        })
        .expect("row exists")
    }

    fn raw_date(conn: &Connection, id: i64) -> String {
        conn.query_row("SELECT \"date\" FROM punches WHERE id = ?1", (id,), |r| {
            r.get(0)
        })
        .expect("row exists")
    }

    // --- 7.1 Punch round-trip ------------------------------------------

    // P1
    #[test]
    fn start_punch_round_trips_in_winter_offset() {
        let conn = test_db();
        let id = insert_punch(&conn, PunchKind::Start, d(2026, 1, 15), t(9, 5), &warsaw())
            .expect("insert");
        let punches = punches_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].id, id);
        assert_eq!(punches[0].kind, PunchKind::Start);
        assert_eq!(punches[0].at_utc, utc(2026, 1, 15, 8, 5, 0));
        assert_eq!(punches[0].date, d(2026, 1, 15));
    }

    // P2
    #[test]
    fn end_punch_round_trips_in_summer_offset() {
        let conn = test_db();
        insert_punch(&conn, PunchKind::End, d(2026, 7, 15), t(17, 30), &warsaw()).expect("insert");
        let punches = punches_for_date(&conn, d(2026, 7, 15)).expect("read");
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].kind, PunchKind::End);
        assert_eq!(punches[0].at_utc, utc(2026, 7, 15, 15, 30, 0));
        assert_eq!(punches[0].date, d(2026, 7, 15));
    }

    // P3
    #[test]
    fn hour_form_time_defaults_minute_to_zero() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            civil::time(9, 0, 0, 0),
            &warsaw(),
        )
        .expect("insert");
        let punches = punches_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(punches[0].at_utc.strftime("%M").to_string(), "00");
    }

    // P4
    #[test]
    fn midnight_boundary_local_date_differs_from_utc_date() {
        let conn = test_db();
        insert_punch(&conn, PunchKind::Start, d(2026, 7, 15), t(0, 30), &warsaw()).expect("insert");
        let punches = punches_for_date(&conn, d(2026, 7, 15)).expect("read");
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].at_utc, utc(2026, 7, 14, 22, 30, 0));
        assert_eq!(punches[0].date, d(2026, 7, 15));
    }

    // P5
    #[test]
    fn midnight_boundary_negative_offset() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 7, 15),
            t(23, 30),
            &new_york(),
        )
        .expect("insert");
        let punches = punches_for_date(&conn, d(2026, 7, 15)).expect("read");
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].at_utc, utc(2026, 7, 16, 3, 30, 0));
        assert_eq!(punches[0].date, d(2026, 7, 15));
    }

    #[test]
    fn new_york_rule_zone_uses_each_instants_offset() {
        let z = new_york();
        let january = punch_from_local(1, PunchKind::Start, d(2026, 1, 15), t(23, 30), &z)
            .expect("real time");
        assert_eq!(january.at_utc, utc(2026, 1, 16, 4, 30, 0));
        assert_eq!(january.date, d(2026, 1, 15));
    }

    #[test]
    fn punch_at_the_day_start_and_the_gap_boundary() {
        let z = zone(GAP_AT_MIDNIGHT_RULE);
        let at = |date, h, m| punch_from_local(1, PunchKind::Start, date, t(h, m), &z);
        let first = at(d(2026, 3, 29), 1, 0).expect("first minute after the gap");
        assert_eq!(first.at_utc, utc(2026, 3, 29, 5, 0, 0));
        assert_eq!(first.date, d(2026, 3, 29));
        for (h, m) in [(0, 59), (0, 30)] {
            assert!(matches!(
                at(d(2026, 3, 29), h, m),
                Err(StorageError::NonexistentLocalTime { .. })
            ));
        }
        let last = at(d(2026, 3, 28), 23, 59).expect("last minute before the gap");
        assert_eq!(last.at_utc, utc(2026, 3, 29, 4, 59, 0));
        assert_eq!(last.date, d(2026, 3, 28));
    }

    #[test]
    fn gap_error_text_uses_a_space_not_a_t() {
        let err = StorageError::NonexistentLocalTime {
            local: d(2026, 3, 29).to_datetime(t(2, 30)),
        };
        assert_eq!(
            err.to_string(),
            "local time 2026-03-29 02:30:00 does not exist (spring-forward DST gap)"
        );
    }

    #[test]
    fn fmt_and_parse_utc_round_trip_and_reject_garbage() {
        let at = utc(2026, 9, 12, 13, 5, 0);
        assert_eq!(fmt_utc(at), "2026-09-12T13:05:00Z");
        assert_eq!(parse_utc("2026-09-12T13:05:00Z", "at_utc").unwrap(), at);
        assert!(matches!(
            parse_utc("2026-09-12 13:05", "at_utc"),
            Err(StorageError::CorruptRow {
                column: "at_utc",
                ..
            })
        ));
        assert_eq!(fmt_date(d(2026, 9, 12)), "2026-09-12");
        assert!(matches!(
            parse_date("2026-13-40", "date"),
            Err(StorageError::CorruptRow { column: "date", .. })
        ));
    }

    // P6
    #[test]
    fn read_filters_by_local_date_not_utc_date() {
        let conn = test_db();
        // 2026-07-15 00:30 Warsaw -> 2026-07-14T22:30:00Z, local date 07-15.
        insert_punch(&conn, PunchKind::Start, d(2026, 7, 15), t(0, 30), &warsaw()).expect("insert");
        // 2026-07-14 23:00 Warsaw -> 2026-07-14T21:00:00Z, local date 07-14.
        insert_punch(&conn, PunchKind::End, d(2026, 7, 14), t(23, 0), &warsaw()).expect("insert");

        let on_15 = punches_for_date(&conn, d(2026, 7, 15)).expect("read");
        let on_14 = punches_for_date(&conn, d(2026, 7, 14)).expect("read");
        assert_eq!(on_15.len(), 1);
        assert_eq!(on_15[0].at_utc, utc(2026, 7, 14, 22, 30, 0));
        assert_eq!(on_14.len(), 1);
        assert_eq!(on_14[0].at_utc, utc(2026, 7, 14, 21, 0, 0));
    }

    // P7
    #[test]
    fn stored_date_equals_requested_local_date_plain_case() {
        let conn = test_db();
        insert_punch(&conn, PunchKind::Start, d(2026, 1, 15), t(9, 5), &warsaw()).expect("insert");
        let punches = punches_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(punches[0].date, d(2026, 1, 15));
    }

    // P8
    #[test]
    fn empty_date_returns_empty_vec_not_error() {
        let conn = test_db();
        let punches = punches_for_date(&conn, d(2026, 1, 1)).expect("read");
        assert!(punches.is_empty());
    }

    // P9
    #[test]
    fn stored_at_utc_and_date_are_exact_byte_strings() {
        let conn = test_db();
        let id = insert_punch(&conn, PunchKind::Start, d(2026, 1, 15), t(9, 5), &warsaw())
            .expect("insert");
        assert_eq!(raw_at_utc(&conn, id), "2026-01-15T08:05:00Z");
        assert_eq!(raw_date(&conn, id), "2026-01-15");
    }

    // P10
    #[test]
    fn kind_round_trips_to_exact_lowercase_literal() {
        let conn = test_db();
        let start_id = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let end_id = insert_punch(
            &conn,
            PunchKind::End,
            d(2026, 1, 15),
            t(10, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        assert_eq!(raw_kind(&conn, start_id), "start");
        assert_eq!(raw_kind(&conn, end_id), "end");
    }

    // --- 7.2 Punches come back in sorted order --------------------------

    // P11
    #[test]
    fn punches_sorted_by_instant_regardless_of_insertion_order() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(14, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::End,
            d(2026, 1, 15),
            t(18, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::End,
            d(2026, 1, 15),
            t(13, 0),
            &TimeZone::UTC,
        )
        .expect("insert");

        let punches = punches_for_date(&conn, d(2026, 1, 15)).expect("read");
        let seq: Vec<(PunchKind, u32)> = punches
            .iter()
            .map(|p| (p.kind, p.at_utc.strftime("%H").to_string().parse().unwrap()))
            .collect();
        assert_eq!(
            seq,
            vec![
                (PunchKind::Start, 9),
                (PunchKind::End, 13),
                (PunchKind::Start, 14),
                (PunchKind::End, 18),
            ]
        );
    }

    // P12
    #[test]
    fn identical_instants_tiebreak_by_kind_then_insertion_order() {
        let conn = test_db();
        let start_id = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(12, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let end_id = insert_punch(
            &conn,
            PunchKind::End,
            d(2026, 1, 15),
            t(12, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let punches = punches_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(
            punches.iter().map(|p| p.kind).collect::<Vec<_>>(),
            vec![PunchKind::Start, PunchKind::End]
        );
        assert!(punches[0].id < punches[1].id);
        assert_eq!(punches[0].id, start_id);
        assert_eq!(punches[1].id, end_id);

        // Same instant, inserted in the opposite order (`End` before
        // `Start`): the read must still put `Start` first — kind is the
        // tiebreak, not insertion order (SPEC.md §4.3 step 1).
        let conn2 = test_db();
        let end_id2 = insert_punch(
            &conn2,
            PunchKind::End,
            d(2026, 1, 15),
            t(12, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let start_id2 = insert_punch(
            &conn2,
            PunchKind::Start,
            d(2026, 1, 15),
            t(12, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let punches2 = punches_for_date(&conn2, d(2026, 1, 15)).expect("read");
        assert_eq!(
            punches2.iter().map(|p| p.kind).collect::<Vec<_>>(),
            vec![PunchKind::Start, PunchKind::End]
        );
        assert_eq!(punches2[0].id, start_id2);
        assert_eq!(punches2[1].id, end_id2);
    }

    // P13 -- see dst_order_holds_across_transition_within_one_date (D2 twin)

    // --- 7.3 Note trim-and-store -----------------------------------------

    // N1
    #[test]
    fn padded_note_is_trimmed() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "  did a thing  ",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "did a thing");
    }

    // N2
    #[test]
    fn mixed_whitespace_kinds_are_trimmed() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "\t\n  fixed the bug \r\n",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "fixed the bug");
    }

    // N3
    #[test]
    fn interior_whitespace_is_preserved() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "  did   a   thing  ",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "did   a   thing");
    }

    // N4
    #[test]
    fn already_clean_note_round_trips_byte_identical() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "mlm: fixed migration runner bug",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "mlm: fixed migration runner bug");
    }

    // N13
    #[test]
    fn embedded_newline_collapses_to_single_space() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "line one\nline two",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one line two");
    }

    // N14
    #[test]
    fn embedded_carriage_return_newline_pair_collapses_to_one_space() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "line one\r\nline two",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one line two");
    }

    // N15
    #[test]
    fn lone_embedded_carriage_return_collapses_to_single_space() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "line one\rline two",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one line two");
    }

    // N16
    #[test]
    fn reversed_newline_carriage_return_pair_collapses_to_one_space() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "line one\n\rline two",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one line two");
    }

    // N17
    #[test]
    fn run_of_several_newlines_and_carriage_returns_collapses_to_one_space() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "line one\n\r\n\n\rline two",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one line two");
    }

    // N18
    #[test]
    fn newline_run_interrupted_by_plain_whitespace_keeps_both_runs_and_the_literal_space() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "a\n\n \nb",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "a   b");
        assert_ne!(notes[0].body, "a b");
    }

    // N19
    #[test]
    fn unicode_line_separators_pass_through_untouched() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "line one\u{2028}line two\u{2029}line three",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one\u{2028}line two\u{2029}line three");
    }

    // N20
    #[test]
    fn leading_and_trailing_newlines_are_trimmed_not_spaced() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "\n\nline one\n\n",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one");
    }

    // N21
    #[test]
    fn regular_internal_whitespace_untouched_by_normalization() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "did   a\tthing",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "did   a\tthing");
    }

    // N23
    #[test]
    fn inline_note_on_punch_is_normalized_same_as_standalone_note() {
        let mut conn = test_db();
        let (_punch_id, note_id) = insert_punch_with_note(
            &mut conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
            Some("line one\nline two"),
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        assert!(note_id.is_some());
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes[0].body, "line one line two");
    }

    // --- 7.4 Empty / whitespace note rejection (E5) -----------------------

    // N5 (also covers N22: whitespace/newline-only bodies still rejected)
    #[test]
    fn whitespace_only_notes_are_rejected_and_nothing_is_written() {
        let cases = [
            "",
            " ",
            "   ",
            "\t",
            "\n",
            "\t \n \r ",
            "\u{00A0}",
            "\n \r\n \n",
            "\r\n\r\n",
        ];
        for body in cases {
            let conn = test_db();
            let err = insert_note(&conn, d(2026, 1, 15), body, utc(2026, 1, 15, 9, 0, 0));
            assert!(
                matches!(err, Err(StorageError::EmptyNote)),
                "expected EmptyNote for {body:?}, got {err:?}"
            );
            let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
            assert!(notes.is_empty(), "expected no rows written for {body:?}");
        }
    }

    // N6
    #[test]
    fn single_non_whitespace_character_notes_are_accepted() {
        let conn = test_db();
        insert_note(&conn, d(2026, 1, 15), ".", utc(2026, 1, 15, 9, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 15), " x ", utc(2026, 1, 15, 9, 1, 0)).expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(notes.len(), 2);
        assert_eq!(notes[0].body, ".");
        assert_eq!(notes[1].body, "x");
    }

    // N7
    #[test]
    fn insert_punch_with_note_rejects_empty_note_leaving_no_orphaned_punch() {
        let mut conn = test_db();
        let err = insert_punch_with_note(
            &mut conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
            Some("   "),
            utc(2026, 1, 15, 9, 0, 0),
        );
        assert!(matches!(err, Err(StorageError::EmptyNote)));
        assert!(punches_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
        assert!(notes_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
    }

    #[test]
    fn insert_punch_with_note_commits_both_rows_together() {
        let mut conn = test_db();
        let (punch_id, note_id) = insert_punch_with_note(
            &mut conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
            Some("  hello  "),
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        assert!(note_id.is_some());
        let punches = punches_for_date(&conn, d(2026, 1, 15)).unwrap();
        let notes = notes_for_date(&conn, d(2026, 1, 15)).unwrap();
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].id, punch_id);
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].body, "hello");
    }

    #[test]
    fn insert_punch_with_note_none_leaves_notes_empty() {
        let mut conn = test_db();
        let (punch_id, note_id) = insert_punch_with_note(
            &mut conn,
            PunchKind::End,
            d(2026, 1, 15),
            t(17, 0),
            &TimeZone::UTC,
            None,
            utc(2026, 1, 15, 17, 0, 0),
        )
        .expect("insert");
        assert!(note_id.is_none());
        let punches = punches_for_date(&conn, d(2026, 1, 15)).unwrap();
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].id, punch_id);
        assert!(notes_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
    }

    // --- 7.5 Notes in insertion order -------------------------------------

    // N8
    #[test]
    fn notes_in_plain_insertion_order() {
        let conn = test_db();
        insert_note(&conn, d(2026, 1, 15), "first", utc(2026, 1, 15, 9, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 15), "second", utc(2026, 1, 15, 10, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 15), "third", utc(2026, 1, 15, 11, 0, 0)).expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(
            notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(),
            vec!["first", "second", "third"]
        );
    }

    // N9
    #[test]
    fn same_minute_notes_tiebreak_by_id() {
        let conn = test_db();
        let same_instant = utc(2026, 1, 15, 9, 0, 0);
        insert_note(&conn, d(2026, 1, 15), "a", same_instant).expect("insert");
        insert_note(&conn, d(2026, 1, 15), "b", same_instant).expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(
            notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }

    // N10
    #[test]
    fn created_at_utc_is_the_primary_sort_key_not_id() {
        let conn = test_db();
        insert_note(&conn, d(2026, 1, 15), "A", utc(2026, 1, 15, 12, 5, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 15), "B", utc(2026, 1, 15, 12, 1, 0)).expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).expect("read");
        assert_eq!(
            notes.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(),
            vec!["B", "A"]
        );
    }

    // N11
    #[test]
    fn notes_are_scoped_to_their_date() {
        let conn = test_db();
        insert_note(&conn, d(2026, 1, 15), "on 15", utc(2026, 1, 15, 9, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 16), "on 16", utc(2026, 1, 16, 9, 0, 0)).expect("insert");
        assert_eq!(notes_for_date(&conn, d(2026, 1, 15)).unwrap().len(), 1);
        assert_eq!(notes_for_date(&conn, d(2026, 1, 16)).unwrap().len(), 1);
        assert!(notes_for_date(&conn, d(2026, 1, 17)).unwrap().is_empty());
    }

    // N12
    #[test]
    fn notes_and_punches_are_independent() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 1, 15),
            "just a note",
            utc(2026, 1, 15, 9, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 1, 15)).unwrap();
        let punches = punches_for_date(&conn, d(2026, 1, 15)).unwrap();
        assert_eq!(notes.len(), 1);
        assert!(punches.is_empty());

        let conn2 = test_db();
        insert_punch(
            &conn2,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let notes2 = notes_for_date(&conn2, d(2026, 1, 15)).unwrap();
        let punches2 = punches_for_date(&conn2, d(2026, 1, 15)).unwrap();
        assert!(notes2.is_empty());
        assert_eq!(punches2.len(), 1);
    }

    // --- 7.6 DST-transition round-trip (F12) ------------------------------

    // D1
    #[test]
    fn dst_spring_forward_different_dates_use_own_offsets() {
        let conn = test_db();
        insert_punch(&conn, PunchKind::Start, d(2026, 3, 28), t(12, 0), &warsaw()).expect("insert");
        insert_punch(&conn, PunchKind::Start, d(2026, 3, 30), t(12, 0), &warsaw()).expect("insert");

        let before = punches_for_date(&conn, d(2026, 3, 28)).unwrap();
        let after = punches_for_date(&conn, d(2026, 3, 30)).unwrap();
        assert_eq!(before[0].at_utc, utc(2026, 3, 28, 11, 0, 0));
        assert_eq!(after[0].at_utc, utc(2026, 3, 30, 10, 0, 0));
        assert_eq!(before[0].date, d(2026, 3, 28));
        assert_eq!(after[0].date, d(2026, 3, 30));

        // 2026-03-28T11:00Z -> 2026-03-30T10:00Z: 48 hours minus the 1-hour
        // DST offset change = 47 (direct subtraction of the two asserted
        // instants above).
        let gap = after[0].at_utc - before[0].at_utc;
        assert_eq!(gap.as_hours(), 47);
    }

    // D2
    #[test]
    fn dst_order_holds_across_transition_within_one_date() {
        let conn = test_db();
        // Still UTC+1: 2026-03-29 01:30 Warsaw -> 2026-03-29T00:30:00Z.
        insert_punch(&conn, PunchKind::Start, d(2026, 3, 29), t(1, 30), &warsaw()).expect("insert");
        // Already UTC+2: 2026-03-29 03:30 Warsaw -> 2026-03-29T01:30:00Z.
        insert_punch(&conn, PunchKind::End, d(2026, 3, 29), t(3, 30), &warsaw()).expect("insert");

        let punches = punches_for_date(&conn, d(2026, 3, 29)).expect("read");
        assert_eq!(punches.len(), 2);
        assert_eq!(punches[0].kind, PunchKind::Start);
        assert_eq!(punches[1].kind, PunchKind::End);
        assert_eq!(punches[0].at_utc, utc(2026, 3, 29, 0, 30, 0));
        assert_eq!(punches[1].at_utc, utc(2026, 3, 29, 1, 30, 0));
        assert!(punches.iter().all(|p| p.date == d(2026, 3, 29)));

        let gap = punches[1].at_utc - punches[0].at_utc;
        assert_eq!(gap.as_mins(), 60);
    }

    // D3
    #[test]
    fn dst_fall_back_ambiguity_resolves_to_earlier_instant() {
        let conn = test_db();
        let id = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 10, 25),
            t(2, 30),
            &warsaw(),
        )
        .expect("ambiguous time should resolve, not error");
        let punches = punches_for_date(&conn, d(2026, 10, 25)).unwrap();
        assert_eq!(punches.len(), 1);
        assert_eq!(punches[0].id, id);
        assert_eq!(punches[0].at_utc, utc(2026, 10, 25, 0, 30, 0));
        assert_eq!(punches[0].date, d(2026, 10, 25));
    }

    #[test]
    fn real_instant_takes_the_earlier_pass_of_a_fold() {
        let z = warsaw();
        let at = |h, m| real_instant(d(2026, 10, 25).to_datetime(t(h, m)), &z);
        assert_eq!(at(2, 30), Some(utc(2026, 10, 25, 0, 30, 0)));
        assert_eq!(at(2, 0), Some(utc(2026, 10, 25, 0, 0, 0)));
        assert_eq!(at(2, 59), Some(utc(2026, 10, 25, 0, 59, 0)));
    }

    #[test]
    fn real_instant_is_unique_after_the_fold() {
        let z = warsaw();
        let at = |h, m| real_instant(d(2026, 10, 25).to_datetime(t(h, m)), &z);
        assert_eq!(at(3, 0), Some(utc(2026, 10, 25, 2, 0, 0)));
        assert_eq!(at(3, 1), Some(utc(2026, 10, 25, 2, 1, 0)));
    }

    #[test]
    fn real_instant_rejects_every_minute_of_a_gap() {
        let z = warsaw();
        let at = |h, m| real_instant(d(2026, 3, 29).to_datetime(t(h, m)), &z);
        assert_eq!(at(2, 0), None);
        assert_eq!(at(2, 30), None);
        assert_eq!(at(2, 59), None);
        assert_eq!(at(1, 59), Some(utc(2026, 3, 29, 0, 59, 0)));
        assert_eq!(at(3, 0), Some(utc(2026, 3, 29, 1, 0, 0)));
    }

    #[test]
    fn dst_boundary_minutes_store_the_real_instant() {
        let cases = [
            (d(2026, 10, 25), t(1, 59), utc(2026, 10, 24, 23, 59, 0)),
            (d(2026, 10, 25), t(2, 0), utc(2026, 10, 25, 0, 0, 0)),
            (d(2026, 10, 25), t(2, 59), utc(2026, 10, 25, 0, 59, 0)),
            (d(2026, 10, 25), t(3, 0), utc(2026, 10, 25, 2, 0, 0)),
            (d(2026, 10, 25), t(3, 1), utc(2026, 10, 25, 2, 1, 0)),
            (d(2027, 3, 28), t(1, 59), utc(2027, 3, 28, 0, 59, 0)),
            (d(2027, 3, 28), t(3, 0), utc(2027, 3, 28, 1, 0, 0)),
        ];
        for (date, time, at_utc) in cases {
            let p = punch_from_local(1, PunchKind::Start, date, time, &warsaw()).expect("real");
            assert_eq!((p.at_utc, p.date), (at_utc, date), "{date} {time}");
        }
    }

    #[test]
    fn dst_gap_minutes_are_nonexistent() {
        for time in [t(2, 0), t(2, 30), t(2, 59)] {
            let err = punch_from_local(1, PunchKind::Start, d(2027, 3, 28), time, &warsaw())
                .expect_err("gap minute");
            assert!(
                matches!(err, StorageError::NonexistentLocalTime { local }
                    if local == d(2027, 3, 28).to_datetime(time)),
                "{time}: {err:?}"
            );
        }
    }

    // D4
    #[test]
    fn dst_fall_back_different_dates_use_own_offsets() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 10, 24),
            t(12, 0),
            &warsaw(),
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 10, 26),
            t(12, 0),
            &warsaw(),
        )
        .expect("insert");

        let before = punches_for_date(&conn, d(2026, 10, 24)).unwrap();
        let after = punches_for_date(&conn, d(2026, 10, 26)).unwrap();
        assert_eq!(before[0].at_utc, utc(2026, 10, 24, 10, 0, 0));
        assert_eq!(after[0].at_utc, utc(2026, 10, 26, 11, 0, 0));
    }

    // D5
    #[test]
    fn dst_spring_forward_gap_is_a_hard_error_and_writes_nothing() {
        let conn = test_db();
        let err = insert_punch(&conn, PunchKind::Start, d(2026, 3, 29), t(2, 30), &warsaw());
        assert!(
            matches!(err, Err(StorageError::NonexistentLocalTime { .. })),
            "expected NonexistentLocalTime, got {err:?}"
        );
        assert!(punches_for_date(&conn, d(2026, 3, 29)).unwrap().is_empty());
    }

    // D6
    #[test]
    fn dst_zero_offset_timezone_is_unaffected() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 3, 29),
            t(2, 30),
            &TimeZone::UTC,
        )
        .expect("no gap under UTC");
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 10, 25),
            t(2, 30),
            &TimeZone::UTC,
        )
        .expect("no ambiguity under UTC");
        let spring = punches_for_date(&conn, d(2026, 3, 29)).unwrap();
        let fall = punches_for_date(&conn, d(2026, 10, 25)).unwrap();
        assert_eq!(spring[0].at_utc, utc(2026, 3, 29, 2, 30, 0));
        assert_eq!(fall[0].at_utc, utc(2026, 10, 25, 2, 30, 0));
        assert_eq!(spring[0].date, d(2026, 3, 29));
        assert_eq!(fall[0].date, d(2026, 10, 25));
    }

    // D7
    #[test]
    fn notes_are_dst_agnostic() {
        let conn = test_db();
        insert_note(
            &conn,
            d(2026, 3, 29),
            "note on transition day",
            utc(2026, 3, 29, 12, 0, 0),
        )
        .expect("insert");
        let notes = notes_for_date(&conn, d(2026, 3, 29)).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].date, d(2026, 3, 29));
    }

    // --- 7.7 Error surface -------------------------------------------------

    // X1
    #[test]
    fn db_error_on_punches_propagates_not_panics() {
        let conn = test_db();
        conn.execute("DROP TABLE punches", []).expect("drop table");
        let insert_err = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 1),
            t(9, 0),
            &TimeZone::UTC,
        );
        assert!(matches!(insert_err, Err(StorageError::Db(_))));
        let read_err = punches_for_date(&conn, d(2026, 1, 1));
        assert!(matches!(read_err, Err(StorageError::Db(_))));
    }

    #[test]
    fn db_error_on_notes_propagates_not_panics() {
        let conn = test_db();
        conn.execute("DROP TABLE notes", []).expect("drop table");
        let insert_err = insert_note(&conn, d(2026, 1, 1), "hi", utc(2026, 1, 1, 9, 0, 0));
        assert!(matches!(insert_err, Err(StorageError::Db(_))));
        let read_err = notes_for_date(&conn, d(2026, 1, 1));
        assert!(matches!(read_err, Err(StorageError::Db(_))));
    }

    fn wk(y: i32, w: u32) -> WeekId {
        WeekId::new(y, w, "test").expect("test fixture is a real ISO week")
    }

    fn put_target(conn: &Connection, key: &str, minutes: i64) {
        conn.execute(
            "INSERT INTO week_targets (week_id, target_minutes) VALUES (?1, ?2)",
            (key, minutes),
        )
        .expect("insert target");
    }

    #[test]
    fn week_targets_in_range_returns_only_rows_in_range_ascending() {
        let conn = test_db();
        put_target(&conn, "2026-09", 1200);
        put_target(&conn, "2026-05", 600);
        put_target(&conn, "2026-07", 1800);
        put_target(&conn, "2025-52", 100);
        put_target(&conn, "2026-12", 200);

        let rows = week_targets_in_range(&conn, wk(2026, 5), wk(2026, 9)).expect("read");
        assert_eq!(
            rows,
            vec![(wk(2026, 5), 600), (wk(2026, 7), 1800), (wk(2026, 9), 1200)]
        );
    }

    #[test]
    fn week_targets_in_range_keeps_a_legal_zero_override() {
        let conn = test_db();
        put_target(&conn, "2026-07", 0);
        let rows = week_targets_in_range(&conn, wk(2026, 7), wk(2026, 7)).expect("read");
        assert_eq!(rows, vec![(wk(2026, 7), 0)]);
    }

    #[test]
    fn week_targets_in_range_caps_over_cap_values() {
        let conn = test_db();
        put_target(&conn, "2026-01", i64::MAX);
        put_target(&conn, "2026-02", 10081);
        put_target(&conn, "2026-03", 10080);
        put_target(&conn, "2026-04", 10079);
        put_target(&conn, "2026-05", 0);
        let rows = week_targets_in_range(&conn, wk(2026, 1), wk(2026, 5)).expect("read");
        assert_eq!(
            rows,
            vec![
                (wk(2026, 1), 10080),
                (wk(2026, 2), 10080),
                (wk(2026, 3), 10080),
                (wk(2026, 4), 10079),
                (wk(2026, 5), 0),
            ]
        );
    }

    #[test]
    fn week_targets_in_range_leaves_the_stored_row_alone() {
        let conn = test_db();
        put_target(&conn, "2026-01", i64::MAX);
        week_targets_in_range(&conn, wk(2026, 1), wk(2026, 1)).expect("read");
        let stored: i64 = conn
            .query_row(
                "SELECT target_minutes FROM week_targets WHERE week_id = '2026-01'",
                [],
                |r| r.get(0),
            )
            .expect("row");
        assert_eq!(stored, i64::MAX);
    }

    #[test]
    fn week_targets_in_range_is_empty_for_an_empty_range_or_table() {
        let conn = test_db();
        assert!(
            week_targets_in_range(&conn, wk(2026, 1), wk(2026, 9))
                .expect("read")
                .is_empty()
        );
        put_target(&conn, "2026-07", 1800);
        assert!(
            week_targets_in_range(&conn, wk(2026, 9), wk(2026, 5))
                .expect("read")
                .is_empty()
        );
    }

    #[test]
    fn week_targets_in_range_reports_a_corrupt_key() {
        let conn = test_db();
        put_target(&conn, "2026-1x", 1800);
        let err = week_targets_in_range(&conn, wk(2026, 1), wk(2026, 52));
        assert!(matches!(
            err,
            Err(StorageError::CorruptRow {
                column: "week_id",
                ..
            })
        ));
    }

    #[test]
    fn week_targets_in_range_propagates_a_db_error() {
        let conn = test_db();
        conn.execute("DROP TABLE week_targets", [])
            .expect("drop table");
        let err = week_targets_in_range(&conn, wk(2026, 1), wk(2026, 9));
        assert!(matches!(err, Err(StorageError::Db(_))));
    }

    // X2
    #[test]
    fn corrupt_at_utc_column_is_reported_not_panicked() {
        let conn = test_db();
        conn.execute(
            "INSERT INTO punches (at_utc, \"date\", kind) VALUES ('not-a-timestamp', '2026-01-01', 'start')",
            [],
        )
        .expect("raw insert bypassing the typed path");
        let err = punches_for_date(&conn, d(2026, 1, 1));
        assert!(matches!(
            err,
            Err(StorageError::CorruptRow {
                column: "at_utc",
                ..
            })
        ));
    }

    // X3
    #[test]
    fn schema_check_rejects_wrong_case_kind_under_raw_insert() {
        let conn = test_db();
        let result = conn.execute(
            "INSERT INTO punches (at_utc, \"date\", kind) VALUES ('2026-01-01T09:00:00Z', '2026-01-01', 'START')",
            [],
        );
        assert!(result.is_err(), "CHECK constraint should reject 'START'");
    }

    // --- earliest_data_date / punches_in_range ----------------------------

    #[test]
    fn earliest_data_date_is_none_for_empty_database() {
        let conn = test_db();
        assert_eq!(earliest_data_date(&conn).unwrap(), None);
    }

    #[test]
    fn earliest_data_date_finds_minimum_across_punches_and_notes() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 3, 10),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_note(&conn, d(2026, 2, 1), "earliest", utc(2026, 2, 1, 9, 0, 0)).expect("insert");
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 5, 1),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        assert_eq!(earliest_data_date(&conn).unwrap(), Some(d(2026, 2, 1)));
    }

    #[test]
    fn punches_in_range_matches_ordering_contract_across_dates() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 10),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::End,
            d(2026, 1, 10),
            t(17, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 11),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 12),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");

        let range = punches_in_range(&conn, d(2026, 1, 10), d(2026, 1, 11)).unwrap();
        assert_eq!(range.len(), 3);
        assert_eq!(range[0].date, d(2026, 1, 10));
        assert_eq!(range[1].date, d(2026, 1, 10));
        assert_eq!(range[2].date, d(2026, 1, 11));
        assert_eq!(range[0].kind, PunchKind::Start);
        assert_eq!(range[1].kind, PunchKind::End);
    }

    #[test]
    fn punches_in_range_empty_span_returns_empty_vec() {
        let conn = test_db();
        insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 10),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let range = punches_in_range(&conn, d(2026, 2, 1), d(2026, 2, 28)).unwrap();
        assert!(range.is_empty());
    }

    // --- notes_in_range (week --notes) ------------------------------------

    #[test]
    fn notes_in_range_includes_both_edges_and_excludes_outside() {
        let conn = test_db();
        for (day, body) in [
            (4, "before"),
            (5, "from"),
            (8, "mid"),
            (11, "to"),
            (12, "after"),
        ] {
            insert_note(&conn, d(2026, 1, day), body, utc(2026, 1, day, 9, 0, 0)).expect("insert");
        }
        let got = notes_in_range(&conn, d(2026, 1, 5), d(2026, 1, 11)).expect("read");
        assert_eq!(
            got.iter().map(|n| n.body.as_str()).collect::<Vec<_>>(),
            vec!["from", "mid", "to"]
        );
    }

    #[test]
    fn notes_in_range_orders_by_date_then_created_at_then_id() {
        let conn = test_db();

        // Inserted out of date order, later id with earlier created_at_utc.
        insert_note(&conn, d(2026, 1, 6), "tue", utc(2026, 1, 6, 8, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 5), "mon late", utc(2026, 1, 5, 15, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 5), "mon early", utc(2026, 1, 5, 10, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 5), "mon tie a", utc(2026, 1, 5, 16, 0, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 5), "mon tie b", utc(2026, 1, 5, 16, 0, 0)).expect("insert");
        let got = notes_in_range(&conn, d(2026, 1, 5), d(2026, 1, 11)).expect("read");
        assert_eq!(
            got.iter()
                .map(|n| (n.date, n.body.as_str()))
                .collect::<Vec<_>>(),
            vec![
                (d(2026, 1, 5), "mon early"),
                (d(2026, 1, 5), "mon late"),
                (d(2026, 1, 5), "mon tie a"),
                (d(2026, 1, 5), "mon tie b"),
                (d(2026, 1, 6), "tue"),
            ]
        );
    }

    #[test]
    fn notes_in_range_matches_notes_for_date_per_date() {
        let conn = test_db();
        insert_note(&conn, d(2026, 1, 5), "B", utc(2026, 1, 5, 12, 5, 0)).expect("insert");
        insert_note(&conn, d(2026, 1, 5), "A", utc(2026, 1, 5, 12, 1, 0)).expect("insert");
        let ranged = notes_in_range(&conn, d(2026, 1, 5), d(2026, 1, 5)).expect("read");
        assert_eq!(ranged, notes_for_date(&conn, d(2026, 1, 5)).expect("read"));
    }

    #[test]
    fn notes_in_range_is_empty_for_an_empty_or_inverted_range() {
        let conn = test_db();
        insert_note(&conn, d(2026, 1, 8), "x", utc(2026, 1, 8, 9, 0, 0)).expect("insert");
        assert!(
            notes_in_range(&conn, d(2026, 2, 1), d(2026, 2, 7))
                .unwrap()
                .is_empty()
        );
        assert!(
            notes_in_range(&conn, d(2026, 1, 11), d(2026, 1, 5))
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn notes_in_range_renamed_body_column_is_a_db_error() {
        let conn = test_db();
        conn.execute("ALTER TABLE notes RENAME COLUMN body TO body_gone", [])
            .expect("rename column");
        let err = notes_in_range(&conn, d(2026, 1, 5), d(2026, 1, 11));
        assert!(matches!(err, Err(StorageError::Db(_))));
        assert_eq!(earliest_data_date(&conn).unwrap(), None);
    }

    #[test]
    fn notes_in_range_reports_a_corrupt_created_at() {
        let conn = test_db();
        conn.execute(
            "INSERT INTO notes (\"date\", body, created_at_utc) VALUES ('2026-01-06', 'x', 'garbage')",
            [],
        )
        .expect("raw insert");
        let err = notes_in_range(&conn, d(2026, 1, 5), d(2026, 1, 11));
        assert!(matches!(
            err,
            Err(StorageError::CorruptRow {
                column: "created_at_utc",
                ..
            })
        ));
    }

    // --- 7.8 delete-by-id --------------------------------------------------

    #[test]
    fn delete_punch_removes_row_and_returns_it() {
        let conn = test_db();
        let id = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let deleted = delete_punch(&conn, id).expect("delete");
        assert_eq!(deleted.id, id);
        assert_eq!(deleted.at_utc, utc(2026, 1, 15, 9, 0, 0));
        assert_eq!(deleted.date, d(2026, 1, 15));
        assert_eq!(deleted.kind, PunchKind::Start);
        assert!(punches_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
    }

    #[test]
    fn delete_note_removes_row_and_returns_it() {
        let conn = test_db();
        let id = insert_note(&conn, d(2026, 1, 15), "a note", utc(2026, 1, 15, 9, 0, 0))
            .expect("insert");
        let deleted = delete_note(&conn, id).expect("delete");
        assert_eq!(deleted.id, id);
        assert_eq!(deleted.date, d(2026, 1, 15));
        assert_eq!(deleted.body, "a note");
        assert_eq!(deleted.created_at_utc, utc(2026, 1, 15, 9, 0, 0));
        assert!(notes_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
    }

    #[test]
    fn delete_punch_nonexistent_id_returns_not_found() {
        let conn = test_db();
        let err = delete_punch(&conn, 999);
        assert!(matches!(err, Err(StorageError::NotFound { id: 999 })));
    }

    #[test]
    fn delete_note_nonexistent_id_returns_not_found() {
        let conn = test_db();
        let err = delete_note(&conn, 999);
        assert!(matches!(err, Err(StorageError::NotFound { id: 999 })));
    }

    #[test]
    fn delete_punch_leaves_other_punches_on_same_date_untouched() {
        let conn = test_db();
        let start_id = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let end_id = insert_punch(
            &conn,
            PunchKind::End,
            d(2026, 1, 15),
            t(17, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        delete_punch(&conn, start_id).expect("delete");
        let remaining = punches_for_date(&conn, d(2026, 1, 15)).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, end_id);
    }

    #[test]
    fn delete_punch_leaves_punches_on_other_dates_untouched() {
        let conn = test_db();
        let id_15 = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 15),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        let id_16 = insert_punch(
            &conn,
            PunchKind::Start,
            d(2026, 1, 16),
            t(9, 0),
            &TimeZone::UTC,
        )
        .expect("insert");
        delete_punch(&conn, id_15).expect("delete");
        assert!(punches_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
        let remaining = punches_for_date(&conn, d(2026, 1, 16)).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, id_16);
    }

    #[test]
    fn delete_note_leaves_other_notes_on_same_date_untouched() {
        let conn = test_db();
        let first =
            insert_note(&conn, d(2026, 1, 15), "first", utc(2026, 1, 15, 9, 0, 0)).expect("insert");
        let second = insert_note(&conn, d(2026, 1, 15), "second", utc(2026, 1, 15, 10, 0, 0))
            .expect("insert");
        delete_note(&conn, first).expect("delete");
        let remaining = notes_for_date(&conn, d(2026, 1, 15)).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, second);
    }

    #[test]
    fn delete_note_leaves_notes_on_other_dates_untouched() {
        let conn = test_db();
        let id_15 =
            insert_note(&conn, d(2026, 1, 15), "on 15", utc(2026, 1, 15, 9, 0, 0)).expect("insert");
        let id_16 =
            insert_note(&conn, d(2026, 1, 16), "on 16", utc(2026, 1, 16, 9, 0, 0)).expect("insert");
        delete_note(&conn, id_15).expect("delete");
        assert!(notes_for_date(&conn, d(2026, 1, 15)).unwrap().is_empty());
        let remaining = notes_for_date(&conn, d(2026, 1, 16)).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, id_16);
    }

    #[test]
    fn not_found_error_names_the_id_and_has_no_source() {
        let conn = test_db();
        let err = delete_punch(&conn, 42).expect_err("expected NotFound");
        assert!(err.to_string().contains("42"));
        assert!(std::error::Error::source(&err).is_none());
    }

    fn days_off_rows(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM days_off", [], |r| r.get(0))
            .expect("count days_off")
    }

    #[test]
    fn insert_day_off_stores_the_date_as_text() {
        let conn = test_db();
        insert_day_off(&conn, d(2026, 12, 18)).expect("insert");
        let stored: String = conn
            .query_row("SELECT \"date\" FROM days_off", [], |r| r.get(0))
            .expect("row exists");
        assert_eq!(stored, "2026-12-18");
    }

    #[test]
    fn insert_day_off_twice_succeeds_and_leaves_one_row() {
        let conn = test_db();
        insert_day_off(&conn, d(2026, 12, 18)).expect("first");
        insert_day_off(&conn, d(2026, 12, 18)).expect("second");
        assert_eq!(days_off_rows(&conn), 1);
    }

    #[test]
    fn delete_day_off_reports_whether_a_row_existed() {
        let conn = test_db();
        insert_day_off(&conn, d(2026, 12, 18)).expect("insert");
        assert!(delete_day_off(&conn, d(2026, 12, 18)).expect("first delete"));
        assert!(!delete_day_off(&conn, d(2026, 12, 18)).expect("second delete"));
        assert!(!delete_day_off(&conn, d(2026, 12, 21)).expect("never marked"));
    }

    #[test]
    fn delete_day_off_removes_only_that_date() {
        let conn = test_db();
        for day in [16, 17, 18] {
            insert_day_off(&conn, d(2026, 12, day)).expect("insert");
        }
        delete_day_off(&conn, d(2026, 12, 17)).expect("delete");
        let left = days_off_in_range(&conn, d(2026, 12, 14), d(2026, 12, 20)).expect("read");
        assert_eq!(left, vec![d(2026, 12, 16), d(2026, 12, 18)]);
    }

    #[test]
    fn days_off_in_range_includes_both_edges_and_excludes_outside() {
        let conn = test_db();
        for day in [13, 14, 16, 20, 21] {
            insert_day_off(&conn, d(2026, 12, day)).expect("insert");
        }
        let found = days_off_in_range(&conn, d(2026, 12, 14), d(2026, 12, 20)).expect("read");
        assert_eq!(
            found,
            vec![d(2026, 12, 14), d(2026, 12, 16), d(2026, 12, 20)]
        );
    }

    #[test]
    fn days_off_in_range_is_ascending_regardless_of_insert_order() {
        let conn = test_db();
        for date in [
            d(2027, 1, 1),
            d(2026, 12, 18),
            d(2026, 12, 14),
            d(2026, 12, 31),
            d(2026, 12, 16),
        ] {
            insert_day_off(&conn, date).expect("insert");
        }
        let found = days_off_in_range(&conn, d(2026, 12, 14), d(2027, 1, 1)).expect("read");
        assert_eq!(
            found,
            vec![
                d(2026, 12, 14),
                d(2026, 12, 16),
                d(2026, 12, 18),
                d(2026, 12, 31),
                d(2027, 1, 1)
            ]
        );
    }

    #[test]
    fn days_off_in_range_is_empty_for_no_rows_or_an_inverted_range() {
        let conn = test_db();
        assert!(
            days_off_in_range(&conn, d(2026, 12, 14), d(2026, 12, 20))
                .expect("empty table")
                .is_empty()
        );
        insert_day_off(&conn, d(2026, 12, 16)).expect("insert");
        assert!(
            days_off_in_range(&conn, d(2026, 12, 20), d(2026, 12, 14))
                .expect("inverted")
                .is_empty()
        );
    }

    #[test]
    fn days_off_in_range_propagates_a_db_error() {
        let conn = test_db();
        conn.execute("DROP TABLE days_off", []).expect("drop table");
        assert!(matches!(
            days_off_in_range(&conn, d(2026, 12, 14), d(2026, 12, 20)),
            Err(StorageError::Db(_))
        ));
        assert!(matches!(
            insert_day_off(&conn, d(2026, 12, 16)),
            Err(StorageError::Db(_))
        ));
        assert!(matches!(
            delete_day_off(&conn, d(2026, 12, 16)),
            Err(StorageError::Db(_))
        ));
    }

    #[test]
    fn days_off_in_range_reports_a_corrupt_date() {
        let conn = test_db();
        conn.execute("INSERT INTO days_off (\"date\") VALUES ('2026-12-1x')", [])
            .expect("raw insert");
        let err = days_off_in_range(&conn, d(2026, 12, 1), d(2026, 12, 31));
        assert!(matches!(
            err,
            Err(StorageError::CorruptRow { column: "date", .. })
        ));
    }

    #[test]
    fn marking_a_day_off_does_not_move_earliest_data_date() {
        let conn = test_db();
        insert_day_off(&conn, d(2026, 12, 1)).expect("insert");
        assert_eq!(earliest_data_date(&conn).expect("read"), None);

        conn.execute(
            "INSERT INTO punches (at_utc, \"date\", kind) VALUES ('2026-12-16T09:00:00Z', '2026-12-16', 'start')",
            [],
        )
        .expect("raw punch");
        assert_eq!(
            earliest_data_date(&conn).expect("read"),
            Some(d(2026, 12, 16))
        );
    }
}
