use anixart_api::{
    endpoints::{CatalogApi, FilterApi},
    ApiClient, ApiError,
};
use wiremock::matchers::{body_json, header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn release_sends_token_as_query() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/release/1"))
        .and(query_param("token", "t"))
        .and(query_param("extended_mode", "false"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "release": {"@id": 1, "title_ru": "Наруто"}
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let api = CatalogApi::new(&client);
    let response = api.release(1, false).await.unwrap();
    assert_eq!(response.release.unwrap().title_ru, "Наруто");
}

#[tokio::test]
async fn related_sends_api_version_header() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/related/5/0"))
        .and(query_param("token", "t"))
        .and(header("API-Version", "v2"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "content": [{"id": 9, "titleRu": "Блич"}],
            "total_count": 1,
            "total_page_count": 1,
            "current_page": 0
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let api = CatalogApi::new(&client);
    let page = api.related(5, 0).await.unwrap();
    assert_eq!(page.content[0].title_ru, "Блич");
}

#[tokio::test]
async fn http_error_maps_to_status() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/release/2"))
        .respond_with(ResponseTemplate::new(500).set_body_string("boom"))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let api = CatalogApi::new(&client);
    let error = api.release(2, false).await.unwrap_err();
    assert!(matches!(error, ApiError::Status { status: 500, .. }));
}

#[tokio::test]
async fn filter_posts_json_without_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/filter/0"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "content": [{"id": 1, "title_ru": "Наруто"}],
            "total_count": 1,
            "total_page_count": 1,
            "current_page": 0
        })))
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let page = FilterApi::new(&client)
        .filter(0, &serde_json::json!({}))
        .await
        .unwrap();
    assert_eq!(page.content[0].title_ru, "Наруто");
}

#[tokio::test]
async fn domain_code_surfaces_as_api_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/release/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"code": 403})))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let api = CatalogApi::new(&client);
    let error = api.release(3, false).await.unwrap_err();
    assert!(matches!(error, ApiError::Api { code: 403, .. }));
}

#[tokio::test]
async fn non_integer_code_is_an_error() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/release/4"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"code": "403"})))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let api = CatalogApi::new(&client);
    let error = api.release(4, false).await.unwrap_err();
    assert!(matches!(error, ApiError::InvalidCode(_)));
}

#[tokio::test]
async fn payload_without_code_field_is_ok() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/config/urls"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "api_urls": ["https://api-s.anixsekai.com/"],
            "consent_required": false
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let api = CatalogApi::new(&client);
    let config = api.config_urls(26101718).await.unwrap();
    assert_eq!(config.api_urls.len(), 1);
}

#[tokio::test]
async fn missing_token_is_unauthorized_for_token_only_endpoint() {
    let client = ApiClient::new("http://127.0.0.1:1/").unwrap();
    let api = CatalogApi::new(&client);
    assert!(matches!(
        api.search_releases("q", 0).await,
        Err(ApiError::Unauthorized)
    ));
}

#[tokio::test]
async fn release_works_anonymously() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/release/1"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"code": 0, "release": {"id": 1}})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let api = CatalogApi::new(&client);
    assert!(api.release(1, false).await.unwrap().release.is_some());
}

#[tokio::test]
async fn episode_types_parse() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/episode/1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "types": [{"id": 1, "name": "AniLibria", "is_sub": false}]
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let types = anixart_api::endpoints::EpisodeApi::new(&client)
        .types(1)
        .await
        .unwrap();
    assert_eq!(types.types[0].name, "AniLibria");
}

#[tokio::test]
async fn episode_target_is_anonymous() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/episode/target/1/2/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "episode": {"@id": 5, "url": "https://video.example/1"}
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let target = anixart_api::endpoints::EpisodeApi::new(&client)
        .target(1, 2, 3)
        .await
        .unwrap();
    assert_eq!(target.episode.unwrap().url, "https://video.example/1");
}

#[tokio::test]
async fn watch_posts_with_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/episode/watch/1/2/3"))
        .and(query_param("token", "t"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"code": 0})))
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    anixart_api::endpoints::EpisodeApi::new(&client)
        .watch(1, 2, 3)
        .await
        .unwrap();
}

#[tokio::test]
async fn history_page_parses() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/history/0"))
        .and(query_param("token", "t"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "content": [{"id": 7, "title_ru": "История"}],
            "total_count": 1,
            "total_page_count": 1,
            "current_page": 0
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let page = anixart_api::endpoints::HistoryApi::new(&client)
        .history(0)
        .await
        .unwrap();
    assert_eq!(page.content[0].title_ru, "История");
}

#[tokio::test]
async fn feed_page_parses_articles() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/feed/latest/all/0"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "content": [{
                "id": 7,
                "author": {"id": 1, "login": "user"},
                "comment_count": 2,
                "payload": {"version": "2.26.5", "blocks": [
                    {"id": "1", "name": "paragraph", "data": {"text": "Привет"}}
                ]}
            }],
            "total_count": 1,
            "total_page_count": 1,
            "current_page": 0
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let page = anixart_api::endpoints::FeedApi::new(&client)
        .latest_articles(0)
        .await
        .unwrap();
    assert_eq!(page.content[0].id, 7);
    assert_eq!(page.content[0].payload.as_ref().unwrap().text(), "Привет");
}

#[tokio::test]
async fn api_error_carries_body_for_registration_code() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/release/5"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 3,
            "hash": "h-123",
            "suggested_logins": ["new_user"]
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let error = CatalogApi::new(&client)
        .release(5, false)
        .await
        .unwrap_err();
    match error {
        ApiError::Api { code, body } => {
            assert_eq!(code, 3);
            assert_eq!(body["hash"], "h-123");
            assert_eq!(body["suggested_logins"][0], "new_user");
        }
        other => panic!("ожидалась ApiError::Api, получено {other:?}"),
    }
}

#[tokio::test]
async fn collection_create_posts_json_with_token() {
    use anixart_api::endpoints::CollectionMyApi;
    use anixart_api::models::CollectionCreateEditRequest;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/collectionMy/create"))
        .and(query_param("token", "t"))
        .and(body_json(serde_json::json!({
            "title": "Новая",
            "description": "",
            "is_private": true,
            "releases": [1, 2]
        })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"code": 0, "id": 5})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let request = CollectionCreateEditRequest {
        title: "Новая".to_owned(),
        is_private: true,
        releases: vec![1, 2],
        ..CollectionCreateEditRequest::default()
    };
    let response = CollectionMyApi::new(&client)
        .create(&request)
        .await
        .unwrap();
    assert_eq!(response.id, Some(5));
}

#[tokio::test]
async fn collection_get_parses() {
    use anixart_api::endpoints::CollectionApi;

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/collection/3"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "code": 0,
            "collection": {"id": 3, "title": "Подборка", "is_private": false,
                           "releases": [{"id": 10, "title_ru": "Релиз"}]}
        })))
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap();
    let response = CollectionApi::new(&client).collection(3).await.unwrap();
    let collection = response.collection.unwrap();
    assert_eq!(collection.title, "Подборка");
    assert_eq!(collection.releases[0].title_ru, "Релиз");
}

#[tokio::test]
async fn channel_create_posts_json_with_token() {
    use anixart_api::endpoints::ChannelApi;
    use anixart_api::models::ChannelCreateEditRequest;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/channel/create"))
        .and(query_param("token", "t"))
        .and(body_json(serde_json::json!({
            "title": "Мой канал",
            "description": "",
            "is_article_suggestion_enabled": false,
            "is_commenting_enabled": true
        })))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"code": 0, "id": 9})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let request = ChannelCreateEditRequest {
        is_commenting_enabled: true,
        ..ChannelCreateEditRequest::new("Мой канал")
    };
    let response = ChannelApi::new(&client).create(&request).await.unwrap();
    assert_eq!(response.id, Some(9));
}

#[tokio::test]
async fn channel_avatar_upload_is_multipart_with_token() {
    use anixart_api::endpoints::ChannelApi;

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/channel/avatar/upload/5"))
        .and(query_param("token", "t"))
        .and(wiremock::matchers::body_string_contains("avatar.png"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(serde_json::json!({"code": 0, "url": "https://cdn/a.png"})),
        )
        .expect(1)
        .mount(&server)
        .await;

    let client = ApiClient::new(&server.uri()).unwrap().with_token("t");
    let response = ChannelApi::new(&client)
        .avatar_upload(5, "avatar.png", "image/png", b"png-bytes".to_vec())
        .await
        .unwrap();
    assert_eq!(response.url.as_deref(), Some("https://cdn/a.png"));
}
