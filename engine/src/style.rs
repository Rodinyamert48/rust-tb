//! Ayarlardan XAML kurallari uretir (bkz. xaml/src/lib.rs):
//! satir basina `secici \t ozellik \t deger`.
//! Varsayilan degerdeki ayar kural uretmez; boylece Windows'un kendi degeri kalir.

use crate::config::{Config, Key, Key::*};

pub const FONTS: [&str; 6] = ["Segoe UI Variable", "Segoe UI", "Consolas", "Bahnschrift", "Georgia", "Comic Sans MS"];

const CLOCK: &str = "SystemTray.DateTimeIconContent > ";

pub fn rules(c: &Config) -> String {
    let mut s = String::new();
    let mut add = |sel: &str, prop: &str, val: String| {
        s += &format!("{sel}\t{prop}\t{val}\n");
    };
    let changed = |k: Key| c.get(k) != k.default();
    let solid = |k: Key| format!("#FF{:06X}", c.color(k));
    let clear = || "#00000000".to_string();
    let gone = || "Collapsed".to_string();

    // Cam: 0 Windows, 1 saydam, 2 bulanik, 3 akrilik, 4 opak
    let (gc, ga) = (c.color(GlassColor), c.pct(GlassAlpha));
    let argb = |a: f32| format!("#{:02X}{gc:06X}", (a * 255.0) as u8);
    let acrylic = |tint: f32, lum: f32| {
        // Saydamlik efektleri kapaliysa FallbackColor kullanilir.
        format!(
            "@Windows.UI.Xaml.Media.AcrylicBrush;BackgroundSource=HostBackdrop;TintColor=#FF{gc:06X};TintOpacity={tint};TintLuminosityOpacity={lum};FallbackColor={}",
            argb(ga.max(0.3))
        )
    };
    let glass = match c.get(Glass) {
        1 => argb(ga),
        2 => acrylic(ga, 0.0),
        3 => acrylic(ga, 0.35 + ga * 0.6),
        _ => argb(1.0),
    };
    if c.get(Glass) != 0 {
        add("Taskbar.TaskbarBackground > Rectangle#BackgroundFill", "Fill", glass);
        if c.on(HideLine) {
            add("Taskbar.TaskbarBackground > Rectangle#BackgroundStroke", "Fill", clear());
            add("Taskbar.TaskbarFrame > Rectangle#ScreenEdgeStroke", "Fill", clear());
        }
    }
    if changed(IconSize) {
        for sel in ["Taskbar.TaskListButton > Image#Icon", "Taskbar.ExperienceToggleButton > AnimatedVisualPlayer#Icon"] {
            add(sel, "Width", c.get(IconSize).to_string());
            add(sel, "Height", c.get(IconSize).to_string());
        }
    }
    if changed(IconGap) {
        add("Taskbar.TaskListButton", "Margin", format!("{0},0,{0},0", c.get(IconGap) as f32 / 2.0));
    }
    if changed(IconOpacity) {
        add("Taskbar.TaskbarFrame > ItemsRepeater#TaskbarFrameRepeater", "Opacity", c.pct(IconOpacity).to_string());
    }
    for sel in ["Taskbar.TaskListButton > Border#BackgroundElement", "Taskbar.ExperienceToggleButton > Border#BackgroundElement"] {
        if changed(BtnRadius) {
            add(sel, "CornerRadius", c.get(BtnRadius).to_string());
        }
        if c.on(BtnFill) {
            add(sel, "Background", format!("#{:02X}{:06X}", (c.pct(BtnAlpha) * 255.0) as u8, c.color(BtnColor)));
        }
    }
    if c.on(IndOn) {
        let sel = "Rectangle#RunningIndicator";
        add(sel, "Fill", solid(IndColor));
        add(sel, "Width", c.get(IndWidth).to_string());
        add(sel, "Height", c.get(IndHeight).to_string());
        add(sel, "RadiusX", format!("{}", c.get(IndHeight) as f32 / 2.0));
        add(sel, "RadiusY", format!("{}", c.get(IndHeight) as f32 / 2.0));
    }
    if c.on(SearchClear) {
        let sel = "SearchUx.SearchUI.SearchBoxButton";
        // Zemin fircasini gorsel durumlar surekli yeniden yazar; opakligi ve
        // dugmenin yazi rengini ellemezler.
        add(&format!("{sel} > Border#BackgroundElement"), "Opacity", "0.25".into());
        add(sel, "Foreground", if c.on(TextOn) { solid(TextColor) } else { "#FFFFFFFF".into() });
        add(&format!("{sel} > TextBlock#SearchBoxTextBlock"), "Foreground", "~#FFFFFFFF".into());
    }
    if c.on(TextOn) {
        add("SystemTray.AdaptiveTextBlock > TextBlock#InnerTextBlock", "Foreground", solid(TextColor));
    }
    for t in ["TimeInnerTextBlock", "DateInnerTextBlock"] {
        let sel = format!("{CLOCK}TextBlock#{t}");
        if c.on(TextOn) {
            add(&sel, "Foreground", solid(TextColor));
        }
        if changed(ClockSize) {
            add(&sel, "FontSize", c.get(ClockSize).to_string());
        }
        if changed(ClockFont) {
            add(&sel, "FontFamily", FONTS[c.get(ClockFont) as usize].into());
        }
        if c.on(ClockBold) {
            add(&sel, "FontWeight", "Bold".into());
        }
    }
    if c.on(HideDate) {
        add(&format!("{CLOCK}TextBlock#DateInnerTextBlock"), "Visibility", gone());
    }
    for (k, sel) in [
        (HideChevron, "SystemTray.Stack#NotifyIconStack"),
        (HideTray, "SystemTray.NotificationAreaIcons#NotificationAreaIcons"),
        (HideQuick, "SystemTray.OmniButton#ControlCenterButton"),
        (HideClock, "SystemTray.OmniButton#NotificationCenterButton"),
    ] {
        if c.on(k) {
            add(sel, "Visibility", gone());
        }
    }
    if c.get(MarginX) > 0 {
        // Sistem alani dok'un icinde kalsin.
        let m = c.get(MarginX) + c.get(Radius) / 3;
        add("SystemTray.SystemTrayFrame > *#SystemTrayFrameGrid", "Margin", format!("0,0,{m},0"));
        add("Taskbar.AugmentedEntryPointButton", "Margin", format!("{m},0,0,0"));
    }
    s
}
