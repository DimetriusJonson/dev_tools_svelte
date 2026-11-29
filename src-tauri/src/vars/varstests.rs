use std::collections::HashMap;

use reqwest::Url;
use rusqlite::ffi;

use super::db::duplicate_error;
use super::*;


#[cfg(test)]
pub struct MemorySecrets {
    entries: std::sync::Mutex<HashMap<String, String>>,
}

#[cfg(test)]
impl MemorySecrets {
    pub fn new() -> Self {
        MemorySecrets {
            entries: std::sync::Mutex::new(HashMap::new()),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.lock().unwrap().len()
    }
}

#[cfg(test)]
impl SecretStore for MemorySecrets {
    fn get(&self, id: &str) -> Result<Option<String>, String> {
        Ok(self.entries.lock().unwrap().get(id).cloned())
    }

    fn set(&self, id: &str, value: &str) -> Result<(), String> {
        self.entries
            .lock()
            .unwrap()
            .insert(id.to_string(), value.to_string());
        Ok(())
    }

    fn delete(&self, id: &str) -> Result<(), String> {
        self.entries.lock().unwrap().remove(id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use rusqlite::{params, Connection};

    fn memory_db() -> Connection {
        let connection = Connection::open_in_memory().expect("in-memory database");
        db::init_schema(&connection).expect("schema");
        connection
    }

    fn input(name: &str, secure: bool, value: Option<&str>) -> GlobalVarInput {
        GlobalVarInput {
            name: name.to_string(),
            secure,
            value: value.map(|value| value.to_string()),
        }
    }

    #[test]
    fn creates_and_lists_a_plain_variable() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created = create(
            &conn,
            &secrets,
            &input("base", false, Some("https://example.com")),
        )
        .expect("created");
        assert_eq!(created.name, "base");
        assert!(!created.secure);
        assert_eq!(created.value.as_deref(), Some("https://example.com"));
        assert_eq!(list(&conn).expect("list").len(), 1);
    }

    #[test]
    fn a_secure_variable_keeps_no_value_in_sqlite() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        assert!(created.secure);
        assert_eq!(created.value, None);

        let stored: String = conn
            .query_row(
                "SELECT value FROM global_vars WHERE id = ?1",
                params![created.id],
                |row| row.get(0),
            )
            .expect("stored value");
        assert_eq!(stored, "");
        assert_eq!(secrets.len(), 1);
        assert_eq!(
            secrets.get(&created.id).expect("secret").as_deref(),
            Some("s3cret")
        );
    }

    #[test]
    fn updating_a_secure_variable_writes_the_keyring_only() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("first"))).expect("created");
        let updated = update(
            &conn,
            &secrets,
            &created.id,
            &input("token", true, Some("second")),
        )
        .expect("updated");
        assert_eq!(updated.value, None);
        assert_eq!(
            secrets.get(&created.id).expect("secret").as_deref(),
            Some("second")
        );
    }

    #[test]
    fn plain_to_secure_moves_the_value_and_secure_to_plain_moves_it_back() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("key", false, Some("value"))).expect("created");

        let secured =
            update(&conn, &secrets, &created.id, &input("key", true, None)).expect("secure");
        assert!(secured.secure);
        assert_eq!(secured.value, None);
        assert_eq!(
            secrets.get(&created.id).expect("secret").as_deref(),
            Some("value")
        );

        let unsecured =
            update(&conn, &secrets, &created.id, &input("key", false, None)).expect("plain");
        assert!(!unsecured.secure);
        assert_eq!(unsecured.value.as_deref(), Some("value"));
        assert_eq!(secrets.len(), 0);
    }

    #[test]
    fn renaming_does_not_touch_the_keyring_account() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        let renamed =
            update(&conn, &secrets, &created.id, &input("Token", true, None)).expect("renamed");
        assert_eq!(renamed.name, "Token");
        assert_eq!(secrets.len(), 1);
        assert_eq!(
            secrets.get(&created.id).expect("secret").as_deref(),
            Some("s3cret")
        );
    }

    #[test]
    fn deleting_a_secure_variable_removes_the_secret() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        delete(&conn, &secrets, &created.id).expect("deleted");
        assert_eq!(secrets.len(), 0);
        assert!(list(&conn).expect("list").is_empty());
    }

    #[test]
    fn deleting_a_secure_variable_without_an_entry_still_removes_the_row() {
        // A row whose secret is already gone (no credential store, or an entry deleted
        // outside the app) must still disappear rather than stay undeletable.
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created = create(&conn, &secrets, &input("token", true, None)).expect("secure row");
        assert_eq!(secrets.len(), 0);
        delete(&conn, &secrets, &created.id).expect("deleted");
        assert!(list(&conn).expect("list").is_empty());
    }

    #[test]
    fn secure_to_plain_with_a_revealed_value_writes_that_value() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        let moved = update(
            &conn,
            &secrets,
            &created.id,
            &input("token", false, Some("typed")),
        )
        .expect("moved");
        assert_eq!(moved.value.as_deref(), Some("typed"));
        assert_eq!(secrets.len(), 0);
    }

    #[test]
    fn secure_to_plain_with_an_empty_value_leaves_the_column_empty() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        let moved = update(
            &conn,
            &secrets,
            &created.id,
            &input("token", false, Some("")),
        )
        .expect("moved");
        assert_eq!(moved.value.as_deref(), Some(""));
        assert_eq!(secrets.len(), 0);
    }

    #[test]
    fn a_duplicate_name_in_another_case_is_refused() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        create(&conn, &secrets, &input("Token", false, Some("a"))).expect("first");
        let error = create(&conn, &secrets, &input("token", false, Some("b"))).unwrap_err();
        assert_eq!(error, "duplicate-name:token");
    }

    #[test]
    fn an_invalid_name_is_refused() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        assert_eq!(
            create(&conn, &secrets, &input("a b", false, None)).unwrap_err(),
            "invalid-name:a b"
        );
        assert_eq!(
            create(&conn, &secrets, &input("", false, None)).unwrap_err(),
            "invalid-name:"
        );
        assert_eq!(
            create(&conn, &secrets, &input("1x", false, None)).unwrap_err(),
            "invalid-name:1x"
        );
    }

    #[test]
    fn a_secure_value_over_the_limit_is_refused() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let long = "a".repeat(MAX_SECRET_CHARS + 1);
        assert_eq!(
            create(&conn, &secrets, &input("token", true, Some(&long))).unwrap_err(),
            "secret-too-large"
        );
        assert_eq!(secrets.len(), 0);

        // The limit counts characters, as the localized message promises, so a multibyte
        // secret of the same length is refused too — and one that fits is accepted even
        // though it is twice as many bytes.
        let cyrillic = "т".repeat(MAX_SECRET_CHARS + 1);
        assert_eq!(
            create(&conn, &secrets, &input("token", true, Some(&cyrillic))).unwrap_err(),
            "secret-too-large"
        );
        let fits = "т".repeat(MAX_SECRET_CHARS);
        assert_eq!(fits.len(), MAX_SECRET_CHARS * 2);
        create(&conn, &secrets, &input("token", true, Some(&fits))).expect("fits");
    }

    #[test]
    fn the_limit_applies_to_every_write_into_the_secret_store() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let long = "a".repeat(MAX_SECRET_CHARS + 1);

        let secure = create(&conn, &secrets, &input("token", true, Some("first"))).expect("secure");
        assert_eq!(
            update(
                &conn,
                &secrets,
                &secure.id,
                &input("token", true, Some(&long))
            )
            .unwrap_err(),
            "secret-too-large"
        );
        assert_eq!(
            secrets.get(&secure.id).expect("secret").as_deref(),
            Some("first")
        );

        let plain = create(&conn, &secrets, &input("base", false, Some("x"))).expect("plain");
        assert_eq!(
            update(
                &conn,
                &secrets,
                &plain.id,
                &input("base", true, Some(&long))
            )
            .unwrap_err(),
            "secret-too-large"
        );
        assert_eq!(secrets.len(), 1);
        assert_eq!(
            conn.query_row(
                "SELECT value FROM global_vars WHERE id = ?1",
                params![plain.id],
                |row| row.get::<_, String>(0)
            )
            .expect("stored"),
            "x"
        );
    }

    #[test]
    fn moving_a_long_secret_out_of_the_store_is_not_limited() {
        // SQLite has no size limit, so the keyring's cap must not block secure -> plain.
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let long = "a".repeat(MAX_SECRET_CHARS + 1);
        let created =
            create(&conn, &secrets, &input("token", true, Some("short"))).expect("secure");
        secrets.set(&created.id, &long).expect("secret");

        let moved =
            update(&conn, &secrets, &created.id, &input("token", false, None)).expect("moved");
        assert!(!moved.secure);
        assert_eq!(moved.value.as_deref(), Some(long.as_str()));
        assert_eq!(secrets.len(), 0);
    }

    #[test]
    fn list_never_answers_a_secure_value_but_reveal_does() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        assert_eq!(list(&conn).expect("list")[0].value, None);
        assert_eq!(
            reveal(&conn, &secrets, &created.id).expect("reveal"),
            "s3cret"
        );
    }

    #[test]
    fn list_is_ordered_by_name_ignoring_case() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        create(&conn, &secrets, &input("zeta", false, Some("1"))).expect("zeta");
        create(&conn, &secrets, &input("Alpha", false, Some("2"))).expect("alpha");
        create(&conn, &secrets, &input("beta", false, Some("3"))).expect("beta");
        let names: Vec<String> = list(&conn)
            .expect("list")
            .into_iter()
            .map(|var| var.name)
            .collect();
        assert_eq!(
            names,
            vec!["Alpha".to_string(), "beta".to_string(), "zeta".to_string()]
        );
    }

    #[test]
    fn load_values_reports_a_missing_secret_and_an_unknown_name() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        conn.execute("DELETE FROM global_vars WHERE id = ?1", params![created.id])
            .expect("delete");
        assert_eq!(
            load_values(&conn, &secrets, &["token".to_string()]).unwrap_err(),
            "unknown-var:token"
        );

        create(&conn, &secrets, &input("token", true, None)).expect("secure row without a secret");
        assert_eq!(
            load_values(&conn, &secrets, &["TOKEN".to_string()]).unwrap_err(),
            "secret-missing:token"
        );
    }

    #[test]
    fn load_values_masks_secure_values_for_the_dump() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        create(&conn, &secrets, &input("base", false, Some("https://a"))).expect("plain");
        create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("secure");
        let values = load_values(&conn, &secrets, &["base".to_string(), "token".to_string()])
            .expect("values");
        assert_eq!(values.real.get("base").unwrap(), "https://a");
        assert_eq!(values.masked.get("base").unwrap(), "https://a");
        assert_eq!(values.real.get("token").unwrap(), "s3cret");
        assert_eq!(values.masked.get("token").unwrap(), SECRET_MASK);
    }

    #[test]
    fn a_name_mentioned_twice_is_read_once() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("secure");
        let values = load_values(
            &conn,
            &secrets,
            &[
                "token".to_string(),
                "TOKEN".to_string(),
                "Token".to_string(),
            ],
        )
        .expect("values");
        assert_eq!(values.real.len(), 1);
        assert_eq!(values.masked.len(), 1);
    }

    #[test]
    fn substitution_is_case_insensitive_and_single_pass() {
        let mut values = HashMap::new();
        values.insert("token".to_string(), "s3cret".to_string());
        values.insert("other".to_string(), "{{token}}".to_string());

        assert_eq!(substitute("{{ token }}", &values).unwrap(), "s3cret");
        assert_eq!(
            substitute("Bearer {{TOKEN}} and {{token}}", &values).unwrap(),
            "Bearer s3cret and s3cret"
        );
        // A value is never rescanned, so `other` stays literal.
        assert_eq!(substitute("{{other}}", &values).unwrap(), "{{token}}");
    }

    #[test]
    fn a_bad_template_stays_literal() {
        let mut values = HashMap::new();
        values.insert("b".to_string(), "v".to_string());
        assert_eq!(substitute("{{ a b }}", &values).unwrap(), "{{ a b }}");
        assert_eq!(substitute("{{a{{b}}}}", &values).unwrap(), "{{av}}");
        assert_eq!(substitute("{{", &values).unwrap(), "{{");
        assert_eq!(substitute("{{token", &values).unwrap(), "{{token");
    }

    #[test]
    fn an_unknown_template_is_an_error() {
        let values = HashMap::new();
        assert_eq!(
            substitute("{{missing}}", &values).unwrap_err(),
            "unknown-var:missing"
        );
    }

    #[test]
    fn names_are_collected_without_repeating() {
        assert_eq!(
            template_names("{{a}} {{ a }} {{b}} {{ a b }} {{1}}"),
            vec!["a".to_string(), "b".to_string()]
        );
    }

    #[test]
    fn url_substitution_touches_only_query_values() {
        let mut values = HashMap::new();
        values.insert("q".to_string(), "hello world".to_string());
        let url = Url::parse("https://example.com/path?x=%7B%7Bq%7D%7D&y=1").expect("url");
        let replaced = substitute_url(&url, &values).expect("substituted");
        assert_eq!(replaced.query_pairs().count(), 2);
        assert_eq!(replaced.query_pairs().next().unwrap().1, "hello world");
        assert_eq!(replaced.path(), "/path");
        // The rebuilt query uses the form encoding, so a space in a value becomes `+`.
        assert_eq!(
            replaced.to_string(),
            "https://example.com/path?x=hello+world&y=1"
        );
    }

    #[test]
    fn an_url_without_a_template_is_returned_unchanged() {
        let url = Url::parse("https://example.com/path?a=b%20c").expect("url");
        assert_eq!(
            substitute_url(&url, &HashMap::new())
                .expect("url")
                .to_string(),
            url.to_string()
        );
    }

    #[test]
    fn a_template_in_the_path_or_a_parameter_name_is_rejected() {
        let values = HashMap::new();
        let url = Url::parse("https://example.com/{{segment}}?a=1").expect("url");
        assert_eq!(
            substitute_url(&url, &values).unwrap_err(),
            "unresolved-template:segment"
        );
        let url = Url::parse("https://example.com/p?{{name}}=1").expect("url");
        assert_eq!(
            substitute_url(&url, &values).unwrap_err(),
            "unresolved-template:name"
        );
    }

    #[test]
    fn a_template_in_the_host_is_rejected() {
        // `Url::parse` keeps a typed brace in the host literally and decodes an
        // already-encoded one, so both spellings reach the same check.
        let values = HashMap::new();
        let url = Url::parse("https://{{token}}/x").expect("url");
        assert_eq!(url.host_str(), Some("{{token}}"));
        assert_eq!(
            substitute_url(&url, &values).unwrap_err(),
            "unresolved-template:host"
        );

        let url = Url::parse("https://%7b%7btoken%7d%7d/x").expect("url");
        assert_eq!(url.host_str(), Some("{{token}}"));
        assert_eq!(
            substitute_url(&url, &values).unwrap_err(),
            "unresolved-template:host"
        );
    }

    #[test]
    fn a_substituted_value_does_not_re_spell_the_pairs_around_it() {
        // The rebuild only touches the pair it changed: a bare flag keeps no `=`, an
        // empty pair survives, and an existing escape stays as the user wrote it.
        let mut values = HashMap::new();
        values.insert("q".to_string(), "v".to_string());
        let url = Url::parse("https://example.com/p?debug&a=1&&keep=a%20b&x=%7B%7Bq%7D%7D&y=%5E")
            .expect("url");
        let replaced = substitute_url(&url, &values).expect("substituted");
        assert_eq!(replaced.query().unwrap(), "debug&a=1&&keep=a%20b&x=v&y=%5E");
    }

    #[test]
    fn a_substituted_value_is_form_encoded() {
        let mut values = HashMap::new();
        values.insert("q".to_string(), "hello world/ä".to_string());
        let url = Url::parse("https://example.com/p?x=%7B%7Bq%7D%7D").expect("url");
        let replaced = substitute_url(&url, &values).expect("substituted");
        // The same rules `query_pairs_mut` used before: a space becomes `+`, everything
        // else outside the unreserved set is percent-escaped with uppercase hex.
        assert_eq!(replaced.query().unwrap(), "x=hello+world%2F%C3%A4");
        assert_eq!(replaced.query_pairs().next().unwrap().1, "hello world/ä");
    }

    #[test]
    fn a_path_template_is_detected_in_its_percent_encoded_form() {
        // `Url::parse` writes `{` and `}` as `%7B`/`%7D`, so the raw path never contains
        // the `{{` a template is built from.
        let values = HashMap::new();
        let url = Url::parse("https://example.com/%7b%7btoken%7d%7d").expect("url");
        assert_eq!(
            substitute_url(&url, &values).unwrap_err(),
            "unresolved-template:token"
        );
    }

    #[test]
    fn decoded_braces_covers_every_spelling_the_encoder_picks() {
        // Whether the encoder wrote uppercase or lowercase escapes depends on how the user
        // typed the URL, so all four spellings have to become a brace.
        assert_eq!(decoded_braces("%7B%7b%7D%7d"), "{{}}");
        assert_eq!(decoded_braces("%7b%7B%7d%7D"), "{{}}");
        assert_eq!(decoded_braces("a%7B%7Btoken%7D%7Db"), "a{{token}}b");
    }

    #[test]
    fn updating_a_plain_variable_without_a_value_keeps_it() {
        // A rename arrives with `value: null`, which means "do not touch the value".
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("base", false, Some("first"))).expect("created");
        let renamed =
            update(&conn, &secrets, &created.id, &input("baseUrl", false, None)).expect("renamed");
        assert_eq!(renamed.name, "baseUrl");
        assert_eq!(renamed.value.as_deref(), Some("first"));
    }

    #[test]
    fn updating_onto_a_name_another_row_owns_is_refused() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        create(&conn, &secrets, &input("Token", false, Some("a"))).expect("first");
        let second = create(&conn, &secrets, &input("other", false, Some("b"))).expect("second");
        // The name in the code is what the user typed, so the message names their row.
        assert_eq!(
            update(&conn, &secrets, &second.id, &input("TOKEN", false, None)).unwrap_err(),
            "duplicate-name:TOKEN"
        );
    }

    #[test]
    fn a_constraint_violation_is_reported_as_a_duplicate_name() {
        // The friendly check can be beaten by a concurrent write, so the unique index is
        // the authority — and its text must still reach `vars.nameDuplicate`.
        let error = rusqlite::Error::SqliteFailure(
            ffi::Error {
                code: ffi::ErrorCode::ConstraintViolation,
                extended_code: 19,
            },
            Some("UNIQUE constraint failed: global_vars.name".to_string()),
        );
        assert_eq!(duplicate_error("Token", error), "duplicate-name:Token");

        let other = rusqlite::Error::SqliteFailure(
            ffi::Error {
                code: ffi::ErrorCode::NotFound,
                extended_code: 12,
            },
            Some("no such table".to_string()),
        );
        assert_eq!(duplicate_error("Token", other), "no such table");
    }

    #[test]
    fn a_secure_variable_created_without_a_value_has_no_entry() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created = create(&conn, &secrets, &input("token", true, Some(""))).expect("created");
        assert_eq!(secrets.len(), 0);
        // Revealing an empty secret answers an empty field, which is what lets the user
        // type one into it; a send is where the missing secret stops the request.
        assert_eq!(reveal(&conn, &secrets, &created.id).expect("reveal"), "");
        assert_eq!(
            load_values(&conn, &secrets, &["token".to_string()]).unwrap_err(),
            "secret-missing:token"
        );
    }

    #[test]
    fn clearing_a_revealed_secret_erases_the_entry() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        let cleared = update(
            &conn,
            &secrets,
            &created.id,
            &input("token", true, Some("")),
        )
        .expect("cleared");
        assert!(cleared.secure);
        assert_eq!(secrets.len(), 0);
        assert_eq!(reveal(&conn, &secrets, &created.id).expect("reveal"), "");
    }

    #[test]
    fn plain_to_secure_with_an_empty_value_writes_no_secret() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created = create(&conn, &secrets, &input("token", false, Some(""))).expect("created");
        let secured =
            update(&conn, &secrets, &created.id, &input("token", true, None)).expect("secured");
        assert!(secured.secure);
        assert_eq!(secrets.len(), 0);
    }

    #[test]
    fn unsecuring_a_row_whose_secret_is_gone_reports_the_missing_secret() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("token", true, Some("s3cret"))).expect("created");
        secrets.delete(&created.id).expect("entry lost");
        assert_eq!(
            update(&conn, &secrets, &created.id, &input("token", false, None)).unwrap_err(),
            "secret-missing:token"
        );
        // The row stays secure rather than becoming a plain row with an empty value.
        assert!(list(&conn).expect("list")[0].secure);
    }

    #[test]
    fn reveal_answers_the_column_of_a_plain_row() {
        let conn = memory_db();
        let secrets = MemorySecrets::new();
        let created =
            create(&conn, &secrets, &input("base", false, Some("https://a"))).expect("created");
        assert_eq!(
            reveal(&conn, &secrets, &created.id).expect("reveal"),
            "https://a"
        );
        assert_eq!(secrets.len(), 0);
    }
}
