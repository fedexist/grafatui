/*
 * Copyright 2026 Federico D'Ambrosio
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

//! `$name` and `${name}` template substitution, independent of query math.

use std::borrow::Cow;

/// Escape a literal for a regular expression inside a quoted PromQL string.
pub(crate) fn regex_literal(value: &str) -> String {
    regex::escape(value)
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// Replaces `$name` and `${name}` references whose name `lookup` resolves.
pub(crate) fn substitute_variables<'a>(
    text: &str,
    mut lookup: impl FnMut(&str) -> Option<Cow<'a, str>>,
) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('$') {
        out.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        let (name, consumed) = if let Some(braced) = after.strip_prefix('{') {
            match braced.find('}') {
                Some(end) => (&braced[..end], end + 2),
                None => ("", 0),
            }
        } else {
            let end = after
                .find(|ch: char| !is_variable_name_char(ch))
                .unwrap_or(after.len());
            (&after[..end], end)
        };
        let (base, modifier) = name.split_once(':').unwrap_or((name, ""));
        let value = if base.is_empty() || !base.chars().all(is_variable_name_char) {
            None
        } else {
            match modifier {
                "" => lookup(name),
                "csv" | "pipe" => lookup(name).or_else(|| lookup(base)),
                "regex" => {
                    lookup(name).or_else(|| lookup(base).map(|v| Cow::Owned(regex_literal(&v))))
                }
                _ => None,
            }
        };
        match value {
            Some(value) => {
                out.push_str(&value);
                rest = &after[consumed..];
            }
            None => {
                out.push('$');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn is_variable_name_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || ch == '_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn expand(text: &str, vars: &[(&str, &str)]) -> String {
        substitute_variables(text, |name| {
            vars.iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| Cow::Owned(value.to_string()))
        })
    }

    #[test]
    fn resolves_bare_and_braced_names_without_partial_matches() {
        let vars = [("node", "a"), ("node_id", "b")];
        assert_eq!(
            expand("$node_id/${node}/$node/$node_x", &vars),
            "b/a/a/$node_x"
        );
    }

    #[test]
    fn keeps_dollars_that_do_not_form_a_known_name() {
        assert_eq!(expand("$unknown", &[]), "$unknown");
        assert_eq!(expand("$$node", &[("node", "a")]), "$a");
        assert_eq!(expand("cost: $5 and $6", &[]), "cost: $5 and $6");
        assert_eq!(expand("${unclosed", &[]), "${unclosed");
    }
}
