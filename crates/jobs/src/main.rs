fn main() {
    let config = finance_db::AppConfig::from_env().expect("failed to load configuration");
    println!(
        "finance-jobs initialized in {} mode (worker loop arrives in OROCHIMARU-07)",
        config.env.as_str()
    );
}
