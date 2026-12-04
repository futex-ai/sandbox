//! Capability replies must advertise the exact shared dynamic viewport range.

use sandbox_interface::ScreenStackCapabilities;

use super::capabilities;

#[test]
fn capabilities_enable_resize_for_the_shared_viewport() {
    for (case, reply) in [
        (
            "exact reply",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "extra fields",
            r#"{"version":1,"other":null,"features":{"dynamic_resize":true,"other":null},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400,"other":null}}"#,
        ),
    ] {
        assert_eq!(
            capabilities(reply.as_bytes()),
            ScreenStackCapabilities {
                dynamic_resize: true,
            },
            "{case}"
        );
    }
}

#[test]
fn capabilities_refuse_unsupported_replies() {
    for (case, reply) in [
        (
            "array envelope",
            r#"[1,{"dynamic_resize":true},{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}]"#,
        ),
        (
            "array features",
            r#"{"version":1,"features":[true],"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "array viewport",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":[320,3840,240,2160,8294400]}"#,
        ),
        (
            "wrong version",
            r#"{"version":2,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "disabled resize",
            r#"{"version":1,"features":{"dynamic_resize":false},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "off-by-one area",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294399}}"#,
        ),
        (
            "narrowed min_width",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":321,"max_width":3840,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "narrowed max_width",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3839,"min_height":240,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "narrowed min_height",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":241,"max_height":2160,"max_pixels":8294400}}"#,
        ),
        (
            "narrowed max_height",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":320,"max_width":3840,"min_height":240,"max_height":2159,"max_pixels":8294400}}"#,
        ),
        (
            "built-in desktop range",
            r#"{"version":1,"features":{"dynamic_resize":true},"viewport":{"min_width":800,"max_width":2560,"min_height":600,"max_height":1600,"max_pixels":4096000}}"#,
        ),
    ] {
        assert_eq!(
            capabilities(reply.as_bytes()),
            ScreenStackCapabilities::default(),
            "{case}"
        );
    }
}
