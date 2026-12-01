//! `cargo run -p ec-win --example glass_probe -- <hwnd> <0-4> [extend]`:
//! applies a backdrop to one window, waits 6 s, reverts.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let hwnd: isize = a[1].parse().expect("hwnd");
    let kind = match a[2].as_str() {
        "2" => ec_win::glass::Backdrop::Mica,
        "4" => ec_win::glass::Backdrop::Tabbed,
        _ => ec_win::glass::Backdrop::Acrylic,
    };
    let ok = ec_win::glass::apply(hwnd, kind, true, a.iter().any(|x| x == "extend"));
    println!("applied: {ok}");
    std::thread::sleep(std::time::Duration::from_secs(6));
    ec_win::glass::revert(hwnd);
    println!("reverted");
}
