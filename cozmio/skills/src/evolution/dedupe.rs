use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::types::SkillIndexEntry;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkillDedupeReason {
    SameHash,
    SlugTokenOverlap,
    SharedTag,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillDedupeCandidate {
    pub left_skill_id: String,
    pub right_skill_id: String,
    pub reasons: Vec<SkillDedupeReason>,
    pub evidence_refs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillMergeProposal {
    pub proposal_id: String,
    pub candidate: SkillDedupeCandidate,
    pub proposed_markdown: String,
    pub original_skill_refs: Vec<String>,
}

pub trait SkillMergeAdapter {
    fn propose_merge(&self, candidate: &SkillDedupeCandidate)
        -> Result<SkillMergeProposal, String>;
}

#[derive(Debug, Clone, Default)]
pub struct FixtureSkillMergeAdapter;

impl SkillMergeAdapter for FixtureSkillMergeAdapter {
    fn propose_merge(
        &self,
        candidate: &SkillDedupeCandidate,
    ) -> Result<SkillMergeProposal, String> {
        Ok(SkillMergeProposal {
            proposal_id: format!(
                "merge-{}-{}",
                candidate.left_skill_id, candidate.right_skill_id
            ),
            candidate: candidate.clone(),
            proposed_markdown: format!(
                "# Merge Review\n\nReview `{}` and `{}` together before applying any change.\n",
                candidate.left_skill_id, candidate.right_skill_id
            ),
            original_skill_refs: vec![
                format!("skill:{}", candidate.left_skill_id),
                format!("skill:{}", candidate.right_skill_id),
            ],
        })
    }
}

pub fn find_dedupe_candidates(entries: &[SkillIndexEntry]) -> Vec<SkillDedupeCandidate> {
    let mut candidates = Vec::new();
    for (left_index, left) in entries.iter().enumerate() {
        for right in entries.iter().skip(left_index + 1) {
            let mut reasons = Vec::new();
            if left.current_hash == right.current_hash {
                reasons.push(SkillDedupeReason::SameHash);
            }
            if slug_token_overlap(left.skill_id.as_str(), right.skill_id.as_str()) {
                reasons.push(SkillDedupeReason::SlugTokenOverlap);
            }
            if shared_tag(&left.tags, &right.tags) {
                reasons.push(SkillDedupeReason::SharedTag);
            }
            if reasons.is_empty() {
                continue;
            }
            candidates.push(SkillDedupeCandidate {
                left_skill_id: left.skill_id.as_str().to_string(),
                right_skill_id: right.skill_id.as_str().to_string(),
                reasons,
                evidence_refs: vec![
                    format!("skill-index:{}", left.relative_path),
                    format!("skill-index:{}", right.relative_path),
                ],
            });
        }
    }
    candidates
}

pub fn build_merge_proposals(
    candidates: &[SkillDedupeCandidate],
    adapter: &dyn SkillMergeAdapter,
) -> Result<Vec<SkillMergeProposal>, String> {
    candidates
        .iter()
        .map(|candidate| adapter.propose_merge(candidate))
        .collect()
}

fn slug_token_overlap(left: &str, right: &str) -> bool {
    let left_tokens = slug_tokens(left);
    let right_tokens = slug_tokens(right);
    left_tokens
        .iter()
        .any(|token| token.len() >= 4 && right_tokens.contains(token))
}

fn slug_tokens(slug: &str) -> BTreeSet<String> {
    slug.split(['-', '_'])
        .filter(|token| !token.is_empty())
        .map(|token| token.to_ascii_lowercase())
        .collect()
}

fn shared_tag(left: &[String], right: &[String]) -> bool {
    let left = left
        .iter()
        .map(|tag| tag.to_ascii_lowercase())
        .collect::<BTreeSet<_>>();
    right
        .iter()
        .map(|tag| tag.to_ascii_lowercase())
        .any(|tag| left.contains(&tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(slug: &str, hash: &str, tags: Vec<&str>) -> SkillIndexEntry {
        SkillIndexEntry {
            schema_version: super::super::schemas::SKILL_INDEX_SCHEMA_VERSION,
            skill_id: super::super::types::SkillId::new(slug),
            root_kind: super::super::types::SkillRootKind::UserRuntime,
            display_name: slug.to_string(),
            description: None,
            relative_path: format!("memory/skills/{slug}/SKILL.md"),
            size_bytes: 128,
            updated_at: "2026-06-21T00:00:00Z".to_string(),
            lifecycle: super::super::types::SkillLifecycle::Active,
            pinned: false,
            last_used_at: None,
            use_count: 0,
            view_count: 0,
            source_status: super::super::types::SkillSourceStatus::Available,
            current_hash: hash.to_string(),
            tags: tags.into_iter().map(ToString::to_string).collect(),
        }
    }

    #[test]
    fn dedupe_returns_candidates_without_selecting_winner() {
        let entries = vec![
            entry("build-check", "hash-a", vec!["rust"]),
            entry("build-review", "hash-b", vec!["rust"]),
            entry("deploy-note", "hash-c", vec!["deploy"]),
        ];

        let candidates = find_dedupe_candidates(&entries);

        assert_eq!(candidates.len(), 1);
        assert_eq!(candidates[0].left_skill_id, "build-check");
        assert_eq!(candidates[0].right_skill_id, "build-review");
        assert!(candidates[0]
            .reasons
            .contains(&SkillDedupeReason::SlugTokenOverlap));
        assert!(candidates[0]
            .reasons
            .contains(&SkillDedupeReason::SharedTag));
    }

    #[test]
    fn merge_proposal_preserves_original_refs() {
        let candidate = SkillDedupeCandidate {
            left_skill_id: "alpha".to_string(),
            right_skill_id: "beta".to_string(),
            reasons: vec![SkillDedupeReason::SameHash],
            evidence_refs: vec![
                "skill-index:alpha".to_string(),
                "skill-index:beta".to_string(),
            ],
        };

        let proposals = build_merge_proposals(&[candidate], &FixtureSkillMergeAdapter).unwrap();

        assert_eq!(proposals.len(), 1);
        assert_eq!(
            proposals[0].original_skill_refs,
            vec!["skill:alpha".to_string(), "skill:beta".to_string()]
        );
    }
}
