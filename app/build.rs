use std::env;

fn main() {
    // Forward the linker arguments selected by lightforest-compute.
    for key in ["CUDA", "RPATH", "DEBUG_RPATH"] {
        if let Ok(arg) = env::var(format!("DEP_LIGHTFOREST_COMPUTE_{key}")) {
            println!("cargo:rustc-link-arg={arg}");
        }
    }
}
