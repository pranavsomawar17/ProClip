pub mod config;
pub mod error;
pub mod imgutil;
pub mod ipc;
pub mod model;
pub mod paste;
pub mod sensitive;
pub mod store;
pub mod wayland;

pub use config::Config;
pub use error::{ProClipError, Result};
pub use ipc::{IpcRequest, IpcResponse};
pub use model::{
    ClipboardEntry, EntryKind, EntrySummary, Expansion, InsertOutcome, ListFilter, PasteBackend,
    StoreStats,
};
pub use store::Store;
