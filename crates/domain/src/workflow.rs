//! Ordered review steps. An empty list keeps the original publication policy.
use crate::{
    auth::{Role, Scope},
    text::is_valid_key,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Step {
    pub key: String,
    pub label: String,
    /// Roles that may enter this step, including returns to draft.
    pub roles: Vec<Role>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct Workflow {
    pub version: i32,
    pub steps: Vec<Step>,
}

impl Workflow {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.steps.is_empty() {
            return Ok(());
        }
        if !(2..=8).contains(&self.steps.len())
            || self.steps[0].key != "draft"
            || self.steps.last().is_none_or(|s| s.key != "ready")
        {
            return Err("Le circuit doit compter de 2 à 8 étapes, de draft à ready.");
        }
        let mut keys = HashSet::new();
        let mut labels = HashSet::new();
        for step in &self.steps {
            if !is_valid_key(&step.key) || !keys.insert(&step.key) {
                return Err("Chaque étape doit avoir une clé technique valide et unique.");
            }
            if step.label.trim().is_empty()
                || step.label.chars().count() > 60
                || !labels.insert(step.label.trim().to_lowercase())
            {
                return Err("Choisissez des noms distincts de 1 à 60 caractères.");
            }
            let scope = if step.key == "ready" {
                Scope::ContentPublish
            } else {
                Scope::ContentWrite
            };
            let mut roles = HashSet::new();
            if step.roles.is_empty()
                || !step
                    .roles
                    .iter()
                    .all(|role| role.allows(scope) && roles.insert(role))
            {
                return Err(
                    "Sélectionnez au moins un rôle autorisé par étape. La validation finale est réservée aux rôles pouvant publier.",
                );
            }
        }
        Ok(())
    }

    pub fn targets<'a>(&'a self, from: &str, role: Role) -> Vec<&'a Step> {
        let Some(i) = self.steps.iter().position(|s| s.key == from) else {
            return vec![];
        };
        self.steps
            .iter()
            .enumerate()
            .filter(|(j, s)| (*j == i + 1 || (*j == 0 && i != 0)) && s.roles.contains(&role))
            .map(|(_, s)| s)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_skipping_or_implicit_role_override() {
        let step = |key: &str, roles| Step {
            key: key.into(),
            label: key.into(),
            roles,
        };
        let mut flow = Workflow {
            version: 0,
            steps: vec![
                step("draft", vec![Role::Publisher]),
                step("review", vec![Role::Editor]),
                step("ready", vec![Role::Publisher]),
            ],
        };
        assert!(flow.validate().is_ok());
        assert!(flow.targets("draft", Role::Publisher).is_empty());
        assert_eq!(flow.targets("draft", Role::Editor)[0].key, "review");
        assert!(flow.targets("review", Role::Editor).is_empty());
        assert_eq!(flow.targets("review", Role::Publisher).len(), 2);
        assert_eq!(flow.targets("ready", Role::Publisher)[0].key, "draft");
        flow.steps[2].roles.push(Role::Editor);
        assert!(flow.validate().is_err());
        flow.steps[2].roles.pop();
        flow.steps[1].key = "draft".into();
        assert!(flow.validate().is_err());
    }
}
