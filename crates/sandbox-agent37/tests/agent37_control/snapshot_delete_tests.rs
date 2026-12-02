//! Authorization at the template deletion boundary.

use sandbox_agent37::Agent37AdapterError;
use sandbox_interface::{ProviderRef, SandboxSnapshots};

use super::{
    create_tests::assert_adapter_error,
    snapshot_fixture::{PINNED, TEMPLATE, template},
    support::{API_KEY, Fixture, Reply, assertions::assert_requests},
};

#[tokio::test]
async fn template_delete_preserves_control_authorization_refusals() {
    let fixture = Fixture::start().await;
    for (status, code) in [(401, "invalid_api_key"), (403, "ip_not_allowed")] {
        fixture.server.reply(Reply::json(200, template("ready")));
        fixture.server.reply(Reply::error(status, code));

        let error = fixture
            .backend
            .delete_snapshot(ProviderRef::new(PINNED))
            .await
            .unwrap_err();
        assert_adapter_error(&error, |error| {
            matches!(error, Agent37AdapterError::Unauthorized)
        });
        let diagnostics = format!("{error:?} {error}");
        assert!(!diagnostics.contains(API_KEY));
        assert!(!diagnostics.contains("/private-error-path"));
    }
    assert_requests(
        &fixture,
        &[("GET", TEMPLATE), ("DELETE", TEMPLATE)].repeat(2),
    );
}
