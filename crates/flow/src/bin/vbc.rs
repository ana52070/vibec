fn main() {
    std::process::exit(vibec_flow::cli(std::env::args().skip(1).collect()));
}
