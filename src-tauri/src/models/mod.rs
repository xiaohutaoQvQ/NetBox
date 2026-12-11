pub mod automation;
pub mod storage;
pub mod transport;
pub mod updater;

pub use automation::{AutoReplyRule, CustomMacroVar, LocalAddressInfo, MatchMode, ReplyScope};
pub use storage::{
    AppStorageSnapshot, ExportBundle, ImportFileResult, SessionSummary, StoredProfile,
    StoredSendItem,
};
pub use transport::{
    resolve_framing, ConnectionState, Direction, FrameRecord, FrameStrategy, KernelEvent,
    LoopTaskRequest, OpenConnectionRequest, PeerClientInfo, PortInfo, SendPayloadRequest,
    SequenceStep, SequenceTaskRequest, SerialParams, SerialParity, TcpClientParams,
    TcpServerParams, TextEncoding, TransportKind, UdpParams, APP_VERSION, DEFAULT_IDLE_MS,
    MAX_FRAME_BYTES, MIN_IDLE_MS,
};
pub use updater::{
    github_releases_page, github_repo_url, DataOverview, UpdateCheckResult, UpdateInstallResult,
    UpdateProgressEvent, GITHUB_REPO,
};
