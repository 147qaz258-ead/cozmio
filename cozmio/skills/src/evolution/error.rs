use std::fmt;

pub type SkillEvolutionResult<T> = Result<T, SkillEvolutionError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkillEvolutionError {
    InvalidSkillId(String),
    InvalidSchema(String),
}

impl fmt::Display for SkillEvolutionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSkillId(value) => write!(f, "invalid skill id: {value}"),
            Self::InvalidSchema(value) => write!(f, "invalid skill evolution schema: {value}"),
        }
    }
}

impl std::error::Error for SkillEvolutionError {}
