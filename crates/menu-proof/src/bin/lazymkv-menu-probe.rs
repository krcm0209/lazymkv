fn main() {
    // Nothing may reach standard error: a panic's message is dropped (the probe then prints its own `q=panic` line).
    std::panic::set_hook(Box::new(|_| {}));
    let mut out = lazymkv_menu_proof::probe_output();
    let code = lazymkv_menu_proof::probe_main(std::env::args_os().skip(1).collect(), &mut *out);
    std::process::exit(code);
}
