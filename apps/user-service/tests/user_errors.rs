//! gRPC error-path and edge-case integration tests for the user service.
//!
//! Requires Postgres with `USER_DATABASE_URL` set (load `env/shared.env` and
//! `env/user-service.env`). Ignored by default; run with:
//!   cargo test -p user-service -- --ignored

use contracts::user::v1::{
    GetUserRequest, LoginRequest, RegisterRequest, VerifyTokenRequest,
    user_service_client::UserServiceClient, user_service_server::UserServiceServer,
};
use sqlx::postgres::PgPoolOptions;
use tokio::net::TcpListener;
use tonic::Code;
use tonic::transport::{Channel, Server, server::TcpIncoming};
use user_service::modules::auth::AuthService;
use user_service::modules::users::{UsersController, UsersRepository, UsersService};

/// Secret used by the in-process server.
const SECRET: &str = "integration-test-secret";

/// Start a server on an OS-assigned port and return a connected client.
async fn start(secret: &str) -> UserServiceClient<Channel> {
    config::load();
    let database_url = config::env("USER_DATABASE_URL").expect("USER_DATABASE_URL must be set");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect to Postgres (is `make up` running?)");
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let controller = UsersController::new(UsersService::new(
        UsersRepository::new(pool),
        AuthService::new(secret.into(), 3600),
    ));

    // Port 0 lets the OS pick a free port; the listener is bound before serving, so no race.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let incoming = TcpIncoming::from_listener(listener, true, None).unwrap();
    tokio::spawn(async move {
        Server::builder()
            .add_service(UserServiceServer::new(controller))
            .serve_with_incoming(incoming)
            .await
            .unwrap();
    });

    UserServiceClient::connect(format!("http://{addr}"))
        .await
        .expect("connect gRPC client")
}

/// A unique email so tests never collide on the shared database.
fn unique_email() -> String {
    format!("test-{}@example.com", uuid::Uuid::new_v4())
}

/// Register a fresh user and return (email, id, token).
async fn register(
    client: &mut UserServiceClient<Channel>,
    password: &str,
) -> (String, String, String) {
    let email = unique_email();
    let r = client
        .register(RegisterRequest {
            email: email.clone(),
            name: "Test".into(),
            password: password.into(),
        })
        .await
        .expect("register")
        .into_inner();
    (email, r.user.unwrap().id, r.token)
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn register_fails_with_already_exists_when_email_is_duplicate() {
    let mut client = start(SECRET).await;
    let (email, _, _) = register(&mut client, "secret123").await;

    let err = client
        .register(RegisterRequest {
            email,
            name: "Dup".into(),
            password: "secret123".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::AlreadyExists);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn register_fails_with_invalid_argument_when_email_is_empty() {
    let mut client = start(SECRET).await;
    let err = client
        .register(RegisterRequest {
            email: String::new(),
            name: "N".into(),
            password: "secret123".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn register_fails_with_invalid_argument_when_password_is_empty() {
    let mut client = start(SECRET).await;
    let err = client
        .register(RegisterRequest {
            email: unique_email(),
            name: "N".into(),
            password: String::new(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn register_returns_token_and_user_without_password_when_input_valid() {
    let mut client = start(SECRET).await;
    let email = unique_email();
    let r = client
        .register(RegisterRequest {
            email: email.clone(),
            name: "Ada".into(),
            password: "secret123".into(),
        })
        .await
        .unwrap()
        .into_inner();
    let user = r.user.unwrap();
    assert!(!r.token.is_empty());
    assert_eq!(user.email, email);
    assert_eq!(user.name, "Ada");
    assert!(uuid::Uuid::parse_str(&user.id).is_ok());
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn login_fails_with_unauthenticated_when_password_is_wrong() {
    let mut client = start(SECRET).await;
    let (email, _, _) = register(&mut client, "secret123").await;
    let err = client
        .login(LoginRequest {
            email,
            password: "wrong-password".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn login_fails_with_unauthenticated_when_email_is_unknown() {
    let mut client = start(SECRET).await;
    let err = client
        .login(LoginRequest {
            email: unique_email(),
            password: "secret123".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::Unauthenticated);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn login_error_message_is_identical_when_email_unknown_or_password_wrong() {
    let mut client = start(SECRET).await;
    let (email, _, _) = register(&mut client, "secret123").await;
    let wrong_pw = client
        .login(LoginRequest {
            email,
            password: "nope".into(),
        })
        .await
        .unwrap_err();
    let unknown = client
        .login(LoginRequest {
            email: unique_email(),
            password: "nope".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(wrong_pw.code(), unknown.code());
    assert_eq!(wrong_pw.message(), unknown.message());
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn login_returns_token_for_registered_user_when_password_correct() {
    let mut client = start(SECRET).await;
    let (email, id, _) = register(&mut client, "secret123").await;
    let r = client
        .login(LoginRequest {
            email: email.clone(),
            password: "secret123".into(),
        })
        .await
        .unwrap()
        .into_inner();
    let user = r.user.unwrap();
    assert_eq!(user.id, id);
    assert_eq!(user.email, email);
    assert!(!r.token.is_empty());
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn get_user_fails_with_not_found_when_id_is_unknown() {
    let mut client = start(SECRET).await;
    let err = client
        .get_user(GetUserRequest {
            id: uuid::Uuid::new_v4().to_string(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn get_user_fails_with_invalid_argument_when_id_is_not_a_uuid() {
    let mut client = start(SECRET).await;
    for bad in ["", "not-a-uuid", "1234"] {
        let err = client
            .get_user(GetUserRequest { id: bad.into() })
            .await
            .unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument, "id {bad:?}");
    }
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn verify_token_is_invalid_when_token_is_garbage() {
    let mut client = start(SECRET).await;
    let r = client
        .verify_token(VerifyTokenRequest {
            token: "not.a.token".into(),
        })
        .await
        .unwrap()
        .into_inner();
    assert!(!r.valid);
    assert!(r.user_id.is_empty());
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn verify_token_is_invalid_when_token_signed_with_other_secret() {
    let mut client = start(SECRET).await;
    let foreign = AuthService::new("some-other-secret".into(), 3600)
        .issue_token(uuid::Uuid::new_v4())
        .unwrap();
    let r = client
        .verify_token(VerifyTokenRequest { token: foreign })
        .await
        .unwrap()
        .into_inner();
    assert!(!r.valid);
    assert!(r.user_id.is_empty());
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn verify_token_is_invalid_when_token_is_empty() {
    let mut client = start(SECRET).await;
    let r = client
        .verify_token(VerifyTokenRequest {
            token: String::new(),
        })
        .await
        .unwrap()
        .into_inner();
    assert!(!r.valid);
}

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn verify_token_returns_user_id_when_token_came_from_register() {
    let mut client = start(SECRET).await;
    let (_, id, token) = register(&mut client, "secret123").await;
    let r = client
        .verify_token(VerifyTokenRequest { token })
        .await
        .unwrap()
        .into_inner();
    assert!(r.valid);
    assert_eq!(r.user_id, id);
}
