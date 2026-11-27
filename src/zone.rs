//! Local zone resolution (SPEC §2.1, jiff-migration §3.2).

use std::ffi::OsString;

use jiff::tz::TimeZone;

const FIX: &str = "set MLM_TZ to an IANA name such as Europe/Warsaw";

/// Why a set value was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    NotUtf8,
    Unknown,
    Unusable,
}

/// A zone mlm cannot determine.
#[derive(Debug, PartialEq, Eq)]
pub enum ZoneError {
    /// No source yielded a zone.
    NoZone,
    /// A set variable held a value no zone could come from.
    BadValue {
        var: &'static str,
        value: OsString,
        reason: Reason,
    },
}

impl std::fmt::Display for ZoneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "can't determine the local time zone")?;
        if let Self::BadValue { var, value, reason } = self {
            let text = value.to_string_lossy();
            let why = match reason {
                Reason::NotUtf8 => "is not valid UTF-8",
                Reason::Unknown => "is not a known zone",
                Reason::Unusable => "is not a usable zone",
            };
            write!(f, " ({var}=\"{}\" {why})", text.escape_default())?;
        }
        write!(f, "; {FIX}")
    }
}

impl std::error::Error for ZoneError {}

/// The zone for this process: `MLM_TZ`, then `TZ`, then the OS.
pub fn resolve() -> Result<TimeZone, ZoneError> {
    resolve_with(
        std::env::var_os("MLM_TZ"),
        std::env::var_os("TZ"),
        TimeZone::try_system,
    )
}

/// `resolve` over explicit inputs. `system` is only called when `mlm_tz`
/// is unset or empty. In production it is `TimeZone::try_system`, which
/// reads `TZ` itself and then the OS.
pub fn resolve_with(
    mlm_tz: Option<OsString>,
    tz: Option<OsString>,
    system: impl FnOnce() -> Result<TimeZone, jiff::Error>,
) -> Result<TimeZone, ZoneError> {
    match mlm_tz.filter(|v| !v.is_empty()) {
        Some(value) => from_mlm_tz(value),
        None => from_system(tz, system),
    }
}

fn from_mlm_tz(value: OsString) -> Result<TimeZone, ZoneError> {
    let lookup = value.to_str().map(TimeZone::get);
    let reason = match lookup {
        Some(Ok(zone)) => return Ok(zone),
        Some(Err(_)) => Reason::Unknown,
        None => Reason::NotUtf8,
    };
    Err(ZoneError::BadValue {
        var: "MLM_TZ",
        value,
        reason,
    })
}

/// With `TZ` set, `try_system` fails only on `TZ`. With `TZ` unset, it
/// fails only on the OS source.
fn from_system(
    tz: Option<OsString>,
    system: impl FnOnce() -> Result<TimeZone, jiff::Error>,
) -> Result<TimeZone, ZoneError> {
    system().map_err(|_| match tz {
        Some(value) => ZoneError::BadValue {
            var: "TZ",
            value,
            reason: Reason::Unusable,
        },
        None => ZoneError::NoZone,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn failing() -> Result<TimeZone, jiff::Error> {
        Err(TimeZone::get("Nowhere/Land").unwrap_err())
    }

    fn bad(var: &'static str, value: &str, reason: Reason) -> ZoneError {
        ZoneError::BadValue {
            var,
            value: value.into(),
            reason,
        }
    }

    #[test]
    fn mlm_tz_wins_and_nothing_falls_through() {
        // A call to the failing `system` would turn into a TZ error.
        let tz = resolve_with(Some("UTC".into()), Some("Nowhere/Land".into()), failing).unwrap();
        assert_eq!(tz.iana_name(), Some("UTC"));
    }

    #[test]
    fn unset_mlm_tz_falls_to_system_once() {
        let calls = Cell::new(0);
        let tz = resolve_with(None, Some("x".into()), || {
            calls.set(calls.get() + 1);
            Ok(TimeZone::UTC)
        })
        .unwrap();
        assert_eq!(tz.iana_name(), Some("UTC"));
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn unknown_mlm_tz_does_not_fall_through() {
        let err =
            resolve_with(Some("Nowhere/Land".into()), None, || Ok(TimeZone::UTC)).unwrap_err();
        assert_eq!(err, bad("MLM_TZ", "Nowhere/Land", Reason::Unknown));
    }

    #[test]
    fn empty_mlm_tz_counts_as_unset() {
        let calls = Cell::new(0);
        resolve_with(Some("".into()), None, || {
            calls.set(calls.get() + 1);
            Ok(TimeZone::UTC)
        })
        .unwrap();
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn posix_rule_is_not_an_iana_name_for_mlm_tz() {
        let err = resolve_with(Some("XXX-3".into()), None, || Ok(TimeZone::UTC)).unwrap_err();
        assert_eq!(err, bad("MLM_TZ", "XXX-3", Reason::Unknown));
    }

    #[test]
    fn no_source_is_no_zone() {
        assert_eq!(resolve_with(None, None, failing), Err(ZoneError::NoZone));
    }

    #[test]
    fn failing_system_with_tz_set_blames_tz() {
        let err = resolve_with(None, Some("x".into()), failing).unwrap_err();
        assert_eq!(err, bad("TZ", "x", Reason::Unusable));
    }

    #[test]
    fn empty_mlm_tz_names_no_variable() {
        assert_eq!(
            resolve_with(Some("".into()), None, failing),
            Err(ZoneError::NoZone)
        );
    }

    #[test]
    fn display_no_zone() {
        assert_eq!(
            ZoneError::NoZone.to_string(),
            "can't determine the local time zone; set MLM_TZ to an IANA name such as Europe/Warsaw"
        );
    }

    #[test]
    fn display_unknown_mlm_tz() {
        assert_eq!(
            bad("MLM_TZ", "Nowhere/Land", Reason::Unknown).to_string(),
            "can't determine the local time zone (MLM_TZ=\"Nowhere/Land\" is not a known zone); set MLM_TZ to an IANA name such as Europe/Warsaw"
        );
    }

    #[test]
    fn display_unusable_tz() {
        assert_eq!(
            bad("TZ", "Nowhere/Land", Reason::Unusable).to_string(),
            "can't determine the local time zone (TZ=\"Nowhere/Land\" is not a usable zone); set MLM_TZ to an IANA name such as Europe/Warsaw"
        );
    }

    #[cfg(unix)]
    #[test]
    fn display_non_utf8_value() {
        use std::os::unix::ffi::OsStrExt;
        let value = std::ffi::OsStr::from_bytes(b"\xff\xfe").to_os_string();
        let text = ZoneError::BadValue {
            var: "MLM_TZ",
            value,
            reason: Reason::NotUtf8,
        }
        .to_string();
        assert!(text.starts_with("can't determine the local time zone (MLM_TZ=\""));
        assert!(text.contains("is not valid UTF-8"));
        assert!(text.ends_with("; set MLM_TZ to an IANA name such as Europe/Warsaw"));
        assert!(text.is_ascii());
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_mlm_tz_is_refused() {
        use std::os::unix::ffi::OsStrExt;
        let value = std::ffi::OsStr::from_bytes(b"\xff\xfe").to_os_string();
        let err = resolve_with(Some(value.clone()), None, || Ok(TimeZone::UTC)).unwrap_err();
        assert_eq!(
            err,
            ZoneError::BadValue {
                var: "MLM_TZ",
                value,
                reason: Reason::NotUtf8
            }
        );
    }

    #[test]
    fn display_escapes_quote_and_non_ascii() {
        let text = bad("TZ", "a\"b\u{e9}", Reason::Unusable).to_string();
        assert!(text.is_ascii());
        assert!(text.contains("TZ=\"a\\\"b\\u{e9}\""));
    }

    #[test]
    fn resolve_returns_on_this_host() {
        let _ = resolve();
    }
}
