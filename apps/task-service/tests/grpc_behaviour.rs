//! gRPC behaviour tests for the task service: validation errors, pagination, assignment and
//! the events each mutation publishes.
//!
//! Requires Postgres + RabbitMQ (`make up`) and the env from `env/shared.env` and
//! `env/task-service.env`. Ignored by default; run with:
//!   cargo test -p task-service -- --ignored

mod support;

use std::collections::HashSet;

use contracts::task::v1::{
    AssignTaskRequest, CheckProjectAccessRequest, CreateProjectRequest, CreateTaskRequest,
    ListTasksRequest, UpdateTaskRequest,
};
use support::Harness;
use tonic::Code;
use uuid::Uuid;

fn new_id() -> String {
    Uuid::new_v4().to_string()
}

fn list(project_id: &str, caller: &str, first: u32, after: &str) -> ListTasksRequest {
    ListTasksRequest {
        project_id: project_id.into(),
        first,
        after: after.into(),
        caller_id: caller.into(),
    }
}

fn update(id: &str, title: &str, status: &str, by: &str) -> UpdateTaskRequest {
    UpdateTaskRequest {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        status: status.into(),
        updated_by: by.into(),
    }
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_project_returns_invalid_argument_when_name_is_empty() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .create_project(CreateProjectRequest {
            name: String::new(),
            owner_id: new_id(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_project_returns_invalid_argument_when_owner_is_not_a_uuid() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .create_project(CreateProjectRequest {
            name: "P".into(),
            owner_id: "nope".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_invalid_argument_when_title_is_empty() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let err = h
        .client
        .create_task(CreateTaskRequest {
            project_id: project,
            title: String::new(),
            description: String::new(),
            created_by: owner,
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_permission_denied_when_project_does_not_exist() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .create_task(CreateTaskRequest {
            project_id: new_id(),
            title: "t".into(),
            description: String::new(),
            created_by: new_id(),
        })
        .await
        .unwrap_err();
    // Unknown projects are reported like forbidden ones so existence does not leak.
    assert_eq!(err.code(), Code::PermissionDenied);
    assert!(!err.message().to_lowercase().contains("constraint"));
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_invalid_argument_when_project_id_is_not_a_uuid() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .create_task(CreateTaskRequest {
            project_id: "not-a-uuid".into(),
            title: "t".into(),
            description: String::new(),
            created_by: new_id(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_invalid_argument_when_created_by_is_not_a_uuid() {
    let mut h = Harness::start().await;
    let (project, _) = h.project().await;
    let err = h
        .client
        .create_task(CreateTaskRequest {
            project_id: project,
            title: "t".into(),
            description: String::new(),
            created_by: "x".into(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_todo_task_when_input_is_valid() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let task = h
        .client
        .create_task(CreateTaskRequest {
            project_id: project.clone(),
            title: "Write tests".into(),
            description: "all of them".into(),
            created_by: owner,
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(task.project_id, project);
    assert_eq!(task.title, "Write tests");
    assert_eq!(task.description, "all of them");
    assert_eq!(task.status, "todo");
    assert!(task.assignee_id.is_empty());
    assert!(Uuid::parse_str(&task.id).is_ok());
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_returns_not_found_when_task_does_not_exist() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .update_task(update(&new_id(), "t", "done", &new_id()))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_returns_invalid_argument_when_id_is_not_a_uuid() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .update_task(update("nope", "t", "done", &new_id()))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_returns_invalid_argument_when_status_is_unknown() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let err = h
        .client
        .update_task(update(&id, "t", "blocked", &owner))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_keeps_task_unchanged_when_status_is_rejected() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "Original").await;
    let _ = h
        .client
        .update_task(update(&id, "Changed", "blocked", &owner))
        .await
        .unwrap_err();
    let page = h
        .client
        .list_tasks(list(&project, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks[0].title, "Original");
    assert_eq!(page.tasks[0].status, "todo");
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_persists_changes_when_input_is_valid() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "Old").await;
    let updated = h
        .client
        .update_task(UpdateTaskRequest {
            id: id.clone(),
            title: "New".into(),
            description: "desc".into(),
            status: "done".into(),
            updated_by: owner.clone(),
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(updated.id, id);
    assert_eq!(updated.title, "New");
    assert_eq!(updated.description, "desc");
    assert_eq!(updated.status, "done");
    let listed = h
        .client
        .list_tasks(list(&project, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(listed.tasks[0].title, "New");
    assert_eq!(listed.tasks[0].status, "done");
}

#[tokio::test]
#[ignore = "bug: update_task accepts an empty title (tasks/service.rs update has no title check)"]
async fn known_bug_update_task_returns_invalid_argument_when_title_is_empty() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "Title").await;
    let err = h
        .client
        .update_task(update(&id, "", "todo", &owner))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_returns_not_found_when_task_does_not_exist() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .assign_task(AssignTaskRequest {
            id: new_id(),
            assignee_id: new_id(),
            assigned_by: new_id(),
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::NotFound);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_returns_invalid_argument_when_assignee_is_not_a_uuid() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let err = h
        .client
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: "bob".into(),
            assigned_by: owner,
        })
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_returns_task_with_assignee_when_task_exists() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let assignee = new_id();
    let task = h
        .client
        .assign_task(AssignTaskRequest {
            id: id.clone(),
            assignee_id: assignee.clone(),
            assigned_by: owner,
        })
        .await
        .unwrap()
        .into_inner();
    assert_eq!(task.id, id);
    assert_eq!(task.assignee_id, assignee);
}

#[tokio::test]
#[ignore = "bug: assignee_id is empty on update_task/list_tasks responses after assigning (tasks/repository.rs row_to_task)"]
async fn known_bug_list_tasks_includes_assignee_when_task_was_assigned() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let assignee = new_id();
    h.client
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: assignee.clone(),
            assigned_by: owner.clone(),
        })
        .await
        .unwrap();
    let page = h
        .client
        .list_tasks(list(&project, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks[0].assignee_id, assignee);
}

#[tokio::test]
#[ignore = "bug: assignee_id is empty on update_task/list_tasks responses after assigning (tasks/repository.rs row_to_task)"]
async fn known_bug_update_task_includes_assignee_when_task_was_assigned() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let assignee = new_id();
    h.client
        .assign_task(AssignTaskRequest {
            id: id.clone(),
            assignee_id: assignee.clone(),
            assigned_by: owner.clone(),
        })
        .await
        .unwrap();
    let task = h
        .client
        .update_task(update(&id, "t2", "in_progress", &owner))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(task.assignee_id, assignee);
}

#[tokio::test]
#[ignore = "bug: reassigning a task inserts a second task_assignments row instead of replacing (tasks/repository.rs assign)"]
async fn known_bug_assign_task_keeps_single_assignment_when_task_is_reassigned() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    for _ in 0..2 {
        h.client
            .assign_task(AssignTaskRequest {
                id: id.clone(),
                assignee_id: new_id(),
                assigned_by: owner.clone(),
            })
            .await
            .unwrap();
    }
    let db = config::env("TASK_DATABASE_URL").unwrap();
    let pool = sqlx::PgPool::connect(&db).await.unwrap();
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM task_assignments WHERE task_id = $1")
        .bind(Uuid::parse_str(&id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_keeps_single_assignment_when_same_assignee_is_reassigned() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let assignee = new_id();
    for _ in 0..2 {
        h.client
            .assign_task(AssignTaskRequest {
                id: id.clone(),
                assignee_id: assignee.clone(),
                assigned_by: owner.clone(),
            })
            .await
            .unwrap();
    }
    let db = config::env("TASK_DATABASE_URL").unwrap();
    let pool = sqlx::PgPool::connect(&db).await.unwrap();
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM task_assignments WHERE task_id = $1")
        .bind(Uuid::parse_str(&id).unwrap())
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_returns_invalid_argument_when_project_id_is_not_a_uuid() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .list_tasks(list("nope", &new_id(), 10, ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_returns_invalid_argument_when_cursor_is_garbage() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    for bad in ["!!!", "bm90LWEtY3Vyc29y", "a"] {
        let err = h
            .client
            .list_tasks(list(&project, &owner, 10, bad))
            .await
            .unwrap_err();
        assert_eq!(err.code(), Code::InvalidArgument, "cursor {bad}");
    }
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_returns_empty_page_when_project_has_no_tasks() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let page = h
        .client
        .list_tasks(list(&project, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert!(page.tasks.is_empty());
    let info = page.page_info.unwrap();
    assert!(!info.has_next_page);
    assert!(!info.has_previous_page);
    assert!(info.start_cursor.is_empty());
    assert!(info.end_cursor.is_empty());
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_returns_permission_denied_when_project_does_not_exist() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .list_tasks(list(&new_id(), &new_id(), 10, ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::PermissionDenied);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_visits_every_task_once_in_creation_order_when_paging() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let mut created = Vec::new();
    for i in 0..7 {
        created.push(h.task(&project, &owner, &format!("Task {i}")).await);
    }

    let mut seen = Vec::new();
    let mut after = String::new();
    let mut pages = 0;
    loop {
        let page = h
            .client
            .list_tasks(list(&project, &owner, 3, &after))
            .await
            .unwrap()
            .into_inner();
        let info = page.page_info.unwrap();
        assert!(page.tasks.len() <= 3);
        seen.extend(page.tasks.iter().map(|t| t.id.clone()));
        pages += 1;
        assert!(pages <= 3, "pagination did not terminate");
        if !info.has_next_page {
            break;
        }
        assert!(!info.end_cursor.is_empty());
        after = info.end_cursor;
    }

    assert_eq!(pages, 3);
    let unique: HashSet<_> = seen.iter().collect();
    assert_eq!(unique.len(), seen.len(), "duplicate tasks across pages");
    assert_eq!(seen, created, "tasks missing or out of order");
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_sets_page_info_when_page_is_full_and_more_remain() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    for i in 0..3 {
        h.task(&project, &owner, &format!("T{i}")).await;
    }
    let page = h
        .client
        .list_tasks(list(&project, &owner, 2, ""))
        .await
        .unwrap()
        .into_inner();
    let info = page.page_info.unwrap();
    assert_eq!(page.tasks.len(), 2);
    assert!(info.has_next_page);
    assert!(!info.has_previous_page);
    assert!(!info.start_cursor.is_empty());
    assert_ne!(info.start_cursor, info.end_cursor);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_has_no_next_page_when_page_exactly_fits_remaining_tasks() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    for i in 0..2 {
        h.task(&project, &owner, &format!("T{i}")).await;
    }
    let page = h
        .client
        .list_tasks(list(&project, &owner, 2, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 2);
    assert!(!page.page_info.unwrap().has_next_page);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_uses_default_page_size_of_20_when_first_is_zero() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    for i in 0..22 {
        h.task(&project, &owner, &format!("T{i}")).await;
    }
    let page = h
        .client
        .list_tasks(list(&project, &owner, 0, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 20);
    assert!(page.page_info.unwrap().has_next_page);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_caps_page_size_at_100_when_first_is_larger() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    for i in 0..102 {
        h.task(&project, &owner, &format!("T{i}")).await;
    }
    let page = h
        .client
        .list_tasks(list(&project, &owner, 100_000, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 100);
    assert!(page.page_info.unwrap().has_next_page);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_only_returns_tasks_of_requested_project() {
    let mut h = Harness::start().await;
    let (p1, owner) = h.project().await;
    let (p2, other_owner) = h.project().await;
    let mine = h.task(&p1, &owner, "mine").await;
    h.task(&p2, &other_owner, "theirs").await;
    let page = h
        .client
        .list_tasks(list(&p1, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 1);
    assert_eq!(page.tasks[0].id, mine);
}

#[tokio::test]
#[ignore = "bug: has_previous_page is true whenever an after cursor is supplied, even if it points before the first task (tasks/service.rs list)"]
async fn known_bug_list_tasks_has_no_previous_page_when_cursor_precedes_first_task() {
    use task_service::modules::tasks::cursor;

    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    h.task(&project, &owner, "only").await;
    let before_everything = cursor::encode(chrono::DateTime::UNIX_EPOCH, Uuid::nil());
    let page = h
        .client
        .list_tasks(list(&project, &owner, 10, &before_everything))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 1);
    assert!(!page.page_info.unwrap().has_previous_page);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_publishes_task_created_event_when_task_is_created() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "evented").await;
    let ev = h.event_for(&id, "task.created").await;
    assert_eq!(ev.routing_key, "task.created");
    assert_eq!(ev.body["task_id"], id);
    assert_eq!(ev.body["project_id"], project);
    assert_eq!(ev.body["created_by"], owner);
    let at = ev.body["at"].as_str().expect("at is a string");
    assert!(chrono::DateTime::parse_from_rfc3339(at).is_ok());
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_publishes_task_updated_event_when_task_is_updated() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let editor = owner.clone();
    h.client
        .update_task(update(&id, "t2", "done", &editor))
        .await
        .unwrap();
    let ev = h.event_for(&id, "task.updated").await;
    assert_eq!(ev.body["task_id"], id);
    assert_eq!(ev.body["updated_by"], editor);
    assert!(ev.body["at"].is_string());
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_publishes_task_assigned_event_when_task_is_assigned() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let assignee = new_id();
    let assigner = owner.clone();
    h.client
        .assign_task(AssignTaskRequest {
            id: id.clone(),
            assignee_id: assignee.clone(),
            assigned_by: assigner.clone(),
        })
        .await
        .unwrap();
    let ev = h.event_for(&id, "task.assigned").await;
    assert_eq!(ev.body["task_id"], id);
    assert_eq!(ev.body["assignee_id"], assignee);
    assert_eq!(ev.body["assigned_by"], assigner);
    assert!(ev.body["at"].is_string());
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_publishes_no_event_when_status_is_rejected() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    h.event_for(&id, "task.created").await;
    let _ = h
        .client
        .update_task(update(&id, "t", "blocked", &owner))
        .await
        .unwrap_err();
    // A following valid update must be the next event for this task; the rejected one emitted nothing.
    h.client
        .update_task(update(&id, "t", "done", &owner))
        .await
        .unwrap();
    let ev = h.event_for(&id, "task.updated").await;
    assert_eq!(ev.body["updated_by"], owner);
}

fn access(project_id: &str, user_id: &str) -> CheckProjectAccessRequest {
    CheckProjectAccessRequest {
        project_id: project_id.into(),
        user_id: user_id.into(),
    }
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_allows_when_user_is_owner() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let res = h
        .client
        .check_project_access(access(&project, &owner))
        .await
        .unwrap()
        .into_inner();
    assert!(res.allowed);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_allows_when_user_is_assignee() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let assignee = new_id();
    h.client
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: assignee.clone(),
            assigned_by: owner,
        })
        .await
        .unwrap();
    let res = h
        .client
        .check_project_access(access(&project, &assignee))
        .await
        .unwrap()
        .into_inner();
    assert!(res.allowed);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_denies_when_user_is_a_stranger() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    h.client
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: new_id(),
            assigned_by: owner,
        })
        .await
        .unwrap();
    let res = h
        .client
        .check_project_access(access(&project, &new_id()))
        .await
        .unwrap()
        .into_inner();
    assert!(!res.allowed);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_denies_when_assignee_belongs_to_another_project() {
    let mut h = Harness::start().await;
    let (project_a, _owner_a) = h.project().await;
    let (project_b, owner_b) = h.project().await;
    let id = h.task(&project_b, &owner_b, "t").await;
    let assignee = new_id();
    h.client
        .assign_task(AssignTaskRequest {
            id,
            assignee_id: assignee.clone(),
            assigned_by: owner_b,
        })
        .await
        .unwrap();
    let res = h
        .client
        .check_project_access(access(&project_a, &assignee))
        .await
        .unwrap()
        .into_inner();
    assert!(!res.allowed);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_denies_when_project_does_not_exist() {
    let mut h = Harness::start().await;
    let res = h
        .client
        .check_project_access(access(&new_id(), &new_id()))
        .await
        .unwrap()
        .into_inner();
    assert!(!res.allowed);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_returns_invalid_argument_when_project_id_is_malformed() {
    let mut h = Harness::start().await;
    let err = h
        .client
        .check_project_access(access("not-a-uuid", &new_id()))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn check_project_access_returns_invalid_argument_when_user_id_is_malformed() {
    let mut h = Harness::start().await;
    let (project, _owner) = h.project().await;
    let err = h
        .client
        .check_project_access(access(&project, "bob"))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

/// Creates a project, a task and a member (assigned to that task); returns
/// `(project, owner, member, task)`.
async fn project_with_member(h: &mut Harness) -> (String, String, String, String) {
    let (project, owner) = h.project().await;
    let task = h.task(&project, &owner, "seed").await;
    let member = new_id();
    h.client
        .assign_task(AssignTaskRequest {
            id: task.clone(),
            assignee_id: member.clone(),
            assigned_by: owner.clone(),
        })
        .await
        .unwrap();
    (project, owner, member, task)
}

fn create(project_id: &str, by: &str) -> CreateTaskRequest {
    CreateTaskRequest {
        project_id: project_id.into(),
        title: "t".into(),
        description: String::new(),
        created_by: by.into(),
    }
}

fn assign(id: &str, assignee: &str, by: &str) -> AssignTaskRequest {
    AssignTaskRequest {
        id: id.into(),
        assignee_id: assignee.into(),
        assigned_by: by.into(),
    }
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_returns_permission_denied_when_outsider_self_assigns() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let outsider = new_id();
    let err = h
        .client
        .assign_task(assign(&id, &outsider, &outsider))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::PermissionDenied);

    // No assignment row was written, so the outsider still has no access.
    let res = h
        .client
        .check_project_access(access(&project, &outsider))
        .await
        .unwrap()
        .into_inner();
    assert!(!res.allowed);

    // A legitimate assignment afterwards must be the first task.assigned event for this task;
    // the denied one published nothing.
    let legit = new_id();
    h.client
        .assign_task(assign(&id, &legit, &owner))
        .await
        .unwrap();
    let ev = h.event_for(&id, "task.assigned").await;
    assert_eq!(ev.body["assignee_id"], legit);
    assert_eq!(ev.body["assigned_by"], owner);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_permission_denied_when_caller_is_outsider() {
    let mut h = Harness::start().await;
    let (project, _owner) = h.project().await;
    let err = h
        .client
        .create_task(create(&project, &new_id()))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::PermissionDenied);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_returns_permission_denied_when_caller_is_outsider() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "Original").await;
    let err = h
        .client
        .update_task(update(&id, "Hijacked", "done", &new_id()))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::PermissionDenied);
    let page = h
        .client
        .list_tasks(list(&project, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks[0].title, "Original");

    // A legitimate update afterwards must be the first task.updated event for this task;
    // the denied one published nothing.
    h.client
        .update_task(update(&id, "Legit", "done", &owner))
        .await
        .unwrap();
    let ev = h.event_for(&id, "task.updated").await;
    assert_eq!(ev.body["updated_by"], owner);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_returns_permission_denied_when_caller_is_outsider() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    h.task(&project, &owner, "t").await;
    let err = h
        .client
        .list_tasks(list(&project, &new_id(), 10, ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::PermissionDenied);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn owner_can_create_list_update_and_assign_when_project_is_theirs() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h
        .client
        .create_task(create(&project, &owner))
        .await
        .unwrap()
        .into_inner()
        .id;
    let page = h
        .client
        .list_tasks(list(&project, &owner, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 1);
    h.client
        .update_task(update(&id, "t2", "done", &owner))
        .await
        .unwrap();
    let assignee = new_id();
    let task = h
        .client
        .assign_task(assign(&id, &assignee, &owner))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(task.assignee_id, assignee);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn member_can_create_list_and_update_when_assigned_a_task() {
    let mut h = Harness::start().await;
    let (project, _owner, member, seed) = project_with_member(&mut h).await;
    let created = h
        .client
        .create_task(create(&project, &member))
        .await
        .unwrap()
        .into_inner();
    let page = h
        .client
        .list_tasks(list(&project, &member, 10, ""))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(page.tasks.len(), 2);
    let updated = h
        .client
        .update_task(update(&seed, "by member", "in_progress", &member))
        .await
        .unwrap()
        .into_inner();
    assert_eq!(updated.title, "by member");
    assert_ne!(created.id, seed);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_returns_permission_denied_when_caller_is_only_a_member() {
    let mut h = Harness::start().await;
    let (_project, _owner, member, seed) = project_with_member(&mut h).await;
    let err = h
        .client
        .assign_task(assign(&seed, &new_id(), &member))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::PermissionDenied);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn create_task_returns_invalid_argument_when_caller_is_empty() {
    let mut h = Harness::start().await;
    let (project, _owner) = h.project().await;
    let err = h
        .client
        .create_task(create(&project, ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn update_task_returns_invalid_argument_when_caller_is_empty() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let err = h
        .client
        .update_task(update(&id, "t2", "done", ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn assign_task_returns_invalid_argument_when_caller_is_empty() {
    let mut h = Harness::start().await;
    let (project, owner) = h.project().await;
    let id = h.task(&project, &owner, "t").await;
    let err = h
        .client
        .assign_task(assign(&id, &new_id(), ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}

#[tokio::test]
#[ignore = "requires Postgres + RabbitMQ (make up)"]
async fn list_tasks_returns_invalid_argument_when_caller_is_empty() {
    let mut h = Harness::start().await;
    let (project, _owner) = h.project().await;
    let err = h
        .client
        .list_tasks(list(&project, "", 10, ""))
        .await
        .unwrap_err();
    assert_eq!(err.code(), Code::InvalidArgument);
}
