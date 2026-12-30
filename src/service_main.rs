#![windows_subsystem = "windows"]
// This executable has no interactive mode, arguments, or user-supplied module paths.
fn main() {
    seeberg_temps::sensor::serve();
}
