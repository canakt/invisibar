#[path = "../build/resources.rs"]
mod resources;

fn main() {
    let object = resources::build("invisibar_hook.dll", None, None);
    println!("cargo:rustc-link-arg-cdylib={}", object.display());
}
