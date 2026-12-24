use anixart_api::endpoints::AuthApi;
use anixart_api::models::{GoogleResponse, Profile, VerifyForm};
use anixart_api::{ApiClient, ApiError};

use crate::google_oauth::{self, GoogleConfig};

use crate::runtime;
use crate::state::AppState;

/// Результат входа через Google.
#[derive(Debug)]
pub enum GoogleOutcome {
    /// Аккаунт существует, получен токен.
    SignedIn {
        token: String,
        profile: Option<Box<Profile>>,
    },
    /// Аккаунт не зарегистрирован (code=3): нужна регистрация и подтверждение кода.
    Register {
        id_token: String,
        hash: Option<String>,
        suggested_logins: Vec<String>,
        code_length: Option<i32>,
    },
}

/// Разворачивает цепочку причин reqwest-ошибки (timeout, connect, dns и т.д.).
fn describe_http(error: &reqwest::Error) -> String {
    let mut message = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        message.push_str(&format!(": {cause}"));
        source = cause.source();
    }
    if error.is_timeout() {
        message.push_str(" [таймаут]");
    }
    if error.is_connect() {
        message.push_str(" [соединение]");
    }
    message
}

fn outcome_from_response(id_token: String, response: GoogleResponse) -> GoogleOutcome {
    match response.profile_token {
        Some(token) => GoogleOutcome::SignedIn {
            token: token.token,
            profile: response.profile.map(Box::new),
        },
        None => GoogleOutcome::Register {
            id_token,
            hash: response.hash,
            suggested_logins: response.suggested_logins,
            code_length: response.code_length,
        },
    }
}

fn register_from_error(id_token: String, body: serde_json::Value) -> GoogleOutcome {
    GoogleOutcome::Register {
        id_token,
        hash: body
            .get("hash")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        suggested_logins: body
            .get("suggested_logins")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default(),
        code_length: body
            .get("code_length")
            .and_then(serde_json::Value::as_i64)
            .map(|value| value as i32),
    }
}

/// Асинхронный вход по email/паролю.
pub fn login(
    state: &AppState,
    login: String,
    password: String,
) -> async_channel::Receiver<Result<(String, Option<Profile>), String>> {
    let (sender, receiver) = async_channel::bounded(1);
    let client = state.client();
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => match AuthApi::new(&client).sign_in(&login, &password).await {
                Ok(response) => {
                    let profile = response.profile;
                    response
                        .profile_token
                        .map(|token| (token.token, profile))
                        .ok_or_else(|| "сервер не вернул токен".to_owned())
                }
                Err(ApiError::Api { code, .. }) => Err(match code {
                    2 => "Неверный логин".to_owned(),
                    3 => "Неверный пароль".to_owned(),
                    402 => "Аккаунт заблокирован".to_owned(),
                    403 => "Аккаунт заблокирован навсегда".to_owned(),
                    1 => "Сервер отклонил вход (код 1). Проверьте логин и пароль; если данные верны — подождите: возможно, сработало ограничение частоты попыток.".to_owned(),
                    other => format!("Ошибка сервера (код {other})"),
                }),
                Err(error) => Err(error.to_string()),
            },
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    receiver
}

/// Обмен Google-кода на id_token и вход в AnixArt (`auth/google`).
pub fn google_login(
    client: ApiClient,
    config: GoogleConfig,
    code: String,
    verifier: String,
    redirect_uri: String,
) -> async_channel::Receiver<Result<GoogleOutcome, String>> {
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let http = match reqwest::Client::builder()
            .connect_timeout(std::time::Duration::from_secs(10))
            .timeout(std::time::Duration::from_secs(30))
            .build()
        {
            Ok(http) => http,
            Err(err) => {
                let _ = sender.send(Err(format!("HTTP-клиент: {err}"))).await;
                return;
            }
        };
        let result = async {
            let id_token =
                google_oauth::exchange_code(&http, &config, &code, &verifier, &redirect_uri)
                    .await?;
            let mut attempt = AuthApi::new(&client).sign_in_with_google(&id_token).await;
            if matches!(attempt, Err(ApiError::Http(_))) {
                attempt = AuthApi::new(&client).sign_in_with_google(&id_token).await;
            }
            match attempt {
                Ok(response) => Ok(outcome_from_response(id_token, response)),
                Err(ApiError::Api { code: 3, body }) => {
                    Ok(register_from_error(id_token, body))
                }
                Err(ApiError::Api { code, .. }) => {
                    // Диагностика: показываем aud/email из id_token, но не сам токен и не сырой body.
                    let claims = google_oauth::id_token_claims(&id_token);
                    let field = |name: &str| {
                        claims
                            .as_ref()
                            .and_then(|claims| claims.get(name))
                            .and_then(serde_json::Value::as_str)
                            .unwrap_or("?")
                            .to_owned()
                    };
                    Err(format!(
                        "auth/google отклонил токен (код {code}, email={})",
                        field("email"),
                    ))
                }
                Err(ApiError::Http(error)) => Err(describe_http(&error)),
                Err(error) => Err(error.to_string()),
            }
        }
        .await;
        let _ = sender.send(result).await;
    });
    receiver
}

/// Регистрация через Google (`auth/google` с login/email) для ответа code=3.
pub fn google_sign_up(
    client: ApiClient,
    id_token: String,
    login: String,
    email: String,
) -> async_channel::Receiver<Result<GoogleOutcome, String>> {
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let result = match AuthApi::new(&client)
            .sign_up_with_google(&login, &email, &id_token)
            .await
        {
            Ok(response) => Ok(outcome_from_response(id_token, response)),
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    receiver
}

/// Подтверждение кода после регистрации через Google (`auth/verify`).
#[allow(clippy::too_many_arguments)]
pub fn google_verify(
    client: ApiClient,
    login: String,
    email: String,
    id_token: String,
    hash: String,
    code: String,
) -> async_channel::Receiver<Result<(String, Option<Profile>), String>> {
    let (sender, receiver) = async_channel::bounded(1);
    runtime::spawn(async move {
        let form = VerifyForm {
            login,
            email,
            google_id_token: id_token,
            hash,
            code,
            ..VerifyForm::default()
        };
        let result = match AuthApi::new(&client).verify(&form).await {
            Ok(response) => {
                let profile = response.profile;
                response
                    .profile_token
                    .map(|token| (token.token, profile))
                    .ok_or_else(|| "сервер не вернул токен".to_owned())
            }
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    receiver
}

/// Результат запроса кода восстановления пароля.
#[derive(Debug)]
pub enum RestoreOutcome {
    CodeSent {
        hash: String,
        code_length: Option<i32>,
    },
}

/// Запрос кода восстановления (`auth/restore`).
pub fn restore_password(
    state: &AppState,
    data: String,
) -> async_channel::Receiver<Result<RestoreOutcome, String>> {
    let (sender, receiver) = async_channel::bounded(1);
    let client = state.client();
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => match AuthApi::new(&client).restore(&data).await {
                Ok(response) => response
                    .hash
                    .map(|hash| RestoreOutcome::CodeSent {
                        hash,
                        code_length: response.code_length,
                    })
                    .ok_or_else(|| "сервер не вернул hash".to_owned()),
                Err(ApiError::Api { code, .. }) => Err(match code {
                    2 => "Профиль не найден".to_owned(),
                    3 => "Код уже отправлен".to_owned(),
                    4 => "Не удалось отправить код".to_owned(),
                    other => format!("Ошибка сервера, код {other}"),
                }),
                Err(error) => Err(error.to_string()),
            },
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    receiver
}

/// Смена пароля по коду (`auth/restore/verify`).
pub fn restore_verify(
    state: &AppState,
    data: String,
    password: String,
    hash: String,
    code: String,
) -> async_channel::Receiver<Result<(String, Option<Profile>), String>> {
    let (sender, receiver) = async_channel::bounded(1);
    let client = state.client();
    runtime::spawn(async move {
        let result = match client {
            Ok(client) => match AuthApi::new(&client)
                .restore_verify(&data, &password, &hash, &code)
                .await
            {
                Ok(response) => {
                    let profile = response.profile;
                    response
                        .profile_token
                        .map(|token| (token.token, profile))
                        .ok_or_else(|| "сервер не вернул токен".to_owned())
                }
                Err(ApiError::Api { code, .. }) => Err(match code {
                    2 => "Профиль не найден".to_owned(),
                    3 => "Неверный пароль".to_owned(),
                    4 => "Неверный код".to_owned(),
                    5 => "Код истёк".to_owned(),
                    6 => "Неверный hash".to_owned(),
                    other => format!("Ошибка сервера, код {other}"),
                }),
                Err(error) => Err(error.to_string()),
            },
            Err(error) => Err(error.to_string()),
        };
        let _ = sender.send(result).await;
    });
    receiver
}
