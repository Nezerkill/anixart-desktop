use crate::client::ApiClient;
use crate::error::ApiError;
use crate::models::{
    CheckLoginForm, CheckLoginResponse, GoogleResponse, GoogleSignInForm, GoogleSignUpForm,
    ResendForm, ResendResponse, RestoreForm, RestoreResponse, RestoreVerifyForm,
    RestoreVerifyResponse, SignInForm, SignInResponse, SignUpForm, SignUpResponse, VerifyForm,
    VerifyResponse,
};

const LONG_CODE_HEADER: (&str, &str) = ("X-Long-Code", "1");

/// Auth-эндпоинты (`auth/*`). Все неаутентифицированные, тело form-urlencoded.
pub struct AuthApi<'a> {
    client: &'a ApiClient,
}

impl<'a> AuthApi<'a> {
    pub fn new(client: &'a ApiClient) -> Self {
        Self { client }
    }

    pub async fn check_login(&self, login: &str) -> Result<CheckLoginResponse, ApiError> {
        self.client
            .post_form("auth/checkLogin", &CheckLoginForm { login })
            .await
    }

    pub async fn sign_in(&self, login: &str, password: &str) -> Result<SignInResponse, ApiError> {
        self.client
            .post_form("auth/signIn", &SignInForm { login, password })
            .await
    }

    pub async fn sign_up(
        &self,
        login: &str,
        email: &str,
        password: &str,
    ) -> Result<SignUpResponse, ApiError> {
        self.client
            .post_form_headers(
                "auth/signUp",
                &SignUpForm {
                    login,
                    email,
                    password,
                },
                &[LONG_CODE_HEADER],
            )
            .await
    }

    /// Вход через Google по id_token.
    pub async fn sign_in_with_google(
        &self,
        google_id_token: &str,
    ) -> Result<GoogleResponse, ApiError> {
        self.client
            .post_form("auth/google", &GoogleSignInForm { google_id_token })
            .await
    }

    /// Регистрация через Google (если аккаунт ещё не создан).
    pub async fn sign_up_with_google(
        &self,
        login: &str,
        email: &str,
        google_id_token: &str,
    ) -> Result<GoogleResponse, ApiError> {
        self.client
            .post_form_headers(
                "auth/google",
                &GoogleSignUpForm {
                    login,
                    email,
                    google_id_token,
                },
                &[LONG_CODE_HEADER],
            )
            .await
    }

    pub async fn verify(&self, form: &VerifyForm) -> Result<VerifyResponse, ApiError> {
        self.client.post_form("auth/verify", form).await
    }

    pub async fn resend(&self, form: &ResendForm) -> Result<ResendResponse, ApiError> {
        self.client
            .post_form_headers("auth/resend", form, &[LONG_CODE_HEADER])
            .await
    }

    pub async fn restore(&self, data: &str) -> Result<RestoreResponse, ApiError> {
        self.client
            .post_form_headers("auth/restore", &RestoreForm { data }, &[LONG_CODE_HEADER])
            .await
    }

    pub async fn restore_verify(
        &self,
        data: &str,
        password: &str,
        hash: &str,
        code: &str,
    ) -> Result<RestoreVerifyResponse, ApiError> {
        self.client
            .post_form(
                "auth/restore/verify",
                &RestoreVerifyForm {
                    data,
                    password,
                    hash,
                    code,
                },
            )
            .await
    }
}
