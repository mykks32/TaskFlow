//! Build script that generates the tonic/prost code for `proto/*.proto`.

/// Compiles the user and task protos into server and client code under `OUT_DIR`.
///
/// # Errors
/// Fails if `protoc` is missing or a proto file does not compile.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile_protos(&["proto/user.proto", "proto/task.proto"], &["proto"])?;
    // Re-run codegen whenever any proto file changes.
    println!("cargo:rerun-if-changed=proto");
    Ok(())
}
