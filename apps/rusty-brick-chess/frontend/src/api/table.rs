use super::*;
pub async fn table_request(body: &Value) -> Result<Value, String> {
    post("/api/table", body).json().await
}
pub async fn table_library(body: &Value) -> Result<Value, String> {
    post("/api/table/library", body)
        .on_game()
        .await?
        .json()
        .await
        .map_err(|e| e.to_string())
}
