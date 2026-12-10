// No external dependencies. Confirms Rust can link a Windows system import.
#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcessId() -> u32;
}

fn main() {
    #[cfg(windows)]
    assert!(unsafe { GetCurrentProcessId() } > 0);
    println!("PASS: Rust MSVC compilation, executable launch, and Windows system linkage");
}
