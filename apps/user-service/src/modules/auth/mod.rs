//! Auth module — password hashing and JWT issuing/verification.

/// JWT signing and verification.
pub mod jwt;
/// Argon2 password hashing and verification.
pub mod password;
/// Facade combining password and JWT operations.
pub mod service;

/// Re-export of the module's public provider.
pub use service::AuthService;
