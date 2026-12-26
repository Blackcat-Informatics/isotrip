// SPDX-FileCopyrightText: 2026 Blackcat Informatics® Inc.
// SPDX-License-Identifier: MIT OR Apache-2.0 OR MulanPSL-2.0

//! Immutable Python buffers and a thread-safe stop request.
#![forbid(unsafe_code)]

use pyo3::{prelude::*, types::PyBytes};

/// A stop request is latched. Create a fresh token for another attempt.
#[pyclass(frozen, module = "isotrip")]
#[derive(Default)]
struct Cancellation(isotrip::Cancellation);

#[pymethods]
impl Cancellation {
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// Request cancellation, including from a different Python thread.
    fn cancel(&self) {
        self.0.cancel();
    }
}

/// Run one command and return the exact UTF-8 reply, including refusals.
#[pyfunction]
#[pyo3(signature = (command, stop=None))]
fn execute<'py>(
    py: Python<'py>,
    command: &Bound<'py, PyBytes>,
    stop: Option<&Cancellation>,
) -> PyResult<Bound<'py, PyBytes>> {
    let bytes = command.as_bytes();
    let local = Cancellation::default();
    let token = &stop.unwrap_or(&local).0;
    let result = py.detach(|| isotrip::execute(bytes, token));
    PyBytes::new_with(py, result.len(), |out| {
        out.copy_from_slice(&result);
        Ok(())
    })
}

#[pymodule(name = "_native")]
fn native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<Cancellation>()?;
    module.add_function(wrap_pyfunction!(execute, module)?)
}
