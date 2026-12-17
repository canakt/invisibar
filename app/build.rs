#[path = "../build/resources.rs"]
mod resources;

fn main() {
    let object = resources::build("invisibar.exe", Some("../assets/invisibar.ico"), Some("invisibar.manifest"));
    println!("cargo:rustc-link-arg-bins={}", object.display());
}
