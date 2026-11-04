//! Presentation helpers shared by every front end, so labels read the same in the CLI and the TUI.

/// Turns a camelCase JSON key into a label: `powerState` becomes "Power state", keeping acronyms upper-case.
pub fn humanize(key: &str) -> String {
    let mut words: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in key.chars() {
        if ch.is_uppercase() && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.extend(ch.to_lowercase());
    }
    words.push(current);
    let mut words: Vec<String> = words
        .into_iter()
        .map(|word| match word.as_str() {
            "id" | "vm" | "os" | "url" | "ssh" | "rdp" | "nic" | "ip" => word.to_uppercase(),
            "vms" => "VMs".to_owned(),
            _ => word,
        })
        .collect();
    if let Some(first) = words.first_mut()
        && first.chars().next().is_some_and(char::is_lowercase)
    {
        let mut chars = first.chars();
        let head = chars
            .next()
            .map(|ch| ch.to_uppercase().collect::<String>())
            .unwrap_or_default();
        *first = head + chars.as_str();
    }
    words.join(" ")
}

#[cfg(test)]
mod tests {
    use super::humanize;

    #[test]
    fn humanizes_keys_and_keeps_acronyms() {
        assert_eq!(humanize("powerState"), "Power state");
        assert_eq!(humanize("vmSize"), "VM size");
        assert_eq!(humanize("deploymentId"), "Deployment ID");
        assert_eq!(humanize("id"), "ID");
        assert_eq!(humanize("sshHost"), "SSH host");
        assert_eq!(humanize("blockingVms"), "Blocking VMs");
    }
}
