//! What each role may do in a workspace.

use redthread_core::Role;
use redthread_service::ServiceError;
use redthread_tests::{PASSWORD, TestServer};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

#[sqlx::test(migrations = false)]
async fn each_role_allows_what_it_should_and_nothing_more(
    _: PgPoolOptions,
    database: PgConnectOptions,
) {
    let server = TestServer::start(&database).await;
    let workspace = server.add_person("owner").await;
    let email = "ada@example.com";
    server.operator.add_user(email, PASSWORD).await.unwrap();
    let mut client = server.client();
    client.log_in(email, PASSWORD).await;
    let context = server
        .service
        .authenticate(&client.cookies["redthread_access"])
        .unwrap();
    let path = format!("/api/workspaces/{workspace}");

    for needed in [Role::View, Role::Edit, Role::Admin] {
        let refused = server.service.require_role(&context, workspace, needed);
        assert!(matches!(refused.await, Err(ServiceError::NotFound)));
    }
    assert_eq!(client.get(&path).await.status, 404);

    // The same login throughout: a role counts from the next request on, up or down.
    for (role, allowed) in [
        (Role::Admin, [true, true, true]),
        (Role::Edit, [true, true, false]),
        (Role::View, [true, false, false]),
    ] {
        server
            .operator
            .set_role(email, "owner's workspace", role)
            .await
            .unwrap();
        for (needed, allowed) in [Role::View, Role::Edit, Role::Admin]
            .into_iter()
            .zip(allowed)
        {
            let result = server
                .service
                .require_role(&context, workspace, needed)
                .await;
            match result {
                Ok(found) => assert!(allowed && found.role == role, "{role:?} got {needed:?}"),
                Err(ServiceError::Forbidden) => assert!(!allowed, "{role:?} lacks {needed:?}"),
                Err(other) => panic!("{other}"),
            }
        }
        let reply = client.get(&path).await;
        assert_eq!(reply.status, 200);
        assert_eq!(reply.json()["role"], role.as_str());
        let list = client.get("/api/workspaces").await.json();
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["name"], "owner's workspace");
    }
}
