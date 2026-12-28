use ferroui_gaming_hud_bench::{GamingHudWorkload, HudBenchConfig, HudBudgetProfile};

fn main() {
    let mut config = HudBenchConfig::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--4k60" => config.profile = HudBudgetProfile::Uhd4K60,
            "--4k120" => config.profile = HudBudgetProfile::Uhd4K120,
            "--handheld" => config.profile = HudBudgetProfile::Handheld1080p120,
            "--frames" => {
                if let Some(val) = args.next().and_then(|s| s.parse::<u32>().ok()) {
                    config.measured_frames = val.max(1);
                }
            }
            _ => {}
        }
    }
    let mut workload = GamingHudWorkload::new(config);
    let report = workload.run();
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("serialize HUD benchmark report")
    );
}
