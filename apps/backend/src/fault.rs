/// Test-only crash points. Production builds do not read `ENGINE_FAULT`.
pub fn check(point: &str) {
    #[cfg(feature = "test-tools")]
    {
        if std::env::var("ENGINE_FAULT").ok().as_deref() == Some(point) {
            log::error!("ENGINE_FAULT={point}");
            std::process::exit(1);
        }
    }
    #[cfg(not(feature = "test-tools"))]
    {
        let _ = point;
    }
}
