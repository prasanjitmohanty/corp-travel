use corp_travel_api::routes::openapi::ApiDoc;
use utoipa::OpenApi;

fn main() {
    let json = serde_json::to_string_pretty(&ApiDoc::openapi())
        .expect("serialize Phase 1 OpenAPI document");
    println!("{json}");
}
