use std::error::Error;
use std::iter;

/// Joins the messages of `error` and the errors that caused it, outermost
/// first.
pub(crate) fn chain(error: &(dyn Error + 'static)) -> String {
    iter::successors(Some(error), |&e| e.source())
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(": ")
}

#[cfg(test)]
mod tests {
    use std::io;

    use nirvana_core::NirvanaError;

    use super::*;

    #[test]
    fn chain_joins_the_error_and_its_sources() {
        let error = NirvanaError::from(io::Error::other("disk full"));
        assert_eq!(chain(&error), "I/O error: disk full");
    }
}
