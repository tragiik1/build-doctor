//! Editing a build's configuration in its XML.

use crate::{Error, Result, SwitchOff};

/// Returns `xml` with the active config set's `<Input>` entries for `vars`
/// removed: the build as if those options were unticked or cleared in PoB.
/// Everything else is kept byte for byte.
pub fn without_inputs(xml: &str, vars: &[&str]) -> Result<String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let Some(set) = active_set(&doc) else {
        return Ok(xml.to_owned());
    };

    let mut ranges: Vec<_> = set
        .children()
        .filter(|n| {
            n.has_tag_name("Input") && n.attribute("name").is_some_and(|name| vars.contains(&name))
        })
        .map(|n| n.range())
        .collect();
    ranges.sort_by_key(|r| std::cmp::Reverse(r.start));
    let mut out = xml.to_owned();
    for range in ranges {
        // Take the element's own line with it, so the file stays tidy.
        let start = out[..range.start]
            .rfind('\n')
            .map_or(range.start, |i| i + 1);
        let start = if out[start..range.start].trim().is_empty() {
            start
        } else {
            range.start
        };
        let end = if out[range.end..].starts_with('\n') {
            range.end + 1
        } else {
            range.end
        };
        out.replace_range(start..end, "");
    }
    Ok(out)
}

/// The active config set, or `<Config>` itself for older builds that keep
/// `<Input>` directly under it.
fn active_set<'a>(doc: &'a roxmltree::Document<'a>) -> Option<roxmltree::Node<'a, 'a>> {
    let config = doc.descendants().find(|n| n.has_tag_name("Config"))?;
    let active = config.attribute("activeConfigSet").unwrap_or("1");
    Some(
        config
            .children()
            .find(|n| n.has_tag_name("ConfigSet") && n.attribute("id") == Some(active))
            .unwrap_or(config),
    )
}

/// Returns `xml` with `lines` added to the active config set's Custom
/// Modifiers box (the `customMods` input), after anything already there:
/// the build as if the player had typed them into PoB. Everything else is
/// kept byte for byte.
pub fn with_custom_mods(xml: &str, lines: &[&str]) -> Result<String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let set = active_set(&doc).ok_or_else(|| Error::Xml("the build has no <Config>".into()))?;
    // PoB's XML reader keeps newlines in attributes as they are and knows
    // only the five named entities, so the text is written the way PoB
    // writes it.
    let added = escape(&lines.join("\n"));
    let existing = set
        .children()
        .find(|n| n.has_tag_name("Input") && n.attribute("name") == Some("customMods"));
    let mut out = xml.to_owned();
    match existing.and_then(|n| n.attribute_node("string")) {
        Some(attr) => {
            let value = attr.range_value();
            let joined = if value.is_empty() {
                added
            } else {
                format!("\n{added}")
            };
            out.insert_str(value.end, &joined);
        }
        None => {
            if let Some(node) = existing {
                // A customMods input without text: replaced.
                out.replace_range(node.range(), &custom_input(&added));
                return Ok(out);
            }
            return insert_in_set(xml, &custom_input(&added));
        }
    }
    Ok(out)
}

/// Returns `xml` with the active config set's options `offs` switched off
/// the way PoB saves it, or None when one of them cannot be (see
/// [`SwitchOff::NotSaveable`]). Everything else is kept byte for byte.
pub fn switched_off(xml: &str, offs: &[(&str, &SwitchOff)]) -> Result<Option<String>> {
    if offs.iter().any(|(_, off)| **off == SwitchOff::NotSaveable) {
        return Ok(None);
    }
    let vars: Vec<&str> = offs.iter().map(|(var, _)| *var).collect();
    let mut out = without_inputs(xml, &vars)?;
    for (var, off) in offs {
        if let SwitchOff::Set { attr, value } = off {
            out = insert_in_set(
                &out,
                &format!(
                    "<Input name=\"{}\" {attr}=\"{}\"/>",
                    escape(var),
                    escape(value)
                ),
            )?;
        }
    }
    Ok(Some(out))
}

/// `xml` with `element` added at the end of the active config set.
fn insert_in_set(xml: &str, element: &str) -> Result<String> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| Error::Xml(e.to_string()))?;
    let set = active_set(&doc).ok_or_else(|| Error::Xml("the build has no <Config>".into()))?;
    let range = set.range();
    let mut out = xml.to_owned();
    if xml[..range.end].ends_with("/>") {
        // An empty set written as <ConfigSet id="1"/>.
        let tag = set.tag_name().name();
        out.replace_range(range.end - 2..range.end, &format!(">{element}</{tag}>"));
    } else {
        let close = xml[..range.end]
            .rfind("</")
            .ok_or_else(|| Error::Xml("a config set without an end tag".into()))?;
        out.insert_str(close, &format!("\t{element}\n\t"));
    }
    Ok(out)
}

fn custom_input(text: &str) -> String {
    format!("<Input name=\"customMods\" string=\"{text}\"/>")
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = "<PathOfBuilding2>\n\t<Config activeConfigSet=\"2\">\n\t\t<ConfigSet id=\"1\">\n\t\t\t<Input boolean=\"true\" name=\"conditionEnemyShocked\"/>\n\t\t</ConfigSet>\n\t\t<ConfigSet id=\"2\">\n\t\t\t<Input boolean=\"true\" name=\"conditionEnemyShocked\"/>\n\t\t\t<Input number=\"3\" name=\"multiplierPowerCharge\"/>\n\t\t</ConfigSet>\n\t</Config>\n</PathOfBuilding2>";

    #[test]
    fn removes_only_named_inputs_of_the_active_set() {
        let out = without_inputs(XML, &["conditionEnemyShocked"]).unwrap();
        assert_eq!(
            out.matches("conditionEnemyShocked").count(),
            1,
            "set 1 keeps its copy"
        );
        assert!(out.contains("multiplierPowerCharge"));
        assert!(roxmltree::Document::parse(&out).is_ok());
    }

    #[test]
    fn removing_nothing_changes_nothing() {
        assert_eq!(without_inputs(XML, &[]).unwrap(), XML);
        assert_eq!(without_inputs(XML, &["notThere"]).unwrap(), XML);
    }

    #[test]
    fn adds_custom_mods_after_the_players_own() {
        let with = "<PathOfBuilding2>\n<Config activeConfigSet=\"1\">\n<ConfigSet id=\"1\">\n<Input name=\"customMods\" string=\"+1 to X\"/>\n</ConfigSet>\n</Config>\n</PathOfBuilding2>";
        let out = with_custom_mods(with, &["+30% to Fire Resistance", "a \"b\" & c"]).unwrap();
        assert!(
            out.contains("string=\"+1 to X\n+30% to Fire Resistance\na &quot;b&quot; &amp; c\""),
            "{out}"
        );
        // Added to the active set only, and nowhere else.
        let out = with_custom_mods(XML, &["+30% to Fire Resistance"]).unwrap();
        let doc = roxmltree::Document::parse(&out).unwrap();
        let mods: Vec<_> = doc
            .descendants()
            .filter(|n| n.attribute("name") == Some("customMods"))
            .map(|n| n.parent().unwrap().attribute("id"))
            .collect();
        assert_eq!(mods, [Some("2")]);
        assert_eq!(
            out.replace(
                "\t<Input name=\"customMods\" string=\"+30% to Fire Resistance\"/>\n\t",
                ""
            ),
            XML
        );
        // Options switched off as PoB saves them.
        let set = SwitchOff::Set {
            attr: "number".into(),
            value: "0".into(),
        };
        let out = switched_off(
            XML,
            &[
                ("conditionEnemyShocked", &SwitchOff::Remove),
                ("SecondsSince", &set),
            ],
        )
        .unwrap()
        .unwrap();
        assert_eq!(out.matches("conditionEnemyShocked").count(), 1);
        assert!(out.contains("<Input name=\"SecondsSince\" number=\"0\"/>"));
        assert_eq!(
            switched_off(XML, &[("x", &SwitchOff::NotSaveable)]).unwrap(),
            None
        );
        // An empty set written as one tag.
        let empty = "<P><Config><ConfigSet id=\"1\"/></Config></P>";
        assert_eq!(
            with_custom_mods(empty, &["+1 to Y"]).unwrap(),
            "<P><Config><ConfigSet id=\"1\"><Input name=\"customMods\" string=\"+1 to Y\"/></ConfigSet></Config></P>"
        );
    }
}
