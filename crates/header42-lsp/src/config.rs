//! User settings, and resolution of the author written into headers.

use header42::Author;
use serde::Deserialize;
use serde_json::Value;

/// Login used when neither the settings nor the environment provide one.
pub const DEFAULT_LOGIN: &str = "marvin";

/// Domain of the e-mail address derived from the login when none is set.
pub const DEFAULT_EMAIL_DOMAIN: &str = "student.42.fr";

/// Key under which the settings may be nested, e.g. `{ "header42": { … } }`.
const SECTION: &str = "header42";

/// Settings received from the editor, through `initializationOptions` or
/// `workspace/didChangeConfiguration`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 42 login. Defaults to `$USER`.
    pub username: Option<String>,
    /// E-mail address. Defaults to `<login>@student.42.fr`.
    pub email: Option<String>,
}

impl Settings {
    /// Parses settings given either directly or nested under `header42`.
    /// `null` yields the defaults.
    ///
    /// # Errors
    ///
    /// Fails if the value is neither `null` nor a settings object.
    pub fn from_value(value: Value) -> serde_json::Result<Self> {
        match value {
            Value::Null => Ok(Self::default()),
            Value::Object(mut map) if map.contains_key(SECTION) => {
                Self::from_value(map.remove(SECTION).unwrap_or_default())
            }
            other => serde_json::from_value(other),
        }
    }

    /// Resolves the author, falling back on the environment, then on defaults.
    ///
    /// `env` looks up an environment variable; it is a parameter so that the
    /// resolution can be tested deterministically.
    pub fn author(&self, env: impl Fn(&str) -> Option<String>) -> Author {
        let login = non_blank(self.username.as_deref())
            .or_else(|| non_blank(env("USER").as_deref()))
            .or_else(|| non_blank(env("USERNAME").as_deref()))
            .unwrap_or_else(|| DEFAULT_LOGIN.to_owned());
        let email = non_blank(self.email.as_deref())
            .unwrap_or_else(|| format!("{login}@{DEFAULT_EMAIL_DOMAIN}"));
        Author { login, email }
    }
}

fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn no_env(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn parses_flat_and_nested_settings() {
        let expected = Settings {
            username: Some("jdoe".into()),
            email: Some("jdoe@42.fr".into()),
        };
        let flat = json!({ "username": "jdoe", "email": "jdoe@42.fr" });
        let nested = json!({ "header42": flat.clone() });
        assert_eq!(Settings::from_value(flat).unwrap(), expected);
        assert_eq!(Settings::from_value(nested).unwrap(), expected);
    }

    #[test]
    fn null_and_empty_objects_yield_defaults() {
        assert_eq!(
            Settings::from_value(Value::Null).unwrap(),
            Settings::default()
        );
        assert_eq!(
            Settings::from_value(json!({})).unwrap(),
            Settings::default()
        );
    }

    #[test]
    fn malformed_settings_are_rejected() {
        assert!(Settings::from_value(json!({ "username": 42 })).is_err());
    }

    #[test]
    fn settings_take_precedence_over_environment() {
        let settings = Settings {
            username: Some("jdoe".into()),
            email: Some("john@example.com".into()),
        };
        let author = settings.author(|_| Some("ignored".into()));
        assert_eq!(author.login, "jdoe");
        assert_eq!(author.email, "john@example.com");
    }

    #[test]
    fn login_falls_back_on_user_then_default() {
        let from_env = Settings::default().author(|name| (name == "USER").then(|| "env".into()));
        assert_eq!(from_env.login, "env");
        assert_eq!(from_env.email, "env@student.42.fr");

        assert_eq!(Settings::default().author(no_env).login, DEFAULT_LOGIN);
    }

    #[test]
    fn blank_values_are_ignored() {
        let settings = Settings {
            username: Some("  ".into()),
            email: Some(String::new()),
        };
        let author = settings.author(no_env);
        assert_eq!(author.login, DEFAULT_LOGIN);
        assert_eq!(author.email, "marvin@student.42.fr");
    }
}
