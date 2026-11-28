//! Chooses the best lyrics among search results.
//!
//! Timed lyrics always beat plain ones; after that, a title that matches and a
//! duration close to the track's decide. Duration matters most for karaoke:
//! lyrics timed for a different cut of the song drift out of sync.

use unicode_normalization::UnicodeNormalization;

use super::Candidate;

/// Lower-case, diacritics removed, punctuation turned into spaces.
pub fn normalize_for_match(text: &str) -> String {
    let folded: String = text
        .to_lowercase()
        .nfd()
        .filter(|c| !('\u{0300}'..='\u{036f}').contains(c))
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn title_score(candidate_title: &str, title_variants: &[String]) -> i64 {
    let mut best = 0;
    for variant in title_variants {
        let wanted = normalize_for_match(variant);
        if wanted.is_empty() || candidate_title.is_empty() {
            continue;
        }
        let score = if candidate_title == wanted {
            200
        } else if candidate_title.contains(&wanted) || wanted.contains(candidate_title) {
            120
        } else {
            let tokens: Vec<&str> = wanted
                .split(' ')
                .filter(|word| word.chars().count() >= 2)
                .collect();
            if tokens.is_empty() {
                0
            } else {
                let hits = tokens
                    .iter()
                    .filter(|word| candidate_title.contains(**word))
                    .count();
                ((hits as f64 / tokens.len() as f64) * 80.0).round() as i64
            }
        };
        best = best.max(score);
    }
    best
}

fn duration_score(candidate: Option<f64>, target: Option<f64>) -> i64 {
    let (Some(candidate), Some(target)) = (candidate, target) else {
        return 0;
    };
    if !(candidate.is_finite() && candidate > 0.0 && target.is_finite() && target > 0.0) {
        return 0;
    }
    let diff = (candidate - target).abs();
    if diff <= 3.0 {
        150
    } else if diff <= 8.0 {
        110
    } else if diff <= 15.0 {
        70
    } else if diff <= 30.0 {
        30
    } else {
        -((diff / 2.0).round() as i64).min(120)
    }
}

/// None when the candidate has no lyrics at all.
fn score(
    candidate: &Candidate,
    title_variants: &[String],
    target_duration: Option<f64>,
) -> Option<i64> {
    let base = if candidate.has_synced() {
        1000
    } else if candidate.has_plain() {
        100
    } else {
        return None;
    };
    let title = normalize_for_match(candidate.title());
    Some(
        base + title_score(&title, title_variants)
            + duration_score(candidate.duration, target_duration),
    )
}

pub fn pick_best<'a>(
    candidates: &'a [Candidate],
    target_duration: Option<f64>,
    title_variants: &[String],
) -> Option<&'a Candidate> {
    let any_synced = candidates.iter().any(Candidate::has_synced);
    let mut best: Option<(&Candidate, i64)> = None;
    for candidate in candidates {
        // If any timed version exists, plain-only results are not considered.
        if any_synced && !candidate.has_synced() {
            continue;
        }
        let Some(points) = score(candidate, title_variants, target_duration) else {
            continue;
        };
        // Strictly greater: on a tie the earlier result wins, as the service ranked it higher.
        if best.is_none_or(|(_, top)| points > top) {
            best = Some((candidate, points));
        }
    }
    best.map(|(candidate, _)| candidate)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(name: &str, duration: f64, synced: bool, plain: bool) -> Candidate {
        Candidate {
            id: None,
            track_name: Some(name.to_owned()),
            name: None,
            artist_name: None,
            duration: Some(duration),
            synced_lyrics: synced.then(|| "[00:01.00] la".to_owned()),
            plain_lyrics: plain.then(|| "la".to_owned()),
            instrumental: None,
        }
    }

    fn titles(list: &[&str]) -> Vec<String> {
        list.iter().map(|title| (*title).to_owned()).collect()
    }

    #[test]
    fn normalisation_folds_case_marks_and_punctuation() {
        assert_eq!(
            normalize_for_match("  Đi Về Nhà! (Live) "),
            "đi ve nha live"
        );
        assert_eq!(normalize_for_match("Sơn Tùng M-TP"), "son tung m tp");
    }

    #[test]
    fn timed_lyrics_beat_a_better_matching_plain_result() {
        let list = [
            candidate("Exact Title", 200.0, false, true),
            candidate("Something Else", 260.0, true, false),
        ];
        let best = pick_best(&list, Some(200.0), &titles(&["Exact Title"])).unwrap();
        assert!(best.has_synced());
    }

    #[test]
    fn among_timed_results_duration_and_title_decide() {
        let list = [
            candidate("Song", 240.0, true, false),
            candidate("Song", 201.0, true, false),
            candidate("Song (Remix)", 200.0, true, false),
        ];
        let best = pick_best(&list, Some(200.0), &titles(&["Song"])).unwrap();
        assert_eq!(best.duration, Some(201.0));
    }

    #[test]
    fn ties_keep_the_first_result_and_empty_results_are_skipped() {
        let list = [
            candidate("Nothing", 200.0, false, false),
            candidate("Song", 200.0, false, true),
            candidate("Song", 200.0, false, true),
        ];
        let best = pick_best(&list, Some(200.0), &titles(&["Song"])).unwrap();
        assert!(std::ptr::eq(best, &list[1]));
        assert!(pick_best(&list[..1], None, &[]).is_none());
        assert!(pick_best(&[], None, &[]).is_none());
    }

    #[test]
    fn a_far_off_duration_is_penalised_but_capped() {
        assert_eq!(duration_score(Some(200.0), Some(202.0)), 150);
        assert_eq!(duration_score(Some(200.0), Some(260.0)), -30);
        assert_eq!(duration_score(Some(200.0), Some(900.0)), -120);
        assert_eq!(duration_score(None, Some(200.0)), 0);
    }
}
