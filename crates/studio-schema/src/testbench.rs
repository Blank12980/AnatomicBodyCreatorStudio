use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::SchemaError;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize)]
pub enum StageId {
    M0,
    M1,
    M2,
    M3,
    M4,
    M5,
    M6,
    M7,
}

impl StageId {
    pub const ALL: [Self; 8] = [
        Self::M0,
        Self::M1,
        Self::M2,
        Self::M3,
        Self::M4,
        Self::M5,
        Self::M6,
        Self::M7,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::M0 => "M0",
            Self::M1 => "M1",
            Self::M2 => "M2",
            Self::M3 => "M3",
            Self::M4 => "M4",
            Self::M5 => "M5",
            Self::M6 => "M6",
            Self::M7 => "M7",
        }
    }

    #[must_use]
    pub const fn order(self) -> usize {
        match self {
            Self::M0 => 0,
            Self::M1 => 1,
            Self::M2 => 2,
            Self::M3 => 3,
            Self::M4 => 4,
            Self::M5 => 5,
            Self::M6 => 6,
            Self::M7 => 7,
        }
    }
}

impl fmt::Display for StageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StageId {
    type Err = SchemaError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "M0" => Ok(Self::M0),
            "M1" => Ok(Self::M1),
            "M2" => Ok(Self::M2),
            "M3" => Ok(Self::M3),
            "M4" => Ok(Self::M4),
            "M5" => Ok(Self::M5),
            "M6" => Ok(Self::M6),
            "M7" => Ok(Self::M7),
            other => Err(SchemaError::UnknownStageId(other.to_owned())),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum StageImplStatus {
    ReadyForQa,
    Planned,
    InProgress,
    Verified,
}

impl StageImplStatus {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::ReadyForQa => "Готов к проверке",
            Self::Planned => "Запланирован",
            Self::InProgress => "В работе",
            Self::Verified => "Принят",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum RequirementCategory {
    Architecture,
    Functional,
    VisualUx,
    Performance,
    PhysicsAnatomy,
    ExportDcc,
}

impl RequirementCategory {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Architecture => "Архитектура",
            Self::Functional => "Функционал",
            Self::VisualUx => "Визуал / UX",
            Self::Performance => "Производительность",
            Self::PhysicsAnatomy => "Анатомия и физика",
            Self::ExportDcc => "Экспорт / DCC",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum VerificationMethod {
    Automated,
    InteractiveUser,
    HybridAutomatedAndUser,
    BlenderMcpExternal,
}

impl VerificationMethod {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Automated => "Авто",
            Self::InteractiveUser => "Вручную",
            Self::HybridAutomatedAndUser => "Авто + вручную",
            Self::BlenderMcpExternal => "Blender MCP",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum BlenderMcpRole {
    NotNeeded,
    Optional,
    Recommended,
    Critical,
}

impl BlenderMcpRole {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::NotNeeded => "Не нужен",
            Self::Optional => "Опционально",
            Self::Recommended => "Рекомендован",
            Self::Critical => "Критически полезен",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementSpec {
    pub id: String,
    pub title: String,
    pub category: RequirementCategory,
    pub mandatory: bool,
    pub method: VerificationMethod,
    pub target_metric: String,
    pub acceptance_criteria: String,
    pub user_steps: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutomatedCheckSpec {
    pub id: String,
    pub title: String,
    pub description: String,
    pub requires_gpu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlenderMcpGuide {
    pub role: BlenderMcpRole,
    pub rationale: String,
    pub protocol_steps: Vec<String>,
    pub suggested_prompt: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSpec {
    pub id: StageId,
    pub title: String,
    pub goal: String,
    pub impl_status: StageImplStatus,
    pub crates: Vec<String>,
    pub ux_stage_ref: String,
    pub depends_on: Vec<StageId>,
    pub entry_criteria: Vec<String>,
    pub exit_criteria: Vec<String>,
    pub automated_checks: Vec<AutomatedCheckSpec>,
    pub requirements: Vec<RequirementSpec>,
    pub blender_mcp: BlenderMcpGuide,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestbenchManifest {
    pub schema_version: u32,
    pub project_name: String,
    pub mvp_focus: String,
    pub stages: Vec<StageSpec>,
}

impl TestbenchManifest {
    pub fn validate(&self) -> Result<(), SchemaError> {
        let mut seen_stages = BTreeSet::new();
        let mut seen_reqs = BTreeSet::new();
        let mut seen_checks = BTreeSet::new();

        for stage in &self.stages {
            if !seen_stages.insert(stage.id) {
                return Err(SchemaError::DuplicateStageId(stage.id.as_str().to_owned()));
            }
            if stage.title.trim().is_empty() {
                return Err(SchemaError::EmptyField {
                    stage: stage.id.as_str().to_owned(),
                    field: "title".to_owned(),
                });
            }
            if stage.goal.trim().is_empty() {
                return Err(SchemaError::EmptyField {
                    stage: stage.id.as_str().to_owned(),
                    field: "goal".to_owned(),
                });
            }
            if stage.entry_criteria.is_empty() {
                return Err(SchemaError::EmptyField {
                    stage: stage.id.as_str().to_owned(),
                    field: "entry_criteria".to_owned(),
                });
            }
            if stage.exit_criteria.is_empty() {
                return Err(SchemaError::EmptyField {
                    stage: stage.id.as_str().to_owned(),
                    field: "exit_criteria".to_owned(),
                });
            }
            if stage.requirements.is_empty() {
                return Err(SchemaError::EmptyField {
                    stage: stage.id.as_str().to_owned(),
                    field: "requirements".to_owned(),
                });
            }
            if stage.automated_checks.is_empty() {
                return Err(SchemaError::EmptyField {
                    stage: stage.id.as_str().to_owned(),
                    field: "automated_checks".to_owned(),
                });
            }
            for check in &stage.automated_checks {
                if check.id.trim().is_empty() {
                    return Err(SchemaError::EmptyField {
                        stage: stage.id.as_str().to_owned(),
                        field: "automated_checks.id".to_owned(),
                    });
                }
                if !seen_checks.insert(check.id.clone()) {
                    return Err(SchemaError::DuplicateCheckId(check.id.clone()));
                }
            }
            for req in &stage.requirements {
                if req.id.trim().is_empty() {
                    return Err(SchemaError::EmptyField {
                        stage: stage.id.as_str().to_owned(),
                        field: "requirements.id".to_owned(),
                    });
                }
                if req.acceptance_criteria.trim().is_empty() {
                    return Err(SchemaError::EmptyField {
                        stage: stage.id.as_str().to_owned(),
                        field: format!("requirements[{}].acceptance_criteria", req.id),
                    });
                }
                if req.user_steps.is_empty() {
                    return Err(SchemaError::EmptyField {
                        stage: stage.id.as_str().to_owned(),
                        field: format!("requirements[{}].user_steps", req.id),
                    });
                }
                if !seen_reqs.insert(req.id.clone()) {
                    return Err(SchemaError::DuplicateRequirementId(req.id.clone()));
                }
            }
        }

        let missing: Vec<String> = StageId::ALL
            .iter()
            .filter(|id| !seen_stages.contains(id))
            .map(|id| id.as_str().to_owned())
            .collect();
        if !missing.is_empty() {
            return Err(SchemaError::MissingStages(missing));
        }

        // Validate depends_on references and acyclicity via Kahn's topological sort.
        let mut indegree: BTreeMap<StageId, usize> = BTreeMap::new();
        let mut adjacency: BTreeMap<StageId, Vec<StageId>> = BTreeMap::new();
        for stage in &self.stages {
            indegree.entry(stage.id).or_insert(0);
            adjacency.entry(stage.id).or_default();
        }
        for stage in &self.stages {
            for dep in &stage.depends_on {
                if !seen_stages.contains(dep) {
                    return Err(SchemaError::UnknownDependency {
                        stage: stage.id.as_str().to_owned(),
                        dependency: dep.as_str().to_owned(),
                    });
                }
                adjacency.entry(*dep).or_default().push(stage.id);
                *indegree.entry(stage.id).or_insert(0) += 1;
            }
        }

        let mut queue: VecDeque<StageId> = indegree
            .iter()
            .filter(|(_, deg)| **deg == 0)
            .map(|(id, _)| *id)
            .collect();
        let mut visited = 0usize;
        while let Some(node) = queue.pop_front() {
            visited += 1;
            if let Some(neighbors) = adjacency.get(&node) {
                for next in neighbors {
                    if let Some(deg) = indegree.get_mut(next) {
                        *deg -= 1;
                        if *deg == 0 {
                            queue.push_back(*next);
                        }
                    }
                }
            }
        }
        if visited != self.stages.len() {
            let cycle_node = indegree
                .into_iter()
                .find(|(_, deg)| *deg > 0)
                .map_or_else(|| "unknown".to_owned(), |(id, _)| id.as_str().to_owned());
            return Err(SchemaError::StageCycle(cycle_node));
        }

        Ok(())
    }

    #[must_use]
    pub fn stage(&self, id: StageId) -> Option<&StageSpec> {
        self.stages.iter().find(|s| s.id == id)
    }
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub enum UserVerdict {
    #[default]
    Pending,
    Pass,
    Fail,
    Blocked,
}

impl UserVerdict {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Pending => "Ожидает",
            Self::Pass => "Принято",
            Self::Fail => "Отклонено",
            Self::Blocked => "Блокер",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequirementSignoff {
    pub verdict: UserVerdict,
    pub notes: String,
    pub updated_at: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageSignoffReport {
    pub schema_version: u32,
    pub updated_at: String,
    pub requirement_signoffs: BTreeMap<String, RequirementSignoff>,
}

impl Default for StageSignoffReport {
    fn default() -> Self {
        Self {
            schema_version: 1,
            updated_at: String::new(),
            requirement_signoffs: BTreeMap::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum CheckExecutionStatus {
    Passed,
    Failed,
    Skipped,
    NotImplemented,
}

impl CheckExecutionStatus {
    #[must_use]
    pub const fn label_ru(self) -> &'static str {
        match self {
            Self::Passed => "PASS",
            Self::Failed => "FAIL",
            Self::Skipped => "SKIP",
            Self::NotImplemented => "TODO",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CheckResultSummary {
    pub stage_id: StageId,
    pub check_id: String,
    pub title: String,
    pub status: CheckExecutionStatus,
    pub duration_ms: f64,
    pub details: String,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct StageGateSummary {
    pub total_reqs: usize,
    pub mandatory_reqs: usize,
    pub passed_reqs: usize,
    pub failed_reqs: usize,
    pub blocked_reqs: usize,
    pub pending_reqs: usize,
    pub auto_passed: usize,
    pub auto_failed: usize,
    pub auto_total: usize,
}

impl StageGateSummary {
    #[must_use]
    pub fn compute(
        stage: &StageSpec,
        signoff: &StageSignoffReport,
        checks: &[CheckResultSummary],
    ) -> Self {
        let mut s = Self {
            total_reqs: stage.requirements.len(),
            mandatory_reqs: stage.requirements.iter().filter(|r| r.mandatory).count(),
            auto_total: stage.automated_checks.len(),
            ..Self::default()
        };
        for req in &stage.requirements {
            let verdict = signoff
                .requirement_signoffs
                .get(&req.id)
                .map_or(UserVerdict::Pending, |r| r.verdict);
            match verdict {
                UserVerdict::Pass => s.passed_reqs += 1,
                UserVerdict::Fail => s.failed_reqs += 1,
                UserVerdict::Blocked => s.blocked_reqs += 1,
                UserVerdict::Pending => s.pending_reqs += 1,
            }
        }
        for c in checks.iter().filter(|c| c.stage_id == stage.id) {
            match c.status {
                CheckExecutionStatus::Passed => s.auto_passed += 1,
                CheckExecutionStatus::Failed => s.auto_failed += 1,
                CheckExecutionStatus::Skipped | CheckExecutionStatus::NotImplemented => {}
            }
        }
        s
    }

    #[must_use]
    pub const fn user_ready_ratio(&self) -> f32 {
        if self.total_reqs == 0 {
            0.0
        } else {
            self.passed_reqs as f32 / self.total_reqs as f32
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> TestbenchManifest {
        let stages = StageId::ALL
            .iter()
            .enumerate()
            .map(|(i, id)| StageSpec {
                id: *id,
                title: format!("Stage {id}"),
                goal: "Verify stage".to_owned(),
                impl_status: if i == 0 {
                    StageImplStatus::ReadyForQa
                } else {
                    StageImplStatus::Planned
                },
                crates: vec!["studio-math".to_owned()],
                ux_stage_ref: "UX".to_owned(),
                depends_on: if i == 0 {
                    vec![]
                } else {
                    vec![StageId::ALL[i - 1]]
                },
                entry_criteria: vec!["entry".to_owned()],
                exit_criteria: vec!["exit".to_owned()],
                automated_checks: vec![AutomatedCheckSpec {
                    id: format!("{id}-A1"),
                    title: "check".to_owned(),
                    description: "desc".to_owned(),
                    requires_gpu: false,
                }],
                requirements: vec![RequirementSpec {
                    id: format!("{id}-R1"),
                    title: "req".to_owned(),
                    category: RequirementCategory::Architecture,
                    mandatory: true,
                    method: VerificationMethod::Automated,
                    target_metric: "0 errors".to_owned(),
                    acceptance_criteria: "passes".to_owned(),
                    user_steps: vec!["run".to_owned()],
                }],
                blender_mcp: BlenderMcpGuide {
                    role: BlenderMcpRole::NotNeeded,
                    rationale: "n/a".to_owned(),
                    protocol_steps: vec![],
                    suggested_prompt: String::new(),
                },
            })
            .collect();

        TestbenchManifest {
            schema_version: 1,
            project_name: "AnatomicBodyCreatorStudio".to_owned(),
            mvp_focus: "Anime".to_owned(),
            stages,
        }
    }

    #[test]
    fn valid_manifest_passes_and_roundtrips_ron_json() {
        let m = sample_manifest();
        m.validate().unwrap();
        let ron_text = ron::to_string(&m).unwrap();
        let decoded: TestbenchManifest = ron::from_str(&ron_text).unwrap();
        assert_eq!(decoded, m);

        let json_text = serde_json::to_string(&StageSignoffReport::default()).unwrap();
        let decoded_sig: StageSignoffReport = serde_json::from_str(&json_text).unwrap();
        assert_eq!(decoded_sig, StageSignoffReport::default());
    }

    #[test]
    fn validator_catches_duplicates_empty_criteria_and_cycles() {
        let mut m = sample_manifest();
        m.stages[1].requirements[0].id = "M0-R1".to_owned();
        assert!(matches!(
            m.validate(),
            Err(SchemaError::DuplicateRequirementId(_))
        ));

        let mut m2 = sample_manifest();
        m2.stages[0].exit_criteria.clear();
        assert!(matches!(m2.validate(), Err(SchemaError::EmptyField { .. })));

        let mut m3 = sample_manifest();
        m3.stages[0].depends_on = vec![StageId::M1];
        assert!(matches!(m3.validate(), Err(SchemaError::StageCycle(_))));
    }
}
