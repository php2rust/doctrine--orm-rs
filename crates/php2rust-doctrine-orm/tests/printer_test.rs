//! `Query\Printer`: no upstream test calls it. The expected output is
//! read from Printer.php: four spaces per level, one line per call.
//!
//! Upstream: none (doctrine/orm src/Query/Printer.php)

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "test helpers; a panic is a test failure"
)]

use std::io::Write;
use std::sync::{Arc, Mutex};

use php2rust_doctrine_orm::query::Printer;

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

#[test]
fn prints_productions_indented() {
    let out = Captured::default();
    let mut printer = Printer::with_output(false, Box::new(out.clone()));
    printer.start_production("QueryLanguage").unwrap();
    printer.start_production("SelectStatement").unwrap();
    printer.println("u").unwrap();
    printer.end_production().unwrap();
    printer.end_production().unwrap();

    assert_eq!(
        out.text(),
        "(QueryLanguage\n    (SelectStatement\n        u\n    )\n)\n"
    );
}

#[test]
fn silent_prints_nothing() {
    let out = Captured::default();
    let mut printer = Printer::with_output(true, Box::new(out.clone()));
    printer.start_production("QueryLanguage").unwrap();
    printer.end_production().unwrap();
    printer.end_production().unwrap();

    assert_eq!(out.text(), "");
}

#[test]
fn end_below_zero_is_str_repeats_value_error() {
    let mut printer = Printer::with_output(false, Box::new(Captured::default()));
    let e = printer.end_production().unwrap_err();
    assert_eq!(e.class, "ValueError");
    assert_eq!(
        e.message.as_bytes(),
        b"str_repeat(): Argument #2 ($times) must be greater than or equal to 0"
    );
}
