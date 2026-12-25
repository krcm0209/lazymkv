fn main() {
    let code = lazymkv_menu_launch::run(std::env::args_os().skip(1).collect(), &mut std::io::stdout());
    std::process::exit(code);
}
