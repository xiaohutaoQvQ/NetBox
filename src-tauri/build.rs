fn main() {
    println!("cargo:rerun-if-env-changed=NETBOX_GITHUB_REPO");
    tauri_build::build()
}
