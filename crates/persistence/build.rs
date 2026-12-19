#![forbid(unsafe_code)]

fn main() {
    // sqlx::migrate! tracks existing files but not newly added migrations.
    println!("cargo:rerun-if-changed=../../migrations");
}
