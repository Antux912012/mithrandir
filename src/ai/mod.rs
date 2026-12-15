pub mod safety;
pub mod agent_bridge;
pub mod local_servers;
pub mod client;
pub mod optimizer;
pub mod elrond;
pub mod manager;

pub use safety::SafetyGuard;
pub use agent_bridge::{LocalAgentBridge, LocalAgentStatus};
pub use local_servers::{LocalServerDetector, LocalServerStatus};
pub use client::{AIClient, ChatMessage, ChatResponse};
pub use optimizer::{AIOptimizerEngine, OptimizationRecommendation, OptimizationReport};
pub use elrond::{
    ElrondComputeMode, ElrondEngineController, ElrondHardwareProbe, ElrondHardwareProbeResult,
    ElrondHardwareTier, ElrondOptimizer, ElrondVulkanDevice,
};
pub use manager::{
    AiAgentRole, AiEngineManager, AiProfile, AiTaskRecord, AiTaskStatus, OrcaRuntimeStatus,
};
