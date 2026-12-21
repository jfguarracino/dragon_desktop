//! Unit tests for `bes-theme-manager` (themes, backgrounds, display topology, and Appearance UI).

use std::sync::Mutex;

pub(super) static BESOS_ENV_LOCK: Mutex<()> = Mutex::new(());

#[path = "tests/appearance_tests.rs"]
mod appearance_tests;
#[path = "tests/display_tests.rs"]
mod display_tests;
#[path = "tests/theme_tests.rs"]
mod theme_tests;
