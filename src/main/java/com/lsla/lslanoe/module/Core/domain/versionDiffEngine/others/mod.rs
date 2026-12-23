// 支撑包 : 为 versionDiffEngine::cmpDiff 发挥作用的结果模型与变更类型 .

#[path = "chunkDelta.rs"]
mod chunkDeltaModule;
pub use chunkDeltaModule::chunkDelta;
#[path = "contentChange.rs"]
mod contentChangeModule;
pub use contentChangeModule::contentBasis;
pub use contentChangeModule::contentChange;
#[path = "diffSummary.rs"]
mod diffSummaryModule;
pub use diffSummaryModule::diffSummary;
#[path = "fileDiff.rs"]
mod fileDiffModule;
pub use fileDiffModule::fileDiff;
pub use fileDiffModule::fileOperation;
pub use fileDiffModule::moveKind;
#[path = "folderDiff.rs"]
mod folderDiffModule;
pub use folderDiffModule::folderChangeKind;
pub use folderDiffModule::folderDiff;
#[path = "metadataChange.rs"]
mod metadataChangeModule;
pub use metadataChangeModule::metadataChange;
#[path = "versionDiff.rs"]
mod versionDiffModule;
pub use versionDiffModule::versionDiff;
