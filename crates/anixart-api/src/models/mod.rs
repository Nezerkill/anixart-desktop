pub mod article;
pub mod auth;
pub mod catalog;
pub mod channel;
pub mod collection;
pub mod comment;
pub mod domain;
pub mod envelope;
pub mod episode;
pub mod notification;

/// `null` в JSON трактуется как значение по умолчанию (сервер AnixArt часто присылает `null`).
pub(crate) fn de_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: serde::Deserialize<'de> + Default,
{
    use serde::Deserialize;
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

pub use article::{
    Article, ArticleBlock, ArticleData, ArticlePayload, ArticleResponse, ChannelBrief, EmbedData,
    HeaderData, ListData, MediaData, MediaFile, ParagraphData, ProfileSlim, QuoteData,
};
pub use auth::{
    CheckLoginForm, CheckLoginResponse, CodeInputResponse, GoogleResponse, GoogleSignInForm,
    GoogleSignUpForm, ResendForm, ResendResponse, RestoreForm, RestoreResponse, RestoreVerifyForm,
    RestoreVerifyResponse, SignInForm, SignInResponse, SignUpForm, SignUpResponse, VerifyForm,
    VerifyResponse,
};
pub use catalog::{
    ConfigUrlsResponse, ProfileInfoResponse, ProfileResponse, ReleaseResponse,
    ReleaseSearchResponse, SearchRequest, TypeResponse,
};
pub use channel::{
    Channel, ChannelCreateEditRequest, ChannelCreateEditResponse, ChannelResponse,
    ChannelUploadResponse, ChannelsFilterRequest,
};
pub use collection::{
    Collection, CollectionCreateEditRequest, CollectionCreateEditResponse, CollectionResponse,
};
pub use comment::{
    CommentAddRequest, CommentAddResponse, ProfileCompact, ReleaseComment, COMMENT_VOTE_MINUS,
    COMMENT_VOTE_NONE, COMMENT_VOTE_PLUS,
};
pub use domain::{
    Badge, EntityRef, Episode, Profile, ProfileBrief, ProfilePreference, ProfileToken, Release,
    ReleaseStatus, Source, Type, WatchDynamic,
};
pub use envelope::{PageableResponse, Response};
pub use episode::{EpisodeResponse, EpisodeTargetResponse, SourcesResponse, TypesResponse};
pub use notification::{NotificationCountResponse, NotificationItem};
