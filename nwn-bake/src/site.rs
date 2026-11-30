// SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
// SPDX-License-Identifier: GPL-3.0-or-later

//! The static site (the app's Publish screen, `serve`'s `site`; maps and areas): the batch layout `area-iso --all` writes (`webp/<view>/<area>.webp`,
//! `json/<area>.json`, `manifest.jsonl`, `index.json`), plus `index.html` (the atlas) and `areas/<area>.html`, one page per area
//! with its views and its transitions as links (DESIGN-app.md, question 7). Each page carries its own data, so it works from
//! `file://`, where a page can't fetch, as well as from any static host.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;
use serde_json::{Value, json};

use crate::module_info::Info;

/// The pages' stylesheet and script, the same for every site.
const CSS: &str = include_str!("../site/site.css");
const JS: &str = include_str!("../site/site.js");

/// `s` for HTML text and attributes.
fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

/// `v` as JSON inside a `<script>`: `<` written as `<`, so no text in it can end the script.
fn script_json(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c")
}

fn page(title: &str, up: &str, body: &str, data: Option<&Value>) -> String {
    let data = data.map_or_default(|d| format!("<script type=\"application/json\" id=\"data\">{}</script>\n", script_json(d)));
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, \
         initial-scale=1\">\n<title>{}</title>\n<link rel=\"stylesheet\" href=\"{up}site.css\">\n</head>\n<body>\n{body}{data}<script \
         src=\"{up}site.js\"></script>\n</body>\n</html>\n",
        esc(title)
    )
}

/// The manifest of `area` in the site's folder, when the batch wrote one.
fn manifest(dest: &Path, area: &str) -> Option<Value> {
    serde_json::from_slice(&std::fs::read(dest.join("json").join(format!("{area}.json"))).ok()?).ok()
}

/// `serve`'s `site` request: the pages of a site whose pictures `area_iso` requests (laid out as a tree) have written into `out`,
/// with `manifest.jsonl` and `index.json` as `area-iso --all` writes them.
#[derive(Clone, Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    /// The module the pictures are of.
    pub module: std::path::PathBuf,
    /// The site's folder.
    pub out: std::path::PathBuf,
    /// The title on its pages; by default the module's file name ([`title_of`]).
    pub title: Option<String>,
    /// The views drawn, as `area_iso` takes them (for the lines of an area with no pictures).
    pub views: Option<Value>,
    /// The areas that failed, and why.
    #[serde(default)]
    pub failed: std::collections::BTreeMap<String, String>,
}

/// The site's title for the module at `path`: its file name without the extension.
pub fn title_of(path: &Path) -> String {
    path.file_stem().map_or_else(|| "Areas".into(), |n| n.to_string_lossy().into_owned())
}

/// Writes `index.html`, `areas/<area>.html`, `site.css` and `site.js` into `dest`, where the batch has written the pictures.
/// Answers how many area pages were written.
pub fn write_site(dest: &Path, title: &str, info: &Info) -> Result<usize> {
    let areas_dir = dest.join("areas");
    std::fs::create_dir_all(&areas_dir)?;
    crate::area3d::write_atomic(&dest.join("site.css"), CSS.as_bytes())?;
    crate::area3d::write_atomic(&dest.join("site.js"), JS.as_bytes())?;
    let mut cards = String::new();
    let mut pages = 0;
    for a in &info.areas {
        let name = a.name.clone().unwrap_or_else(|| a.resref.clone());
        let Some(m) = manifest(dest, &a.resref) else {
            let why = a.error.clone().unwrap_or_else(|| "no pictures".into());
            let _ = writeln!(cards, "<div class=\"card failed\"><span>{}</span><small>{}</small></div>", esc(&name), esc(&why));
            continue;
        };
        let views = m["views"].as_array().cloned().unwrap_or_default();
        let thumb = views.iter().find(|v| v["view"] == "sw").or(views.first()).and_then(|v| v["file"].as_str()).unwrap_or_default();
        let _ = writeln!(
            cards,
            "<a class=\"card\" href=\"areas/{r}.html\" data-search=\"{s}\"><img loading=\"lazy\" src=\"{t}\" alt=\"\"><span>{n}</span>\
             <small>{r} · {ts} · {w}x{h} · {k}</small></a>",
            r = esc(&a.resref),
            s = esc(&format!("{} {} {}", name, a.resref, a.tileset).to_lowercase()),
            t = esc(thumb),
            n = esc(&name),
            ts = esc(&a.tileset),
            w = a.tiles[0],
            h = a.tiles[1],
            k = esc(m["area"]["kind"].as_str().unwrap_or(a.kind)),
        );
        let names: serde_json::Map<String, Value> =
            info.areas.iter().map(|o| (o.resref.clone(), json!(o.name.clone().unwrap_or_else(|| o.resref.clone())))).collect();
        let links: Vec<Value> = a
            .links
            .iter()
            .map(|l| {
                json!({ "kind": l.kind, "tag": l.tag, "name": l.name, "at": l.at, "to": l.to_area,
                         "to_name": l.to_area.as_ref().and_then(|t| names.get(t)) })
            })
            .collect();
        let data = json!({
            "resref": a.resref, "name": name, "tileset": a.tileset, "tiles": a.tiles,
            "views": views.iter().map(|v| json!({ "view": v["view"], "file": format!("../{}", v["file"].as_str().unwrap_or_default()),
                                                   "width": v["width"], "height": v["height"], "matrix": v["matrix"] })).collect::<Vec<_>>(),
            "links": links,
        });
        let body = format!(
            "<header><a href=\"../index.html\">{}</a> / <h1>{}</h1> <small>{} · {} · {}x{} tiles</small></header>\n<main id=\"area\"></main>\n",
            esc(title),
            esc(&name),
            esc(&a.resref),
            esc(&a.tileset),
            a.tiles[0],
            a.tiles[1]
        );
        crate::area3d::write_atomic(&areas_dir.join(format!("{}.html", a.resref)), page(&name, "../", &body, Some(&data)).as_bytes())?;
        pages += 1;
    }
    let body = format!(
        "<header><h1>{}</h1> <small>{} areas</small> <input id=\"filter\" type=\"search\" placeholder=\"Filter by name, resref or \
         tileset\" aria-label=\"Filter\"></header>\n<main class=\"grid\" id=\"grid\">\n{cards}</main>\n",
        esc(title),
        info.areas.len()
    );
    crate::area3d::write_atomic(&dest.join("index.html"), page(title, "", &body, None).as_bytes())?;
    Ok(pages)
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_text_ends_a_script_or_breaks_out_of_an_attribute() {
        assert_eq!(super::esc("<a href=\"x\">'&'</a>"), "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;");
        let v = serde_json::json!({ "name": "</script><script>alert(1)</script>" });
        assert!(!super::script_json(&v).contains("</script"));
    }
}
