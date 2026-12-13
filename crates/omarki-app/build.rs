fn main() {
    println!("cargo:rerun-if-changed=../../design-system/tokens/tokens.json");
    println!("cargo:rerun-if-changed=../../design-system/src/fonts");
}
