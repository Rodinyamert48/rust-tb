//! CI teshis araci: kopruyu yukler, kural/accent dener, agaci dokumler.
#![allow(dead_code)]
#[path = "../config.rs"]
mod config;
#[path = "../taskbar.rs"]
mod taskbar;
#[path = "../util.rs"]
mod util;
#[path = "../xaml.rs"]
mod xaml;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a[0].as_str() {
        "inject" => println!("inject hr={:08x} dll={:?}", xaml::inject(), xaml::dll_path()),
        "rules" => println!("rules {:?}", xaml::command(1, &std::fs::read_to_string(&a[1]).unwrap())),
        "dump" => println!("dump {:?}", xaml::command(2, &a[1])),
        "props" => println!("props {:?}", xaml::command(3, &format!("{}\t{}", a[1], a[2]))),
        "accent" => {
            let c = u32::from_str_radix(&a[2], 16).unwrap();
            for t in taskbar::find_taskbars() {
                taskbar::set_accent(t, a[1].parse().unwrap(), c);
            }
        }
        _ => {}
    }
}
