//! Pure domain boundary for the spec graph and verification loop.

#[cfg(test)]
mod tests {
    #[test]
    fn bootstrap_coverage_smoke() {
        assert_eq!(env!("CARGO_PKG_NAME"), "monst-domain");
    }
}
