fn main() {
    let config = finance_db::AppConfig::from_env().expect("failed to load configuration");
    println!(
        "finance-web configured for {}:{} ({} mode; HTTP server arrives in Slice 3)",
        config.host,
        config.port,
        config.env.as_str()
    );
}
