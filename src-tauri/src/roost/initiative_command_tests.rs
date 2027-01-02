//! New-command boundary coverage; existing permission tests are untouched.
use crate::roost_planning_window;
#[test]
fn initiative_commands_require_the_main_window() {
    assert!(roost_planning_window("main").is_ok());
    for label in ["", "quick", "pip", "artifact", "main-other", "Main"] {
        assert!(roost_planning_window(label).is_err(), "{label}");
    }
}
