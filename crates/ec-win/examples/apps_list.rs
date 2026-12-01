//! Prints what the Start launcher would list.
fn main() {
    // SAFETY: COM for this thread.
    let _ = unsafe {
        windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        )
    };
    let t = std::time::Instant::now();
    let apps = ec_win::apps::all_apps();
    println!("{} apps in {:?}", apps.len(), t.elapsed());
    for (n, p) in apps.iter().take(400) {
        println!("{n}  |  {p}");
    }
    let t = std::time::Instant::now();
    let ok = apps
        .iter()
        .take(20)
        .filter(|(_, p)| ec_win::apps::icon(p, 64).is_some())
        .count();
    println!("icons {ok}/20 in {:?}", t.elapsed());
}
