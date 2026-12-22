// در ویندوز حالت release بدون کنسول اجرا می‌شود.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cinematec_organizer_lib::run();
}
