#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

pub mod adapters;
pub mod ai_workflows;
pub mod approvals;
pub mod biz;
pub mod bus;
pub mod bus_ext;
pub mod bus_live;
pub mod bus_v10;
pub mod chats;
pub mod config;
pub mod devcraft;
pub mod distiller;
pub mod error;
pub mod incoming;
pub mod listeners;
pub mod llm;
pub mod migrate;
pub mod model;
pub mod needs_me;
pub mod notify;
pub mod rules_engine;
pub mod sanitize;
pub mod secrets;
pub mod skills;
pub mod store;
pub mod templates;
pub mod watcher;
pub mod webhook;
pub mod webhook_sig;

pub use bus::{CommsEngine, APP_VERSION};
pub use config::CommsConfig;
pub use error::{CommsError, CommsResult};
pub use model::AdapterKind;
pub use store::CommsStore;
