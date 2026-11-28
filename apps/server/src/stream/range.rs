//! The `Range` request header, for a resource whose length is known.

/// What part of the file a request is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeRequest {
    /// No usable `Range` header: the whole file, status 200.
    Whole,
    /// Bytes `start..=end`, status 206.
    Bytes { start: u64, end: u64 },
    /// A range that lies outside the file, status 416.
    Unsatisfiable,
}

/// Reads a `Range` header against a file of `total` bytes.
///
/// Only a single `bytes` range is honoured, which is all an audio element ever
/// sends. Anything else is treated as a request for the whole file, as the
/// specification allows.
pub fn parse_range(header: Option<&str>, total: u64) -> RangeRequest {
    let Some(spec) = header
        .map(str::trim)
        .and_then(|value| value.strip_prefix("bytes="))
    else {
        return RangeRequest::Whole;
    };
    if spec.contains(',') {
        return RangeRequest::Whole;
    }
    let Some((first, last)) = spec.split_once('-') else {
        return RangeRequest::Whole;
    };
    let (first, last) = (first.trim(), last.trim());

    if first.is_empty() {
        // "-n": the last n bytes.
        return match last.parse::<u64>() {
            Ok(0) => RangeRequest::Unsatisfiable,
            Ok(_) if total == 0 => RangeRequest::Unsatisfiable,
            Ok(count) => RangeRequest::Bytes {
                start: total.saturating_sub(count),
                end: total - 1,
            },
            Err(_) => RangeRequest::Whole,
        };
    }

    let Ok(start) = first.parse::<u64>() else {
        return RangeRequest::Whole;
    };
    if start >= total {
        return RangeRequest::Unsatisfiable;
    }
    let end = if last.is_empty() {
        total - 1
    } else {
        match last.parse::<u64>() {
            Ok(end) if end < start => return RangeRequest::Whole,
            // An end past the file means "to the end".
            Ok(end) => end.min(total - 1),
            Err(_) => return RangeRequest::Whole,
        }
    };
    RangeRequest::Bytes { start, end }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_header_is_the_whole_file() {
        assert_eq!(parse_range(None, 1000), RangeRequest::Whole);
        assert_eq!(parse_range(Some(""), 1000), RangeRequest::Whole);
    }

    #[test]
    fn a_closed_range() {
        assert_eq!(
            parse_range(Some("bytes=0-65535"), 4_518_360),
            RangeRequest::Bytes {
                start: 0,
                end: 65_535
            }
        );
    }

    #[test]
    fn an_open_range_runs_to_the_end() {
        assert_eq!(
            parse_range(Some("bytes=500-"), 1000),
            RangeRequest::Bytes {
                start: 500,
                end: 999
            }
        );
    }

    #[test]
    fn a_suffix_range_is_the_tail() {
        assert_eq!(
            parse_range(Some("bytes=-100"), 1000),
            RangeRequest::Bytes {
                start: 900,
                end: 999
            }
        );
        // Asking for more than there is gives everything.
        assert_eq!(
            parse_range(Some("bytes=-5000"), 1000),
            RangeRequest::Bytes { start: 0, end: 999 }
        );
    }

    #[test]
    fn an_end_past_the_file_is_clamped() {
        assert_eq!(
            parse_range(Some("bytes=900-5000"), 1000),
            RangeRequest::Bytes {
                start: 900,
                end: 999
            }
        );
    }

    #[test]
    fn a_start_past_the_file_cannot_be_satisfied() {
        assert_eq!(
            parse_range(Some("bytes=1000-"), 1000),
            RangeRequest::Unsatisfiable
        );
        assert_eq!(
            parse_range(Some("bytes=-0"), 1000),
            RangeRequest::Unsatisfiable
        );
        assert_eq!(
            parse_range(Some("bytes=0-"), 0),
            RangeRequest::Unsatisfiable
        );
    }

    #[test]
    fn what_cannot_be_read_as_one_byte_range_is_ignored() {
        for header in [
            "bytes=abc-",
            "bytes=5",
            "bytes=10-5",
            "bytes=0-10,20-30",
            "items=0-10",
            "bytes=0-x",
        ] {
            assert_eq!(
                parse_range(Some(header), 1000),
                RangeRequest::Whole,
                "{header}"
            );
        }
    }

    #[test]
    fn spaces_are_tolerated() {
        assert_eq!(
            parse_range(Some(" bytes= 10 - 20 "), 1000),
            RangeRequest::Bytes { start: 10, end: 20 }
        );
    }
}
