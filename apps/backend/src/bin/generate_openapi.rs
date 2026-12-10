use std::fs;
use utoipa::OpenApi;

use backend::api::rest::{ApiDoc, OpsApiDoc};

fn main() {
    println!("Generating OpenAPI specification...");

    // Generate the OpenAPI spec
    let openapi_spec = ApiDoc::openapi();
    let openapi_json =
        serde_json::to_string_pretty(&openapi_spec).expect("Failed to serialize OpenAPI spec");

    // Ensure the output directory exists
    let output_dir = "../../packages/shared";
    fs::create_dir_all(output_dir).expect("Failed to create output directory");

    // Write directly to the shared package
    let output_path = "../../packages/shared/openapi.json";
    if let Err(e) = fs::write(output_path, &openapi_json) {
        eprintln!("Error: Could not write {}: {}", output_path, e);
        std::process::exit(1);
    }

    println!("✅ Generated {}", output_path);
    println!("📄 {} bytes written", openapi_json.len());

    let ops_spec = OpsApiDoc::openapi();
    let ops_json =
        serde_json::to_string_pretty(&ops_spec).expect("Failed to serialize ops OpenAPI");
    let ops_path = "../../packages/shared/ops.openapi.json";
    if ops_json.contains("/api/drip") || ops_json.contains("/api/admin") {
        eprintln!("ops OpenAPI must not list the faucet");
        std::process::exit(1);
    }
    fs::write(ops_path, &ops_json).expect("write ops openapi");
    println!("✅ Generated {ops_path}");
}
