//! Request signatures for the Last.fm methods that need authentication.

use std::collections::BTreeMap;

use crate::config::Config;
use crate::error::{LastFmError, Result};
use crate::url_builder::QueryParams;

/// Compute the `api_sig` of a request.
///
/// Last.fm builds the signature in this way: sort the parameters by name, join each name
/// with its value, add the API secret at the end, and take the MD5 hash in lowercase
/// hexadecimal. The parameters `format` and `callback` are not part of the signature.
/// The caller must call this function before it adds `api_sig` to the parameters.
pub(crate) fn sign(params: &QueryParams, secret: &str) -> String {
    let sorted: BTreeMap<&str, &str> = params
        .iter()
        .filter(|(name, _)| !matches!(name.as_str(), "format" | "callback" | "api_sig"))
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();

    let mut payload = String::new();
    for (name, value) in sorted {
        payload.push_str(name);
        payload.push_str(value);
    }
    payload.push_str(secret);

    format!("{:x}", md5::compute(payload.as_bytes()))
}

/// Build the signed parameters of a request.
///
/// The result has `method`, `api_key`, the parameters in `extra`, `api_sig` and
/// `format=json`. If `with_session` is true, the result also has the session key `sk`.
///
/// # Errors
/// Returns [`LastFmError::Config`] if the API secret is not set, or if `with_session` is
/// true and the session key is not set.
pub(crate) fn signed_params(
    config: &Config,
    method: &str,
    extra: impl IntoIterator<Item = (String, String)>,
    with_session: bool,
) -> Result<QueryParams> {
    let secret = config.api_secret().ok_or_else(|| {
        LastFmError::Config(
            "this method needs an API secret. Set it with ConfigBuilder::api_secret or the \
             LAST_FM_API_SECRET environment variable"
                .to_string(),
        )
    })?;

    let mut params = QueryParams::new();
    params.insert("method".to_string(), method.to_string());
    params.insert("api_key".to_string(), config.api_key().to_string());
    params.extend(extra);

    if with_session {
        let session_key = config.session_key().ok_or_else(|| {
            LastFmError::Config(
                "this method needs a session key. Set it with ConfigBuilder::session_key or \
                 the LAST_FM_SESSION_KEY environment variable. The methods auth_token and \
                 auth_session give a session key"
                    .to_string(),
            )
        })?;
        params.insert("sk".to_string(), session_key.to_string());
    }

    let signature = sign(&params, secret);
    params.insert("api_sig".to_string(), signature);
    params.insert("format".to_string(), "json".to_string());

    Ok(params)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::config::ConfigBuilder;

    fn params(pairs: &[(&str, &str)]) -> QueryParams {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
            .collect()
    }

    #[test]
    fn test_sign_sorts_the_parameters_and_appends_the_secret() {
        // md5("api_keyxxxmethodauth.getSessiontokenyyyzzz")
        let signature = sign(
            &params(&[
                ("token", "yyy"),
                ("method", "auth.getSession"),
                ("api_key", "xxx"),
            ]),
            "zzz",
        );

        assert_eq!(signature, "75df1fdb6b738160924a52b1732fdde7");
    }

    #[test]
    fn test_sign_uses_the_raw_values_and_the_array_names() {
        let signature = sign(
            &params(&[
                ("track[0]", "Hoppípolla"),
                ("timestamp[0]", "1700000000"),
                ("sk", "123"),
                ("method", "track.scrobble"),
                ("artist[0]", "Sigur Rós"),
                ("api_key", "abc"),
            ]),
            "secret",
        );

        assert_eq!(signature, "41d88b7b3faf714ffbd859b37c22c055");
    }

    #[test]
    fn test_sign_ignores_format_callback_and_api_sig() {
        let base = params(&[("method", "m"), ("api_key", "k")]);
        let mut extra = base.clone();
        extra.insert("format".to_string(), "json".to_string());
        extra.insert("callback".to_string(), "cb".to_string());
        extra.insert("api_sig".to_string(), "old".to_string());

        assert_eq!(sign(&base, "s"), sign(&extra, "s"));
    }

    #[test]
    fn test_signed_params_need_the_secret() {
        let config = ConfigBuilder::new().api_key("k").build().unwrap();
        if config.api_secret().is_some() {
            // The environment of this machine sets LAST_FM_API_SECRET
            return;
        }

        let error = signed_params(&config, "auth.getToken", [], false).unwrap_err();
        assert!(matches!(error, LastFmError::Config(m) if m.contains("API secret")));
    }

    #[test]
    fn test_signed_params_need_the_session_key_when_asked() {
        let config = ConfigBuilder::new()
            .api_key("k")
            .api_secret("s")
            .build()
            .unwrap();
        if config.session_key().is_some() {
            return;
        }

        assert!(signed_params(&config, "track.love", [], false).is_ok());
        let error = signed_params(&config, "track.love", [], true).unwrap_err();
        assert!(matches!(error, LastFmError::Config(m) if m.contains("session key")));
    }

    #[test]
    fn test_signed_params_hold_the_signature_and_the_format() {
        let config = ConfigBuilder::new()
            .api_key("xxx")
            .api_secret("zzz")
            .session_key("sess")
            .build()
            .unwrap();

        let params = signed_params(
            &config,
            "track.love",
            [("artist".to_string(), "A".to_string())],
            true,
        )
        .unwrap();

        assert_eq!(params["method"], "track.love");
        assert_eq!(params["sk"], "sess");
        assert_eq!(params["format"], "json");

        // The signature matches the parameters without `api_sig` and `format`
        let mut unsigned = params.clone();
        unsigned.remove("api_sig");
        assert_eq!(params["api_sig"], sign(&unsigned, "zzz"));
    }
}
