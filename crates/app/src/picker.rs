//! What a track can play, and the per-track menu that picks it.

use loomwave_clap_host::PluginInfo;
use loomwave_engine::InstrumentKind;

const BUILT_INS: [InstrumentKind; 3] = [
    InstrumentKind::Drums,
    InstrumentKind::Bass,
    InstrumentKind::Keys,
];

/// One entry in a track's instrument menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    BuiltIn(InstrumentKind),
    Plugin(PluginInfo),
}

impl Choice {
    pub fn label(&self) -> String {
        match self {
            Self::BuiltIn(kind) => builtin_label(*kind).to_owned(),
            Self::Plugin(info) if info.vendor.is_empty() => info.name.clone(),
            Self::Plugin(info) => format!("{} ({})", info.name, info.vendor),
        }
    }
}

pub fn builtin_label(kind: InstrumentKind) -> &'static str {
    match kind {
        InstrumentKind::Drums => "Drums",
        InstrumentKind::Bass => "Bass",
        InstrumentKind::Keys => "Keys",
    }
}

/// The built-ins, then each plugin once (the first found wins), by name.
pub fn choices(plugins: &[PluginInfo]) -> Vec<Choice> {
    let mut unique: Vec<&PluginInfo> = Vec::new();
    for plugin in plugins {
        if !unique.iter().any(|p| p.id == plugin.id) {
            unique.push(plugin);
        }
    }
    unique.sort_by_key(|p| p.name.to_lowercase());
    BUILT_INS
        .into_iter()
        .map(Choice::BuiltIn)
        .chain(unique.into_iter().cloned().map(Choice::Plugin))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(id: &str, name: &str, path: &str) -> PluginInfo {
        PluginInfo {
            id: id.into(),
            name: name.into(),
            vendor: "Acme".into(),
            path: path.into(),
        }
    }

    #[test]
    fn built_ins_come_first_then_plugins_by_name_once_each() {
        let found = [
            plugin("b.id", "zeta", "/user/B.clap"),
            plugin("a.id", "Alpha", "/user/A.clap"),
            plugin("b.id", "zeta", "/system/B.clap"),
        ];
        let labels: Vec<String> = choices(&found).iter().map(Choice::label).collect();
        assert_eq!(
            labels,
            ["Drums", "Bass", "Keys", "Alpha (Acme)", "zeta (Acme)"]
        );
        let Choice::Plugin(kept) = &choices(&found)[4] else {
            panic!("a plugin");
        };
        assert_eq!(kept.path, std::path::PathBuf::from("/user/B.clap"));
    }

    #[test]
    fn with_no_plugins_only_built_ins_are_offered() {
        assert_eq!(choices(&[]).len(), 3);
    }
}
