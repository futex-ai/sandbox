//! Defined status mappings of non-success responses.

use crate::error::Error;

use super::{mutation_status, read_status};

#[test]
fn preserves_confirmed_rejections_and_keeps_unknown_mutations_ambiguous() {
    for status in [400, 402, 409] {
        assert!(
            matches!(read_status(status), Error::InvalidRequest),
            "read {status}"
        );
        assert!(
            matches!(mutation_status(status), Error::InvalidRequest),
            "mutation {status}"
        );
    }
    for status in [401, 403] {
        assert!(
            matches!(read_status(status), Error::Unauthorized),
            "read {status}"
        );
        assert!(
            matches!(mutation_status(status), Error::Unauthorized),
            "mutation {status}"
        );
    }
    assert!(matches!(read_status(404), Error::NotFound));
    assert!(matches!(mutation_status(404), Error::NotFound));
    for status in [307, 429, 500, 503] {
        assert!(
            matches!(read_status(status), Error::Unavailable),
            "read {status}"
        );
        assert!(
            matches!(mutation_status(status), Error::DeliveryAmbiguous),
            "mutation {status}"
        );
    }
}
