use crate::helpers::Nirvana;

#[tokio::test]
#[ignore]
async fn serves_web_and_api() {
    let nirvana = Nirvana::new();
    let server = nirvana.serve();
    let url = format!("http://127.0.0.1:{}", server.port);

    let home = reqwest::get(&url).await.unwrap();
    assert!(home.status().is_success(), "{}", home.status());
    let html = home.text().await.unwrap();
    assert!(html.contains("nirvana"), "{html}");

    let api = format!("{url}/api/info");
    let rejected = reqwest::get(&api).await.unwrap();
    assert_eq!(rejected.status(), reqwest::StatusCode::UNAUTHORIZED);

    let key = nirvana.run(&["serve", "--key"]);
    let info: serde_json::Value = reqwest::Client::new()
        .get(&api)
        .bearer_auth(key.trim())
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(
        info["version"]
            .as_str()
            .unwrap()
            .starts_with(env!("CARGO_PKG_VERSION")),
        "{info}"
    );
}

#[test]
#[ignore]
fn prints_and_rotates_key() {
    let nirvana = Nirvana::new();
    let is_key = |key: &str| key.len() == 64 && key.bytes().all(|byte| byte.is_ascii_hexdigit());

    let key = nirvana.run(&["serve", "--key"]);
    assert!(is_key(key.trim()), "{key}");
    assert_eq!(nirvana.run(&["serve", "--key"]), key);

    let rotated = nirvana.run(&["serve", "--rotate-key"]);
    assert!(is_key(rotated.trim()), "{rotated}");
    assert_ne!(rotated, key);
    assert_eq!(nirvana.run(&["serve", "--key"]), rotated);
}
