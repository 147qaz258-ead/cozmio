use std::sync::Arc;

use crate::error::MemoryError;

pub trait EmbeddingProvider: Send + Sync {
    fn embed(&self, text: &str) -> Result<Vec<f32>, MemoryError>;
    fn dimension(&self) -> usize;
    fn is_available(&self) -> bool;
    fn is_compiled(&self) -> bool {
        true
    }
    fn unavailable_reason(&self) -> Option<&str> {
        None
    }
    fn model_name(&self) -> &str {
        "unknown"
    }
    fn provider_name(&self) -> &str;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderType {
    FastEmbed,
    Mock,
    Disabled,
}

/// Try to create a provider in priority order:
/// 1. FastEmbed (if available and compiles)
/// 2. Mock (for testing)
/// 3. Disabled (if nothing else works)
pub fn create_provider(
    provider_type: ProviderType,
) -> Result<Arc<dyn EmbeddingProvider>, MemoryError> {
    match provider_type {
        ProviderType::FastEmbed => {
            let fp = crate::embed_fastreembed::FastEmbedProvider::new()?;
            Ok(Arc::new(fp))
        }
        ProviderType::Mock => Ok(Arc::new(crate::embed_mock::MockProvider::new(384))),
        ProviderType::Disabled => Ok(Arc::new(crate::embed_disabled::DisabledProvider)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fastembed_provider_reports_compile_availability_and_model_facts() {
        let provider = create_provider(ProviderType::FastEmbed).unwrap();

        assert_eq!(provider.model_name(), "fastembed-default");
        assert_eq!(provider.dimension(), 384);
        assert_eq!(provider.is_compiled(), cfg!(feature = "fastembed"));

        if !cfg!(feature = "fastembed") {
            assert!(!provider.is_available());
            assert_eq!(
                provider.unavailable_reason(),
                Some("fastembed_feature_not_compiled")
            );
        }
    }
}
