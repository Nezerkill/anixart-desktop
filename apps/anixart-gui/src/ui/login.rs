use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use anixart_api::models::Profile;
use anixart_api::store::{FileTokenStore, TokenStore};
use libadwaita as adw;
use tokio::sync::Notify;

use crate::api;
use crate::config;
use crate::google_oauth;
use crate::runtime;
use crate::state::AppState;
use crate::ui::style;

#[derive(Clone, Default)]
struct GooglePending {
    id_token: String,
    hash: String,
    login: String,
    email: String,
}

/// Экран входа. При успехе токен сохраняется и вызывается `on_success`.
pub fn page(state: &AppState, store: FileTokenStore, on_success: Rc<dyn Fn()>) -> gtk::Widget {
    let brand_icon = gtk::Image::from_icon_name(crate::APP_ID);
    brand_icon.set_pixel_size(56);

    let title = gtk::Label::new(Some("AnixArt"));
    title.add_css_class("title-1");

    let subtitle = gtk::Label::new(Some("Нативный десктопный клиент"));
    subtitle.add_css_class("caption");
    subtitle.add_css_class("dim-label");
    subtitle.set_margin_bottom(6);

    let login = gtk::Entry::builder().placeholder_text("Логин").build();
    let password = gtk::PasswordEntry::builder()
        .placeholder_text("Пароль")
        .build();
    let submit = gtk::Button::with_label("Войти");
    submit.add_css_class("suggested-action");
    submit.add_css_class("pill");
    let google = gtk::Button::with_label("Войти через Google");
    google.add_css_class("pill");
    let spinner = gtk::Spinner::new();
    spinner.set_visible(false);
    let error = gtk::Label::new(None);
    error.add_css_class("error");
    error.set_wrap(true);

    // Регистрация через Google (после ответа code=3) и подтверждение кода.
    let google_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    google_box.set_visible(false);
    let google_hint = gtk::Label::new(None);
    google_hint.add_css_class("dim-label");
    google_hint.set_wrap(true);
    let google_login = gtk::Entry::builder()
        .placeholder_text("Логин для нового аккаунта")
        .build();
    let google_email = gtk::Entry::builder().placeholder_text("Email").build();
    let google_register = gtk::Button::with_label("Зарегистрироваться через Google");
    let google_code = gtk::Entry::builder()
        .placeholder_text("Код из письма")
        .build();
    let google_verify = gtk::Button::with_label("Подтвердить код");
    google_box.append(&google_hint);
    google_box.append(&google_login);
    google_box.append(&google_email);
    google_box.append(&google_register);
    google_box.append(&google_code);
    google_box.append(&google_verify);

    // Восстановление пароля.
    let forgot = gtk::Button::with_label("Забыли пароль?");
    forgot.add_css_class("flat");
    let restore_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    restore_box.set_visible(false);
    let restore_data = gtk::Entry::builder()
        .placeholder_text("Логин или email")
        .build();
    let restore_send = gtk::Button::with_label("Отправить код");
    let restore_hint = gtk::Label::new(None);
    restore_hint.add_css_class("dim-label");
    restore_hint.set_wrap(true);
    let restore_code = gtk::Entry::builder()
        .placeholder_text("Код из письма")
        .build();
    let restore_password = gtk::PasswordEntry::builder()
        .placeholder_text("Новый пароль")
        .build();
    let restore_submit = gtk::Button::with_label("Сменить пароль");
    restore_box.append(&restore_data);
    restore_box.append(&restore_send);
    restore_box.append(&restore_hint);
    restore_box.append(&restore_code);
    restore_box.append(&restore_password);
    restore_box.append(&restore_submit);

    let form = gtk::Box::new(gtk::Orientation::Vertical, 12);
    form.add_css_class("login-card");
    form.set_halign(gtk::Align::Center);
    form.set_valign(gtk::Align::Center);
    form.set_width_request(380);
    form.append(&brand_icon);
    form.append(&title);
    form.append(&subtitle);
    form.append(&login);
    form.append(&password);
    form.append(&submit);
    form.append(&google);
    form.append(&forgot);
    form.append(&restore_box);
    form.append(&google_box);
    form.append(&spinner);
    form.append(&error);

    let container = gtk::Box::new(gtk::Orientation::Vertical, 0);
    container.set_hexpand(true);
    container.set_vexpand(true);
    container.set_valign(gtk::Align::Center);
    container.set_margin_top(24);
    container.set_margin_bottom(24);
    container.set_margin_start(16);
    container.set_margin_end(16);
    container.append(&form);

    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .child(&container)
        .build();

    let pending: Rc<RefCell<GooglePending>> = Rc::new(RefCell::new(GooglePending::default()));
    let oauth_cancel: Rc<RefCell<Option<Arc<Notify>>>> = Rc::new(RefCell::new(None));
    scroller.connect_destroy({
        let oauth_cancel = oauth_cancel.clone();
        move |_| {
            if let Some(cancel) = oauth_cancel.borrow_mut().take() {
                cancel.notify_waiters();
            }
        }
    });

    // Сохранение сессии и переход в приложение.
    let finish: Rc<dyn Fn(String, Option<Profile>)> = Rc::new({
        let state = state.clone();
        let store = store.clone();
        let on_success = on_success.clone();
        let error = error.clone();
        let password = password.clone();
        let google_box = google_box.clone();
        let restore_box = restore_box.clone();
        let oauth_cancel = oauth_cancel.clone();
        move |token, profile| match store.save(&token) {
            Ok(()) => {
                if let Some(cancel) = oauth_cancel.borrow_mut().take() {
                    cancel.notify_waiters();
                }
                state.set_token(Some(token));
                if let Some(id) = profile.as_ref().map(|profile| profile.id) {
                    config::save_profile_id(id);
                    state.set_profile_id(Some(id));
                }
                state.set_profile(profile);
                password.set_text("");
                error.set_text("");
                google_box.set_visible(false);
                restore_box.set_visible(false);
                on_success();
            }
            Err(save_error) => error.set_text(&save_error.to_string()),
        }
    });

    login.connect_activate({
        let password = password.clone();
        move |_| {
            password.grab_focus();
        }
    });
    password.connect_activate({
        let submit = submit.clone();
        move |_| {
            if submit.is_sensitive() {
                submit.emit_clicked();
            }
        }
    });

    submit.connect_clicked({
        let state = state.clone();
        let submit = submit.clone();
        let spinner = spinner.clone();
        let error = error.clone();
        let login = login.clone();
        let password = password.clone();
        let finish = finish.clone();
        move |_| {
            let login_text = login.text().to_string();
            let password_text = password.text().to_string();
            if login_text.trim().is_empty() || password_text.len() < 6 {
                error.set_text("Введите логин и пароль (не короче 6 символов)");
                return;
            }
            error.set_text("");
            submit.set_sensitive(false);
            spinner.set_visible(true);
            spinner.start();

            let receiver = api::login(&state, login_text, password_text);
            glib::spawn_future_local({
                let submit = submit.clone();
                let spinner = spinner.clone();
                let error = error.clone();
                let finish = finish.clone();
                async move {
                    let result = receiver.recv().await;
                    spinner.stop();
                    spinner.set_visible(false);
                    submit.set_sensitive(true);
                    match result {
                        Ok(Ok((token, profile))) => finish(token, profile),
                        Ok(Err(message)) => error.set_text(&message),
                        Err(_) => error.set_text("Вход отменён"),
                    }
                }
            });
        }
    });

    google.connect_clicked({
        let state = state.clone();
        let error = error.clone();
        let spinner = spinner.clone();
        let pending = pending.clone();
        let google_box = google_box.clone();
        let google_login = google_login.clone();
        let google_hint = google_hint.clone();
        let finish = finish.clone();
        let oauth_cancel = oauth_cancel.clone();
        move |btn| {
            // Повторное нажатие во время ожидания отменяет текущий loopback-слушатель.
            if let Some(cancel) = oauth_cancel.borrow_mut().take() {
                cancel.notify_waiters();
                btn.set_label("Войти через Google");
                spinner.stop();
                spinner.set_visible(false);
                error.set_text("");
                return;
            }
            let Some(config) = google_oauth::config_from_env() else {
                error.set_text(
                    "Google-вход не настроен: задайте ANIXART_GOOGLE_CLIENT_ID (OAuth-клиент типа Desktop)",
                );
                return;
            };
            let (verifier, challenge) = google_oauth::pkce_pair();
            let state_value = google_oauth::random_string(16);
            let cancel = Arc::new(Notify::new());
            *oauth_cancel.borrow_mut() = Some(cancel.clone());

            btn.set_label("Отменить вход через Google");
            error.set_text("");
            spinner.set_visible(true);
            spinner.start();

            let (tx, rx) = async_channel::bounded(1);
            let config_for_task = config.clone();
            let cancel_for_task = cancel.clone();
            runtime::spawn(async move {
                let listener = match tokio::net::TcpListener::bind("127.0.0.1:0").await {
                    Ok(listener) => listener,
                    Err(err) => {
                        let _ = tx.send(Err(format!("не удалось открыть локальный порт: {err}"))).await;
                        return;
                    }
                };
                let Ok(address) = listener.local_addr() else {
                    let _ = tx.send(Err("не удалось получить локальный адрес".to_owned())).await;
                    return;
                };
                let redirect_uri = format!("http://127.0.0.1:{}/", address.port());
                let url = google_oauth::auth_url(&config_for_task, &redirect_uri, &challenge, &state_value);
                if let Err(err) = style::open_http_url(&url) {
                    let _ = tx.send(Err(format!("не удалось открыть браузер: {err}"))).await;
                    return;
                }
                let res = google_oauth::accept_callback_async(
                    listener,
                    &state_value,
                    cancel_for_task,
                    Duration::from_secs(180),
                )
                .await
                .map(|code| (code, redirect_uri));
                let _ = tx.send(res).await;
            });

            glib::spawn_future_local({
                let btn = btn.clone();
                let state = state.clone();
                let error = error.clone();
                let spinner = spinner.clone();
                let pending = pending.clone();
                let google_box = google_box.clone();
                let google_login = google_login.clone();
                let google_hint = google_hint.clone();
                let finish = finish.clone();
                let oauth_cancel = oauth_cancel.clone();
                async move {
                    let cb_res = rx.recv().await;
                    // Снимаем текущий cancel-маркер, только если он всё ещё наш.
                    let is_same = oauth_cancel
                        .borrow()
                        .as_ref()
                        .is_some_and(|c| Arc::ptr_eq(c, &cancel));
                    if is_same {
                        *oauth_cancel.borrow_mut() = None;
                        btn.set_label("Войти через Google");
                    }
                    match cb_res {
                        Ok(Ok((code, redirect_uri))) => {
                            let client = match state.client() {
                                Ok(client) => client,
                                Err(client_error) => {
                                    spinner.stop();
                                    spinner.set_visible(false);
                                    error.set_text(&client_error.to_string());
                                    return;
                                }
                            };
                            btn.set_sensitive(false);
                            let receiver = api::google_login(
                                client,
                                config,
                                code,
                                verifier,
                                redirect_uri,
                            );
                            let outcome = match receiver.recv().await {
                                Ok(result) => result,
                                Err(_) => Err("Google-вход отменён".to_owned()),
                            };
                            spinner.stop();
                            spinner.set_visible(false);
                            btn.set_sensitive(true);
                            handle_google_outcome(
                                outcome,
                                &pending,
                                &google_box,
                                &google_login,
                                &google_hint,
                                &error,
                                &finish,
                            );
                        }
                        Ok(Err(message)) => {
                            spinner.stop();
                            spinner.set_visible(false);
                            if is_same {
                                error.set_text(&message);
                            }
                        }
                        Err(_) => {
                            spinner.stop();
                            spinner.set_visible(false);
                        }
                    }
                }
            });
        }
    });

    google_register.connect_clicked({
        let state = state.clone();
        let pending = pending.clone();
        let google_login = google_login.clone();
        let google_email = google_email.clone();
        let google_code = google_code.clone();
        let google_box = google_box.clone();
        let google_hint = google_hint.clone();
        let error = error.clone();
        let finish = finish.clone();
        move |btn| {
            let login_text = google_login.text().to_string();
            let email_text = google_email.text().to_string();
            if login_text.trim().is_empty() || email_text.trim().is_empty() {
                error.set_text("Укажите логин и email");
                return;
            }
            let id_token = pending.borrow().id_token.clone();
            if id_token.is_empty() {
                error.set_text("Сначала начните вход через Google");
                return;
            }
            let client = match state.client() {
                Ok(client) => client,
                Err(client_error) => {
                    error.set_text(&client_error.to_string());
                    return;
                }
            };
            {
                let mut stored = pending.borrow_mut();
                stored.login = login_text.clone();
                stored.email = email_text.clone();
            }
            btn.set_sensitive(false);
            let receiver = api::google_sign_up(client, id_token, login_text, email_text);
            glib::spawn_future_local({
                let btn = btn.clone();
                let pending = pending.clone();
                let google_box = google_box.clone();
                let google_login = google_login.clone();
                let google_hint = google_hint.clone();
                let error = error.clone();
                let finish = finish.clone();
                let google_code = google_code.clone();
                async move {
                    let outcome = match receiver.recv().await {
                        Ok(result) => result,
                        Err(_) => Err("Регистрация отменена".to_owned()),
                    };
                    btn.set_sensitive(true);
                    handle_google_outcome(
                        outcome,
                        &pending,
                        &google_box,
                        &google_login,
                        &google_hint,
                        &error,
                        &finish,
                    );
                    google_code.grab_focus();
                }
            });
        }
    });

    google_verify.connect_clicked({
        let state = state.clone();
        let pending = pending.clone();
        let google_code = google_code.clone();
        let error = error.clone();
        let finish = finish.clone();
        move |btn| {
            let (id_token, hash, login_text, email_text) = {
                let stored = pending.borrow();
                (
                    stored.id_token.clone(),
                    stored.hash.clone(),
                    stored.login.clone(),
                    stored.email.clone(),
                )
            };
            if hash.is_empty() {
                error.set_text("Сначала завершите регистрацию");
                return;
            }
            let code = google_code.text().to_string();
            if code.trim().is_empty() {
                error.set_text("Введите код из письма");
                return;
            }
            let client = match state.client() {
                Ok(client) => client,
                Err(client_error) => {
                    error.set_text(&client_error.to_string());
                    return;
                }
            };
            btn.set_sensitive(false);
            let receiver = api::google_verify(client, login_text, email_text, id_token, hash, code);
            glib::spawn_future_local({
                let btn = btn.clone();
                let error = error.clone();
                let finish = finish.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok((token, profile))) => finish(token, profile),
                        Ok(Err(message)) => error.set_text(&message),
                        Err(_) => error.set_text("Подтверждение отменено"),
                    }
                    btn.set_sensitive(true);
                }
            });
        }
    });

    let restore_pending: Rc<RefCell<(String, String)>> =
        Rc::new(RefCell::new((String::new(), String::new())));

    forgot.connect_clicked({
        let restore_box = restore_box.clone();
        move |_| restore_box.set_visible(!restore_box.is_visible())
    });

    restore_send.connect_clicked({
        let state = state.clone();
        let restore_data = restore_data.clone();
        let restore_hint = restore_hint.clone();
        let restore_pending = restore_pending.clone();
        let error = error.clone();
        move |btn| {
            let data = restore_data.text().to_string();
            if data.trim().is_empty() {
                error.set_text("Введите логин или email");
                return;
            }
            btn.set_sensitive(false);
            let receiver = api::restore_password(&state, data.clone());
            glib::spawn_future_local({
                let btn = btn.clone();
                let restore_hint = restore_hint.clone();
                let restore_pending = restore_pending.clone();
                let error = error.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok(api::RestoreOutcome::CodeSent { hash, code_length })) => {
                            *restore_pending.borrow_mut() = (data, hash);
                            restore_hint.set_text(&match code_length {
                                Some(length) => format!("Код отправлен ({length} цифр)"),
                                None => "Код отправлен".to_owned(),
                            });
                            error.set_text("");
                        }
                        Ok(Err(message)) => error.set_text(&message),
                        Err(_) => {}
                    }
                    btn.set_sensitive(true);
                }
            });
        }
    });

    restore_submit.connect_clicked({
        let state = state.clone();
        let restore_code = restore_code.clone();
        let restore_password = restore_password.clone();
        let restore_pending = restore_pending.clone();
        let finish = finish.clone();
        let error = error.clone();
        move |btn| {
            let (data, hash) = restore_pending.borrow().clone();
            if hash.is_empty() {
                error.set_text("Сначала запросите код");
                return;
            }
            let password = restore_password.text().to_string();
            if password.len() < 6 {
                error.set_text("Пароль не короче 6 символов");
                return;
            }
            let code = restore_code.text().to_string();
            btn.set_sensitive(false);
            let receiver = api::restore_verify(&state, data, password, hash, code);
            glib::spawn_future_local({
                let btn = btn.clone();
                let finish = finish.clone();
                let error = error.clone();
                async move {
                    match receiver.recv().await {
                        Ok(Ok((token, profile))) => finish(token, profile),
                        Ok(Err(message)) => error.set_text(&message),
                        Err(_) => {}
                    }
                    btn.set_sensitive(true);
                }
            });
        }
    });

    scroller.upcast()
}

fn handle_google_outcome(
    outcome: Result<api::GoogleOutcome, String>,
    pending: &Rc<RefCell<GooglePending>>,
    google_box: &gtk::Box,
    google_login: &gtk::Entry,
    google_hint: &gtk::Label,
    error: &gtk::Label,
    finish: &Rc<dyn Fn(String, Option<Profile>)>,
) {
    match outcome {
        Ok(api::GoogleOutcome::SignedIn { token, profile }) => {
            finish(token, profile.map(|profile| *profile))
        }
        Ok(api::GoogleOutcome::Register {
            id_token,
            hash,
            suggested_logins,
            code_length,
        }) => {
            {
                let mut stored = pending.borrow_mut();
                stored.id_token = id_token;
                stored.hash = hash.unwrap_or_default();
            }
            if google_login.text().is_empty() {
                if let Some(first) = suggested_logins.first() {
                    google_login.set_text(first);
                }
            }
            google_box.set_visible(true);
            google_hint.set_text(&match code_length {
                Some(length) => format!("Регистрация: введите код из письма ({length} цифр)"),
                None => "Регистрация: введите код из письма".to_owned(),
            });
            error.set_text("");
        }
        Err(message) => error.set_text(&message),
    }
}
