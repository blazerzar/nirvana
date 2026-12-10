#![cfg_attr(coverage_nightly, feature(coverage_attribute))]

mod config;
mod domain;
mod errors;
mod integration;
mod ipc;
mod logging;
#[cfg(feature = "test-support")]
pub mod mock;
mod paths;
mod secrets;
mod service;
mod storage;

pub use config::{IdleConfig, IdleMethod, Renderer, Theme};
pub use domain::*;
pub use errors::{DomainError, NirvanaError};
pub use integration::IntegrationError;
pub use logging::file_layer;
pub use secrets::{SecretError, selectable_stores};
pub use service::Nirvana;
#[cfg(feature = "test-support")]
pub use service::test_service::{TestConnection, TestService};
