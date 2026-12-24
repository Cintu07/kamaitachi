//! Files sent with a form. A click on a file box opens Windows' own file picker; what
//! you pick is kept beside the page, and only its name is shown on the page. The files
//! are read when the form is sent.

use super::*;
use crate::web::form;
use std::path::PathBuf;
use windows::Win32::UI::Controls::Dialogs::{GetOpenFileNameW, OFN_ALLOWMULTISELECT, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW};

/// All the files of one form together, at most.
const LARGEST: u64 = 50 << 20;

/// Windows' file picker. Returns the files chosen, or None when it was closed.
pub(super) fn choose(owner: HWND, many: bool) -> Option<Vec<PathBuf>> {
    if testing() {
        return None;
    }
    let mut buf = vec![0u16; 32 * 1024];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFile: windows::core::PWSTR(buf.as_mut_ptr()),
        nMaxFile: buf.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | if many { OFN_ALLOWMULTISELECT } else { Default::default() },
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    Some(split(&buf))
}

/// What the picker hands back: one path, or a folder and then the names in it, each
/// ending in a zero and the whole in two.
fn split(buf: &[u16]) -> Vec<PathBuf> {
    let parts: Vec<String> = buf.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.as_slice() {
        [] => Vec::new(),
        [one] => vec![PathBuf::from(one)],
        [dir, names @ ..] => names.iter().map(|n| PathBuf::from(dir).join(n)).collect(),
    }
}

/// The chosen files, read for sending. Fails when one has gone or they are too large
/// together.
pub(super) fn read(chosen: &[(u32, Vec<PathBuf>)]) -> Result<Vec<(u32, Vec<form::Upload>)>, String> {
    let total: u64 = chosen.iter().flat_map(|c| &c.1).map(|p| std::fs::metadata(p).map_or(0, |m| m.len())).sum();
    if total > LARGEST {
        return Err(format!("the files come to {} MB, and a form can send 50 MB at most here. Ctrl+Shift+E opens the page in Chromium, which has no limit", total >> 20));
    }
    chosen
        .iter()
        .map(|(n, paths)| {
            let ups = paths
                .iter()
                .map(|p| {
                    let bytes = std::fs::read(p).map_err(|e| format!("{} could not be read: {e}", p.display()))?;
                    Ok(form::Upload { name: p.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned()), bytes })
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok((*n, ups))
        })
        .collect()
}

impl App {
    /// Keeps the files chosen for a file box, and shows their names on it.
    pub(super) fn set_files(&mut self, node: u32, paths: Vec<PathBuf>) {
        let c = self.cur;
        let Some(page) = self.tabs[c].page.as_mut() else { return };
        let shown = match paths.as_slice() {
            [] => None,
            [one] => Some(one.file_name().map_or_else(String::new, |f| f.to_string_lossy().into_owned())),
            more => Some(format!("{} files", more.len())),
        };
        page.files.retain(|f| f.0 != node);
        match shown {
            Some(s) => {
                page.dom_mut().set_attr(node, form::chosen(), &s);
                page.files.push((node, paths));
            }
            None => page.dom_mut().remove_attr(node, form::chosen()),
        }
        self.restyle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pickers_answer_becomes_paths() {
        let w = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        let mut one = w("C:\\a\\b.png");
        one.extend([0, 0]);
        assert_eq!(split(&one), vec![PathBuf::from("C:\\a\\b.png")]);
        let mut many = w("C:\\a");
        for n in ["x.txt", "y.txt"] {
            many.push(0);
            many.extend(w(n));
        }
        many.extend([0, 0]);
        assert_eq!(split(&many), vec![PathBuf::from("C:\\a").join("x.txt"), PathBuf::from("C:\\a").join("y.txt")]);
    }
}
