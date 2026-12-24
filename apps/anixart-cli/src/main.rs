use std::io::IsTerminal;
use std::path::PathBuf;

use anixart_api::endpoints::{AuthApi, CatalogApi, ProfileApi};
use anixart_api::store::{FileTokenStore, TokenStore};
use anixart_api::ApiClient;
use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "anixart-cli", version, about = "Консольный клиент AnixArt API")]
struct Cli {
    /// Базовый URL API.
    #[arg(long, env = "ANIXART_BASE_URL", default_value = anixart_api::DEFAULT_BASE_URL)]
    base_url: String,

    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Войти и сохранить токен (пароль берётся из `ANIXART_PASSWORD` или интерактивно/из stdin).
    Login {
        #[arg(long)]
        login: String,
    },
    /// Информация о своём профиле.
    Profile,
    /// Страница релиза.
    Release { id: i64 },
    /// Поиск релизов.
    Search { query: String },
    /// Удалить сохранённый токен.
    Logout,
}

fn token_path() -> Result<PathBuf, Box<dyn std::error::Error>> {
    anixart_api::store::default_token_path()
        .ok_or_else(|| "не задан HOME (или XDG_CONFIG_HOME)".into())
}

fn read_password() -> Result<String, Box<dyn std::error::Error>> {
    if let Ok(env_pass) = std::env::var("ANIXART_PASSWORD") {
        if !env_pass.is_empty() {
            return Ok(env_pass);
        }
    }
    let password = if std::io::stdin().is_terminal() {
        rpassword::prompt_password("Пароль: ")?
    } else {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line)?;
        line.trim_end_matches(&['\r', '\n'][..]).to_owned()
    };
    if password.is_empty() {
        return Err("пароль не может быть пустым".into());
    }
    Ok(password)
}

fn display_title<'a>(ru: &'a str, orig: &'a str) -> &'a str {
    if !ru.trim().is_empty() {
        ru
    } else if !orig.trim().is_empty() {
        orig
    } else {
        "(без названия)"
    }
}

fn client(base_url: &str, token: Option<String>) -> Result<ApiClient, Box<dyn std::error::Error>> {
    let client = ApiClient::new(base_url)?;
    Ok(match token {
        Some(token) => client.with_token(token),
        None => client,
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let store = FileTokenStore::new(token_path()?);

    match cli.command {
        Command::Login { login } => {
            let password = read_password()?;
            let api = client(&cli.base_url, None)?;
            let response = AuthApi::new(&api).sign_in(&login, &password).await?;
            let token = response.profile_token.ok_or("сервер не вернул токен")?;
            store.save(&token.token)?;
            let name = response
                .profile
                .map(|p| p.login)
                .unwrap_or_else(|| login.clone());
            println!("Вход выполнен: {name}");
        }
        Command::Profile => {
            let token = store.load()?.ok_or("нет токена: сначала выполните login")?;
            let api = client(&cli.base_url, Some(token))?;
            let info = ProfileApi::new(&api).info().await?;
            println!(
                "code={} privilegeLevel={} ratingScore={} sponsor={} channelId={}",
                info.code,
                info.privilege_level,
                info.rating_score,
                info.is_sponsor,
                info.channel_id
            );
        }
        Command::Release { id } => {
            let token = store.load()?;
            let api = client(&cli.base_url, token)?;
            let response = CatalogApi::new(&api).release(id, true).await?;
            match response.release {
                Some(release) => println!(
                    "#{} {} ({}) рейтинг {:.2}, голосов {}",
                    release.id,
                    display_title(&release.title_ru, &release.title_original),
                    release.year,
                    release.grade,
                    release.vote_count
                ),
                None => println!("Релиз не найден (code={})", response.code),
            }
        }
        Command::Search { query } => {
            let token = store.load()?.ok_or("нет токена: сначала выполните login")?;
            let api = client(&cli.base_url, Some(token))?;
            let response = CatalogApi::new(&api).search_releases(&query, 0).await?;
            for release in response.releases.iter().take(20) {
                println!(
                    "#{} {} ({})",
                    release.id,
                    display_title(&release.title_ru, &release.title_original),
                    release.year
                );
            }
            println!("Всего показано: {}", response.releases.len().min(20));
        }
        Command::Logout => {
            store.clear()?;
            println!("Токен удалён");
        }
    }

    Ok(())
}
