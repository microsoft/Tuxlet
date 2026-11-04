//! Dialog state. Each dialog owns its own input; `App` decides what submitting one does.

use ratatui::text::Line;
use tuxlet_core::{CreateRequest, Outcome, Recipe};

use crate::actions::Action;

pub enum Modal {
    Help,
    Output(OutputModal),
    Confirm(ConfirmModal),
    Menu(MenuModal),
    Palette(PaletteModal),
    Input(InputModal),
    Form(FormModal),
}

pub struct OutputModal {
    pub title: String,
    pub lines: Vec<Line<'static>>,
    pub scroll: u16,
}

/// A destructive action waiting for a yes, with the dry-run plan that explains it.
pub struct ConfirmModal {
    pub title: String,
    pub plan: Outcome,
    pub pending: Pending,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pending {
    Delete { key: String },
    Unprovision { context: String, include_vms: bool },
}

pub struct MenuModal {
    pub title: String,
    pub items: Vec<Action>,
    pub selected: usize,
}

#[derive(Default)]
pub struct PaletteModal {
    pub query: String,
    pub selected: usize,
}

pub struct InputModal {
    pub kind: InputKind,
    pub title: String,
    pub prompt: &'static str,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputKind {
    Filter,
    Onboard { context: String },
    Ssh { key: String },
}

pub struct FormModal {
    pub kind: FormKind,
    pub title: String,
    pub fields: Vec<Field>,
    pub focus: usize,
    pub preview: Preview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormKind {
    Create,
    Configure,
}

pub struct Field {
    pub label: &'static str,
    pub input: FieldInput,
}

pub enum FieldInput {
    Text {
        value: String,
        placeholder: &'static str,
    },
    Select {
        options: Vec<String>,
        index: usize,
    },
}

/// The live dry-run shown under a form, so mistakes surface before submitting.
pub enum Preview {
    Plan(Vec<String>),
    Error(String),
}

const DEFAULT_OPTION: &str = "(default)";

impl Field {
    pub fn text(label: &'static str, value: impl Into<String>, placeholder: &'static str) -> Self {
        Self {
            label,
            input: FieldInput::Text {
                value: value.into(),
                placeholder,
            },
        }
    }

    pub fn select(label: &'static str, options: Vec<String>, index: usize) -> Self {
        Self {
            label,
            input: FieldInput::Select { options, index },
        }
    }

    pub fn display(&self) -> String {
        match &self.input {
            FieldInput::Text { value, .. } => value.clone(),
            FieldInput::Select { options, index } => {
                options.get(*index).cloned().unwrap_or_default()
            }
        }
    }
}

impl FormModal {
    pub fn create(recipes: &[Recipe], preselect: Option<&str>) -> Self {
        let index = preselect
            .and_then(|id| recipes.iter().position(|recipe| recipe.id == id))
            .unwrap_or(0);
        let mut form = Self {
            kind: FormKind::Create,
            title: "Create environment".to_owned(),
            fields: vec![
                Field::text("Name", "", "generated if left empty"),
                Field::select(
                    "Recipe",
                    recipes.iter().map(|recipe| recipe.id.clone()).collect(),
                    index,
                ),
                Field::select("Size", Vec::new(), 0),
                Field::select("Region", Vec::new(), 0),
            ],
            focus: 0,
            preview: Preview::Plan(Vec::new()),
        };
        form.sync_recipe(recipes);
        form
    }

    pub fn configure(
        name: &str,
        subscription_id: &str,
        subscription_name: &str,
        resource_group: &str,
        region: &str,
    ) -> Self {
        Self {
            kind: FormKind::Configure,
            title: "Configure context".to_owned(),
            fields: vec![
                Field::text("Context", name, "context name"),
                Field::text("Subscription ID", subscription_id, "subscription GUID"),
                Field::text(
                    "Subscription name",
                    subscription_name,
                    "optional display name",
                ),
                Field::text("Resource group", resource_group, "defaults from your alias"),
                Field::text("Region", region, "for example westus3"),
            ],
            focus: 0,
            preview: Preview::Plan(Vec::new()),
        }
    }

    /// Size and region choices depend on the recipe, so they reset whenever it changes.
    pub fn sync_recipe(&mut self, recipes: &[Recipe]) {
        let Some(recipe) = recipes.get(self.selected_index(1)) else {
            return;
        };
        let with_default = |items: &[String]| {
            std::iter::once(DEFAULT_OPTION.to_owned())
                .chain(items.iter().cloned())
                .collect::<Vec<_>>()
        };
        self.fields[2] = Field::select("Size", with_default(&recipe.sizes), 0);
        self.fields[3] = Field::select("Region", with_default(&recipe.regions), 0);
    }

    fn selected_index(&self, field: usize) -> usize {
        match &self.fields[field].input {
            FieldInput::Select { index, .. } => *index,
            FieldInput::Text { .. } => 0,
        }
    }

    pub fn focus_next(&mut self, step: isize) {
        let count = self.fields.len() as isize;
        self.focus = (self.focus as isize + step).rem_euclid(count) as usize;
    }

    pub fn cycle(&mut self, step: isize) {
        if let FieldInput::Select { options, index } = &mut self.fields[self.focus].input
            && !options.is_empty()
        {
            *index = (*index as isize + step).rem_euclid(options.len() as isize) as usize;
        }
    }

    pub fn is_select_focused(&self) -> bool {
        matches!(self.fields[self.focus].input, FieldInput::Select { .. })
    }

    pub fn type_char(&mut self, ch: char) {
        if let FieldInput::Text { value, .. } = &mut self.fields[self.focus].input {
            value.push(ch);
        }
    }

    pub fn backspace(&mut self) {
        if let FieldInput::Text { value, .. } = &mut self.fields[self.focus].input {
            value.pop();
        }
    }

    /// A field's value, or `None` when it is empty or still on the default choice.
    pub fn value(&self, field: usize) -> Option<String> {
        let text = self.fields[field].display();
        (!text.trim().is_empty() && text != DEFAULT_OPTION).then(|| text.trim().to_owned())
    }

    pub fn create_request(&self) -> CreateRequest {
        CreateRequest {
            name: self.value(0),
            recipe: self.value(1).unwrap_or_default(),
            context: None,
            region: self.value(3),
            vm_size: self.value(2),
        }
    }
}

impl InputModal {
    pub fn filter(current: &str) -> Self {
        Self {
            kind: InputKind::Filter,
            title: "Filter".to_owned(),
            prompt: "/",
            value: current.to_owned(),
        }
    }
}

impl PaletteModal {
    /// Every whitespace-separated term must appear in the action's label or CLI command.
    pub fn accepts(&self, action: Action) -> bool {
        let haystack = format!("{} {}", action.label(), action.command()).to_lowercase();
        self.query
            .to_lowercase()
            .split_whitespace()
            .all(|term| haystack.contains(term))
    }
}
