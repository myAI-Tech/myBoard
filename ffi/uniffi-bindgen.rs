//! UniFFI's bindings generator, built from this workspace so its version always matches the
//! `uniffi` crate the library uses. `shells/ios/build-core.sh` runs it to write the Swift side.
fn main() {
    uniffi::uniffi_bindgen_main()
}
