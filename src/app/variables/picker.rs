//! An editable draft lives outside refresh snapshots. Only Enter commits it.
use super::VariableRuntime;
use crate::dashboard::VariableOption;

#[derive(Debug, Clone, Copy)]
pub(crate) enum PickerAction {
    Open,
    Cancel,
    Move(isize),
    Switch(isize),
    Toggle,
    Apply,
    Filter(char),
    Backspace,
}

#[derive(Debug, Default)]
pub(crate) struct Picker {
    fields: Vec<Field>,
    active: usize,
}

#[derive(Debug)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) multi: bool,
    pub(crate) options: Vec<VariableOption>,
    pub(crate) selected: Vec<String>,
    pub(crate) filter: String,
    pub(crate) visible: Vec<usize>,
    pub(crate) cursor: usize,
    toggled: bool,
}

impl Field {
    fn filter(&mut self) {
        let needle = self.filter.to_lowercase();
        self.visible = self
            .options
            .iter()
            .enumerate()
            .filter(|(_, o)| {
                o.text.to_lowercase().contains(&needle) || o.value.to_lowercase().contains(&needle)
            })
            .map(|(i, _)| i)
            .collect();
        self.cursor = 0;
    }

    fn focused(&self) -> Option<&str> {
        self.visible
            .get(self.cursor)
            .map(|i| self.options[*i].value.as_str())
    }

    fn toggle(&mut self) {
        let Some(value) = self.focused().map(str::to_owned) else {
            return;
        };
        self.toggled = true;
        if let Some(i) = self.selected.iter().position(|v| *v == value) {
            self.selected.remove(i);
        } else {
            if value == "$__all" {
                self.selected.clear()
            } else {
                self.selected.retain(|v| v != "$__all");
            }
            self.selected.push(value);
        }
    }
}

impl Picker {
    pub(crate) fn field(&self) -> Option<&Field> {
        self.fields.get(self.active)
    }

    pub(crate) fn edit(&mut self, action: PickerAction) {
        let Some(field) = self.fields.get_mut(self.active) else {
            return;
        };
        match action {
            PickerAction::Switch(step) => {
                self.active =
                    (self.active as isize + step).rem_euclid(self.fields.len() as isize) as usize
            }
            PickerAction::Move(step) => {
                field.cursor = field
                    .cursor
                    .saturating_add_signed(step)
                    .min(field.visible.len().saturating_sub(1))
            }
            PickerAction::Filter(c) => {
                field.filter.push(c);
                field.filter();
            }
            PickerAction::Backspace => {
                field.filter.pop();
                field.filter();
            }
            PickerAction::Toggle if field.multi => field.toggle(),
            _ => {}
        }
    }
}

impl VariableRuntime {
    pub(crate) fn open_picker(&self) -> Picker {
        let mut fields = Vec::new();
        for var in self
            .scopes
            .first()
            .into_iter()
            .flat_map(|scope| &scope.variables)
        {
            let Some(config) = var.picker else { continue };
            if self.pinned.contains_key(&var.name) {
                continue;
            }
            let mut options = Vec::new();
            if config.include_all {
                options.push(VariableOption {
                    value: "$__all".into(),
                    text: "All".into(),
                });
            }
            options.extend(var.options.iter().filter(|o| o.value != "$__all").cloned());
            let selected = if var.all {
                vec!["$__all".into()]
            } else {
                var.values.clone()
            };
            let cursor = options
                .iter()
                .position(|o| selected.contains(&o.value))
                .unwrap_or_default();
            fields.push(Field {
                name: var.name.clone(),
                multi: config.multi,
                visible: (0..options.len()).collect(),
                options,
                selected,
                cursor,
                filter: String::new(),
                toggled: false,
            });
        }
        Picker { fields, active: 0 }
    }

    pub(crate) fn apply_picker(&mut self, picker: &Picker) -> bool {
        let Some(field) = picker.field() else {
            return false;
        };
        let Some(var) = self.scopes[0]
            .variables
            .iter_mut()
            .find(|v| v.name == field.name)
        else {
            return false;
        };
        let selected = if field.toggled
            || (field.multi
                && field.selected.len() > 1
                && field
                    .focused()
                    .is_some_and(|v| field.selected.iter().any(|s| s == v)))
        {
            field.selected.clone()
        } else if let Some(value) = field.focused() {
            vec![value.to_string()]
        } else {
            return false;
        };
        if selected.is_empty() {
            return false;
        }
        let all = selected[0] == "$__all";
        let mut texts = Vec::new();
        for value in &selected {
            if all {
                texts.push("All".into());
            } else if let Some(option) = var.options.iter().find(|o| &o.value == value) {
                texts.push(option.text.clone());
            } else {
                return false;
            }
        }
        var.all = all;
        var.values = selected;
        var.texts = texts;
        self.changed.insert(var.name.clone());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::query::{QueryIntervals, expand_expr};
    use crate::dashboard::VariableDeclarations;
    use crate::dashboard::{PickerOptions, SavedSelection, VariableDeclaration};
    use std::{collections::HashMap, time::Duration};

    #[test]
    fn picker_filters_toggles_all_and_preserves_local_overrides() {
        let mut declarations = VariableDeclarations::default();
        declarations.scopes[0].variables.push(VariableDeclaration {
            name: "host".into(),
            picker: Some(PickerOptions {
                multi: true,
                include_all: true,
            }),
            all: false,
            all_value: Some(".*".into()),
            repeatable: true,
            query: None,
            saved: SavedSelection {
                values: vec!["a.b".into()],
                texts: vec![],
                options: ["a.b", "web"]
                    .into_iter()
                    .map(|name| VariableOption {
                        value: name.into(),
                        text: name.into(),
                    })
                    .collect(),
            },
        });
        let mut runtime =
            VariableRuntime::from_declarations(&declarations, HashMap::new(), HashMap::new());
        let mut picker = runtime.open_picker();
        picker.edit(PickerAction::Filter('w'));
        picker.edit(PickerAction::Toggle);
        assert!(runtime.apply_picker(&picker));
        let expand = |vars: &HashMap<String, String>| {
            expand_expr(
                r#"${host:regex} ${host:csv} ${host:pipe}"#,
                Duration::from_secs(300),
                QueryIntervals::new(
                    Duration::from_secs(300),
                    Duration::from_secs(15),
                    Duration::from_secs(15),
                    None,
                ),
                vars,
            )
        };
        assert_eq!(
            expand(&runtime.scope_values(0)),
            r#"(a\\.b|web) a.b,web a.b|web"#
        );
        assert_eq!(
            expand(&runtime.values_for_scope(0, &HashMap::from([("host".into(), "web".into())]))),
            "web web web"
        );
        let mut picker = runtime.open_picker();
        picker.edit(PickerAction::Move(-1));
        picker.edit(PickerAction::Toggle);
        assert!(runtime.apply_picker(&picker));
        assert_eq!(runtime.scope_values(0)["host"], ".*");
        assert_eq!(runtime.repeat_values(0, "host").unwrap().len(), 2);
        let pinned = VariableRuntime::from_declarations(
            &declarations,
            HashMap::new(),
            HashMap::from([("host".into(), "prod".into())]),
        );
        assert!(pinned.open_picker().field().is_none());
    }
}
