//! Validate Boat's token cleanup on real controller startup files.

use sandbox_boat::BoatSandboxBackend;

use super::{fixture::Fixture, image_fixture, terminal_fixture::assert_result};

const SCRIPT: &str = include_str!("image_storage_fixture.py");

fn run(case: &str) {
    let result = image_fixture::run_with_helpers(
        &Fixture::new(),
        SCRIPT,
        case,
        BoatSandboxBackend::image_helper_source(),
    );
    assert_result(&result, 0, b"");
}

#[test]
fn image_token_cleanup_refuses_a_startup_symlink_and_preserves_the_target() {
    run("token-symlink");
}

#[test]
fn image_token_cleanup_edits_token_words_and_preserves_owner_and_mode() {
    run("token-rewrite");
}

#[test]
fn image_token_cleanup_refuses_residual_token_text_without_rewriting_startup_files() {
    run("token-residue");
}

#[test]
fn image_token_cleanup_uses_logical_lines_in_here_documents() {
    run("token-continued-heredoc");
}

#[test]
fn image_token_cleanup_treats_carriage_return_as_part_of_a_here_document_line() {
    run("token-cr-heredoc");
}

#[test]
fn image_token_cleanup_preserves_ansi_c_quotes_and_stops_at_them_in_profile() {
    run("token-ansi-quote");
}

#[test]
fn image_token_cleanup_removes_a_token_word_with_an_embedded_carriage_return() {
    run("token-cr-value");
}

#[test]
fn image_token_cleanup_checks_both_startup_files_before_replacing_either() {
    run("token-preflight");
}
