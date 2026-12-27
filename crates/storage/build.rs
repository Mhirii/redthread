//! Without this, cargo doesn't notice a new migration file.

fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
