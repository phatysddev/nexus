use nexus_core::NexusError;
// IPC rejections have historically been serialized as strings.
pub fn ipc_error(err: impl Into<NexusError>) -> String {
    err.into().to_string()
}
pub fn err_str(err: impl std::fmt::Display) -> String {
    ipc_error(err.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn errors_stay_redacted_json_strings() {
        let err = ipc_error(NexusError::from("invalid sk-12345678"));
        assert_eq!(serde_json::to_value(err).unwrap(), "invalid [REDACTED]");
    }
}
