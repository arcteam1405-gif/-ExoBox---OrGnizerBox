//! Confidence scoring for catalog identification.
//!
//! The Organizer never guesses: when the evidence is weak or two titles are
//! almost equal, the state is `needs_review` and no title is chosen.

/// Minimum score for an automatic match.
pub const MATCH_THRESHOLD: f64 = 0.85;
/// Required distance between the best and second-best candidate.
pub const AMBIGUITY_MARGIN: f64 = 0.08;

#[derive(Debug, Clone, Default)]
pub struct Candidate {
    pub title_id: String,
    pub kind: String,
    pub title_fa: String,
    pub title_en: String,
    pub title_en_norm: String,
    pub aka: Vec<String>,
    pub year: Option<i64>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
    pub matched_by: String,
    pub base_score: f64,
}

#[derive(Debug, Clone, Default)]
pub struct RankRequest {
    pub title_norm: String,
    pub year: Option<i64>,
    pub kind: Option<String>,
    pub season: Option<i64>,
    pub episode: Option<i64>,
    pub imdb_id: Option<String>,
    pub tmdb_id: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ScoredCandidate {
    pub candidate: Candidate,
    pub score: f64,
    pub year_delta: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct Ranked {
    pub state: String,
    pub confidence: f64,
    pub reason: String,
    pub chosen: Option<Candidate>,
    pub candidates: Vec<ScoredCandidate>,
}

fn clamp_score(value: f64) -> f64 {
    let rounded = (value * 1000.0).round() / 1000.0;
    rounded.clamp(0.0, 1.0)
}

fn year_adjust(request_year: Option<i64>, candidate_year: Option<i64>) -> (f64, Option<i64>) {
    let Some(wanted) = request_year else {
        return (0.0, None);
    };
    match candidate_year {
        Some(actual) => {
            let delta = (wanted - actual).abs();
            let adjust = match delta {
                0 => 0.04,
                1 => -0.05,
                _ => -0.30,
            };
            (adjust, Some(delta))
        }
        None => (-0.10, None),
    }
}

fn kind_adjust(request: &RankRequest, candidate: &Candidate) -> f64 {
    let mut adjust = 0.0;
    let wanted_kind = request.kind.as_deref().map(str::trim).filter(|value| !value.is_empty());
    if let Some(kind) = wanted_kind {
        if candidate.kind.eq_ignore_ascii_case(kind) {
            adjust += 0.02;
        } else {
            adjust -= 0.20;
        }
    } else if request.season.is_some() || request.episode.is_some() {
        if candidate.kind.eq_ignore_ascii_case("series") {
            adjust += 0.02;
        } else {
            adjust -= 0.15;
        }
    }
    adjust
}

fn is_external_match(candidate: &Candidate) -> bool {
    matches!(candidate.matched_by.as_str(), "imdb_id" | "tmdb_id")
}

/// Score candidates and select at most one title with a clear margin.
pub fn evaluate(request: &RankRequest, candidates: Vec<Candidate>) -> Ranked {
    // Keep the best base score per title id.
    let mut best: Vec<Candidate> = Vec::new();
    for candidate in candidates {
        if let Some(existing) = best.iter_mut().find(|item| item.title_id == candidate.title_id) {
            if candidate.base_score > existing.base_score {
                *existing = candidate;
            }
        } else {
            best.push(candidate);
        }
    }

    let mut scored: Vec<ScoredCandidate> = best
        .into_iter()
        .map(|candidate| {
            let (year_delta_adjust, year_delta) = year_adjust(request.year, candidate.year);
            let adjust = year_delta_adjust + kind_adjust(request, &candidate);
            let score = if is_external_match(&candidate) {
                1.0
            } else {
                clamp_score(candidate.base_score + adjust)
            };
            ScoredCandidate {
                candidate,
                score,
                year_delta,
            }
        })
        .collect();

    scored.sort_by(|left, right| {
        right
            .score
            .partial_cmp(&left.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| left.candidate.title_id.cmp(&right.candidate.title_id))
    });

    if scored.is_empty() {
        return Ranked {
            state: "unmatched".to_string(),
            confidence: 0.0,
            reason: "no catalog candidate".to_string(),
            chosen: None,
            candidates: Vec::new(),
        };
    }

    let top = scored[0].clone();
    // Provider numbers are scoped to a media kind. An exact external
    // number must never erase contrary episode, year or provider evidence.
    let candidate = &top.candidate;
    let contradicts = |a: Option<&str>, b: Option<&str>| matches!((a,b),
        (Some(a),Some(b)) if !a.trim().is_empty() && !b.trim().is_empty() && !a.trim().eq_ignore_ascii_case(b.trim()));
    if kind_adjust(request, candidate) < 0.0
        || contradicts(request.imdb_id.as_deref(), candidate.imdb_id.as_deref())
        || contradicts(request.tmdb_id.as_deref(), candidate.tmdb_id.as_deref())
        || top.year_delta.is_some_and(|delta| delta.abs() > 1)
    {
        return Ranked {
            state: "needs_review".into(), confidence: 0.0,
            reason: "conflicting identity evidence".into(), chosen: None, candidates: scored,
        };
    }
    if is_external_match(&top.candidate) && scored.len() == 1 {
        return Ranked {
            state: "matched".to_string(),
            confidence: 1.0,
            reason: format!("external id: {}", top.candidate.matched_by),
            chosen: Some(top.candidate.clone()),
            candidates: scored,
        };
    }

    if top.score < MATCH_THRESHOLD {
        return Ranked {
            state: "needs_review".to_string(),
            confidence: top.score,
            reason: "low confidence".to_string(),
            chosen: None,
            candidates: scored,
        };
    }

    if let Some(second) = scored.get(1) {
        if top.score - second.score < AMBIGUITY_MARGIN {
            return Ranked {
                state: "needs_review".to_string(),
                confidence: top.score,
                reason: "ambiguous candidates".to_string(),
                chosen: None,
                candidates: scored,
            };
        }
    }

    Ranked {
        state: "matched".to_string(),
        confidence: top.score,
        reason: format!("matched by {}", top.candidate.matched_by),
        chosen: Some(top.candidate.clone()),
        candidates: scored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(id: &str, kind: &str, year: Option<i64>, base: f64, matched_by: &str) -> Candidate {
        Candidate {
            title_id: id.to_string(),
            kind: kind.to_string(),
            title_en: format!("Title {id}"),
            year,
            base_score: base,
            matched_by: matched_by.to_string(),
            ..Default::default()
        }
    }

    #[test]
    fn intelligence_external_id_cannot_override_kind() {
        let result = evaluate(&RankRequest { kind: Some("series".into()), ..Default::default() },
            vec![candidate("A","movie",Some(2022),1.0,"tmdb_id")]);
        assert_eq!(result.state,"needs_review");
        assert!(result.chosen.is_none());
    }

    #[test]
    fn exact_title_and_year_is_matched() {
        let ranked = evaluate(
            &RankRequest {
                title_norm: "verity".to_string(),
                year: Some(2026),
                kind: Some("movie".to_string()),
                ..Default::default()
            },
            vec![candidate("t1", "movie", Some(2026), 0.95, "title_en_norm")],
        );
        assert_eq!(ranked.state, "matched");
        assert!(ranked.confidence >= MATCH_THRESHOLD);
        assert_eq!(ranked.chosen.unwrap().title_id, "t1");
    }

    #[test]
    fn wrong_year_drops_below_threshold() {
        let ranked = evaluate(
            &RankRequest {
                title_norm: "verity".to_string(),
                year: Some(2024),
                ..Default::default()
            },
            vec![candidate("t1", "movie", Some(2026), 0.95, "title_en_norm")],
        );
        assert_eq!(ranked.state, "needs_review");
        assert!(ranked.chosen.is_none());
    }

    #[test]
    fn two_close_titles_need_review() {
        let ranked = evaluate(
            &RankRequest {
                title_norm: "the thing".to_string(),
                year: Some(1982),
                ..Default::default()
            },
            vec![
                candidate("t1", "movie", Some(1982), 0.95, "title_en_norm"),
                candidate("t2", "movie", Some(1982), 0.93, "title_fa"),
            ],
        );
        assert_eq!(ranked.state, "needs_review");
        assert_eq!(ranked.reason, "ambiguous candidates");
        assert!(ranked.chosen.is_none());
    }

    #[test]
    fn external_id_is_trusted_when_unique() {
        let ranked = evaluate(
            &RankRequest::default(),
            vec![candidate("t1", "series", Some(2008), 0.80, "imdb_id")],
        );
        assert_eq!(ranked.state, "matched");
        assert_eq!(ranked.confidence, 1.0);
    }

    #[test]
    fn no_candidates_is_unmatched() {
        let ranked = evaluate(&RankRequest::default(), Vec::new());
        assert_eq!(ranked.state, "unmatched");
        assert!(ranked.chosen.is_none());
    }
}
