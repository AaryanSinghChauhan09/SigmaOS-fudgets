//! Fudgets Haskell GUI toolkit model: `.cabal` manifest parsing
//! and a widget-tree/layout-spec model.
#![forbid(unsafe_code)]
use std::collections::BTreeMap;

/// A parsed `.cabal` file (library/executable sections subset).
#[derive(Debug, Clone, Default)]
pub struct Cabal {
    /// Package-level fields.
    pub name: String,
    pub version: String,
    pub build_type: String,
    pub cabal_version: String,
    /// Library section fields.
    pub exposed_modules: Vec<String>,
    pub other_modules: Vec<String>,
    pub build_depends: Vec<String>,
    pub hs_source_dirs: Vec<String>,
    /// Executables: name → (main-is, other-modules).
    pub executables: BTreeMap<String, ExecSpec>,
    /// Test/benchmark sections skipped but counted.
    pub other_sections: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ExecSpec {
    pub main_is: String,
    pub other_modules: Vec<String>,
    pub build_depends: Vec<String>,
}

/// Parse a .cabal file (simplified: key: value and indented lists).
pub fn parse_cabal(text: &str) -> Cabal {
    let mut cabal = Cabal::default();
    let mut section = String::new();
    let mut cur_exec: Option<String> = None;
    let mut pending_key: Option<String> = None;
    for raw in text.lines() {
        let line = raw.trim_end();
        let t = line.trim();
        if t.is_empty() || t.starts_with("--") {
            continue;
        }
        // section header: non-indented line whose first word is a section name
        let indented = line.starts_with(' ') || line.starts_with('\t');
        if !indented {
            let words: Vec<&str> = t.split_whitespace().collect();
            if !words.is_empty()
                && matches!(
                    words[0],
                    "library"
                        | "executable"
                        | "test-suite"
                        | "benchmark"
                        | "foreign-library"
                        | "source-repository"
                        | "flag"
                        | "common"
                )
            {
                section = words[0].to_string();
                if section == "executable" && words.len() > 1 {
                    cur_exec = Some(words[1].to_string());
                    cabal.executables.entry(words[1].to_string()).or_default();
                } else {
                    cur_exec = None;
                }
                pending_key = None;
                continue;
            }
        }
        // key: value (possibly continued on indented lines)
        if let Some(colon) = t.find(':') {
            let key = t[..colon].trim().to_string();
            let val = t[colon + 1..].trim().to_string();
            pending_key = Some(key.clone());
            apply_field(&mut cabal, &section, cur_exec.as_deref(), &key, &val);
            continue;
        }
        // continuation line (indented list item or comma list)
        if let Some(key) = pending_key.take() {
            // value may continue; append
            apply_continuation(&mut cabal, &section, cur_exec.as_deref(), &key, t);
        }
    }
    cabal
}

fn apply_field(cabal: &mut Cabal, section: &str, exec: Option<&str>, key: &str, val: &str) {
    match section {
        "library" => match key {
            "exposed-modules" | "exposed_modules" => {
                cabal.exposed_modules.extend(split_list(val));
            }
            "other-modules" | "other_modules" => {
                cabal.other_modules.extend(split_list(val));
            }
            "build-depends" | "build_depends" => {
                cabal.build_depends.extend(split_depends(val));
            }
            "hs-source-dirs" | "hs_source_dirs" => {
                cabal.hs_source_dirs.extend(split_list(val));
            }
            _ => {}
        },
        "executable" => {
            if let Some(e) = exec.and_then(|n| cabal.executables.get_mut(n)) {
                match key {
                    "main-is" | "main_is" => e.main_is = val.to_string(),
                    "other-modules" | "other_modules" => {
                        e.other_modules.extend(split_list(val));
                    }
                    "build-depends" | "build_depends" => {
                        e.build_depends.extend(split_depends(val));
                    }
                    _ => {}
                }
            }
        }
        _ => {
            // package-level fields (before any section or in "common")
            match key {
                "name" => cabal.name = val.to_string(),
                "version" => cabal.version = val.to_string(),
                "build-type" | "build_type" => cabal.build_type = val.to_string(),
                "cabal-version" | "cabal_version" => cabal.cabal_version = val.to_string(),
                _ => {
                    if matches!(section, "test-suite" | "benchmark" | "foreign-library") {
                        cabal.other_sections.push(format!("{section}:{key}"));
                    }
                }
            }
        }
    }
}

fn apply_continuation(cabal: &mut Cabal, section: &str, exec: Option<&str>, key: &str, val: &str) {
    // continuation appends list items to the same field
    let cleaned = val.trim_end_matches(',').trim();
    if cleaned.is_empty() {
        return;
    }
    // re-apply as if part of the list
    let tmp = format!("{key}: {cleaned}");
    apply_field(cabal, section, exec, key, cleaned);
    let _ = tmp;
}

fn split_list(s: &str) -> Vec<String> {
    s.split(',')
        .flat_map(|p| p.split_whitespace())
        .map(|w| w.trim().to_string())
        .filter(|w| !w.is_empty())
        .collect()
}

fn split_depends(s: &str) -> Vec<String> {
    // build-depends has `pkg >= 1.0, pkg2` form; keep name + constraint
    s.split(',')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

// ---------- Fudgets widget model ----------

/// Fudgets widget kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FKind {
    Window,
    Panel,
    Label,
    Button,
    Input,
    TextEditor,
    ToggleButton,
    Menu,
    MenuItem,
    ScrollPanel,
    Unknown,
}

impl FKind {
    pub fn parse(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "window" => Self::Window,
            "panel" => Self::Panel,
            "label" => Self::Label,
            "button" => Self::Button,
            "input" | "intinput" | "floatinput" => Self::Input,
            "texteditor" | "multi-text" => Self::TextEditor,
            "togglebutton" => Self::ToggleButton,
            "menu" => Self::Menu,
            "menuitem" => Self::MenuItem,
            "scrollpanel" => Self::ScrollPanel,
            _ => Self::Unknown,
        }
    }
}

/// Fudgets layout spec: how a widget composes in its parent.
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutSpec {
    /// Fixed size (w,h in pixels-ish units).
    Fixed { w: u32, h: u32 },
    /// Proportional share.
    Prop { w: u32, h: u32 },
    /// Absolute placement offset.
    Place { x: i32, y: i32 },
    /// Fill remaining space.
    Fill,
}

/// A Fudgets widget node.
#[derive(Debug, Clone)]
pub struct Widget {
    pub id: String,
    pub kind: FKind,
    pub label: String,
    pub spec: Option<LayoutSpec>,
    pub children: Vec<String>,
    /// Event handler name.
    pub on_event: Option<String>,
}

/// The widget tree.
#[derive(Debug, Default)]
pub struct Ui {
    pub widgets: BTreeMap<String, Widget>,
    pub roots: Vec<String>,
}

impl Ui {
    pub fn add(&mut self, id: &str, kind: FKind) -> &mut Widget {
        self.widgets.insert(
            id.to_string(),
            Widget {
                id: id.to_string(),
                kind,
                label: String::new(),
                spec: None,
                children: Vec::new(),
                on_event: None,
            },
        );
        self.widgets.get_mut(id).unwrap()
    }

    /// Compute total preferred size bottom-up (Fixed/Prop sum, Fill ignored).
    pub fn preferred_size(&self, id: &str) -> (u32, u32) {
        let w = match self.widgets.get(id) {
            Some(w) => w,
            None => return (0, 0),
        };
        match w.spec {
            Some(LayoutSpec::Fixed { w, h }) | Some(LayoutSpec::Prop { w, h }) => (w, h),
            _ => {
                if w.children.is_empty() {
                    return (1, 1); // leaf default
                }
                let mut tw = 0u32;
                let mut th = 0u32;
                for c in &w.children {
                    let (cw, ch) = self.preferred_size(c);
                    tw += cw;
                    th = th.max(ch);
                }
                (tw, th)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cabal() {
        let text = "cabal-version: 2.4\nname: mylib\nversion: 0.1.0.0\nbuild-type: Simple\n\nlibrary\n  exposed-modules: MyLib\n               MyLib.Types\n  build-depends: base >=4.14, containers\n  hs-source-dirs: src\n\nexecutable myapp\n  main-is: Main.hs\n  other-modules: Utils\n  build-depends: mylib\n";
        let c = parse_cabal(text);
        assert_eq!(c.name, "mylib");
        assert_eq!(c.version, "0.1.0.0");
        assert_eq!(c.exposed_modules, vec!["MyLib", "MyLib.Types"]);
        assert_eq!(c.build_depends.len(), 2);
        assert!(c.build_depends[0].contains("base"));
        assert_eq!(c.hs_source_dirs, vec!["src"]);
        let ex = &c.executables["myapp"];
        assert_eq!(ex.main_is, "Main.hs");
        assert_eq!(ex.other_modules, vec!["Utils"]);
    }

    #[test]
    fn builds_widget_tree() {
        let mut ui = Ui::default();
        ui.add("win", FKind::Window);
        ui.add("p", FKind::Panel);
        {
            let w = ui.add("l", FKind::Label);
            w.label = "Name".into();
            w.spec = Some(LayoutSpec::Prop { w: 100, h: 20 });
        }
        ui.widgets.get_mut("win").unwrap().children.push("p".into());
        ui.widgets.get_mut("p").unwrap().children.push("l".into());
        assert_eq!(ui.preferred_size("l"), (100, 20));
    }
}
