//! A parse tree printer for Doctrine Query Language parser.
//!
//! PHP's `echo` writes to the script's output; here the printer writes to
//! standard output, or to the writer given to [`Printer::with_output`]. A
//! failed write is ignored, as `echo` ignores one.
//!
//! Upstream: doctrine/orm src/Query/Printer.php

use std::io::{self, Write};

use php2rs_compatibility_tools::value::Thrown;

/// `Doctrine\ORM\Query\Printer`.
pub struct Printer {
    /// Current indentation level.
    indent: i64,
    /// Parse tree will not be printed if true.
    silent: bool,
    output: Box<dyn Write + Send>,
}

impl Printer {
    /// Constructs a new parse tree printer that writes to standard output.
    pub fn new(silent: bool) -> Self {
        Self::with_output(silent, Box::new(io::stdout()))
    }

    /// Constructs a new parse tree printer that writes to `output`.
    pub fn with_output(silent: bool, output: Box<dyn Write + Send>) -> Self {
        Self {
            indent: 0,
            silent,
            output,
        }
    }

    /// Prints an opening parenthesis followed by production name and
    /// increases indentation level by one.
    ///
    /// This method is called before executing a production.
    pub fn start_production(&mut self, name: &str) -> Result<(), Thrown> {
        self.println(&format!("({name}"))?;
        self.indent += 1;
        Ok(())
    }

    /// Decreases indentation level by one and prints a closing parenthesis.
    ///
    /// This method is called after executing a production.
    pub fn end_production(&mut self) -> Result<(), Thrown> {
        self.indent -= 1;
        self.println(")")
    }

    /// Prints text indented with spaces depending on current indentation
    /// level.
    ///
    /// Below indentation level zero (more ends than starts), PHP's
    /// `str_repeat()` throws its `ValueError`.
    pub fn println(&mut self, text: &str) -> Result<(), Thrown> {
        if !self.silent {
            let Ok(times) = usize::try_from(self.indent) else {
                return Err(Thrown::new(
                    "ValueError",
                    "str_repeat(): Argument #2 ($times) must be greater than or equal to 0",
                    0,
                ));
            };
            let line = format!("{}{text}\n", "    ".repeat(times));
            let _ = self.output.write_all(line.as_bytes());
        }
        Ok(())
    }
}
