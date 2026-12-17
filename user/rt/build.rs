//! Programs are linked with `user/user.ld`, passed by the build tool:
//! relink them when it changes.

fn main() {
    println!("cargo:rerun-if-changed=../user.ld");
}
