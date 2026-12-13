//! End-to-end gRPC test for the user service.
//!
//! Requires a running Postgres (`make up`). Ignored by default so `cargo test`
//! stays green without infra; run with:
//!   cargo test -p user-service -- --ignored

use std::time::Duration;

use contracts::user::v1::{
    GetUserRequest, LoginRequest, RegisterRequest, VerifyTokenRequest,
    user_service_client::UserServiceClient, user_service_server::UserServiceServer,
};
use sqlx::postgres::PgPoolOptions;
use tonic::transport::Server;
use user_service::modules::auth::AuthService;
use user_service::modules::users::{UsersController, UsersRepository, UsersService};

#[tokio::test]
#[ignore = "requires Postgres (make up)"]
async fn register_login_verify_get_flow() {
    let database_url = std::env::var("USER_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://taskflow:taskflow@localhost:5432/taskflow_users".into());

    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect(&database_url)
        .await
        .expect("connect to Postgres (is `make up` running?)");
    sqlx::migrate!("./migrations").run(&pool).await.unwrap();

    let controller = UsersController::new(UsersService::new(
        UsersRepository::new(pool),
        AuthService::new("test-secret".into(), 3600),
    ));

    let addr = "127.0.0.1:50251".parse().unwrap();
    tokio::spawn(async move {
        Server::builder()
            .add_service(UserServiceServer::new(controller))
            .serve(addr)
            .await
            .unwrap();
    });
    tokio::time::sleep(Duration::from_millis(300)).await;

    let mut client = UserServiceClient::connect("http://127.0.0.1:50251")
        .await
        .expect("connect gRPC client");

    let email = format!("test-{}@example.com", uuid::Uuid::new_v4());

    // Register
    let reg = client
        .register(RegisterRequest {
            email: email.clone(),
            name: "Test User".into(),
            password: "secret123".into(),
        })
        .await
        .expect("register")
        .into_inner();
    assert!(!reg.token.is_empty());
    let user_id = reg.user.expect("user").id;

    // Duplicate email → error
    let dup = client
        .register(RegisterRequest {
            email: email.clone(),
            name: "Dup".into(),
            password: "secret123".into(),
        })
        .await;
    assert!(dup.is_err(), "duplicate email should fail");

    // Login (correct)
    let login = client
        .login(LoginRequest {
            email: email.clone(),
            password: "secret123".into(),
        })
        .await
        .expect("login")
        .into_inner();
    assert!(!login.token.is_empty());

    // Login (wrong password) → error
    let bad = client
        .login(LoginRequest {
            email: email.clone(),
            password: "wrong".into(),
        })
        .await;
    assert!(bad.is_err(), "wrong password should fail");

    // Verify token
    let verify = client
        .verify_token(VerifyTokenRequest {
            token: login.token.clone(),
        })
        .await
        .expect("verify")
        .into_inner();
    assert!(verify.valid);
    assert_eq!(verify.user_id, user_id);

    // Get user
    let got = client
        .get_user(GetUserRequest {
            id: user_id.clone(),
        })
        .await
        .expect("get_user")
        .into_inner();
    assert_eq!(got.email, email);
    assert_eq!(got.id, user_id);
}
