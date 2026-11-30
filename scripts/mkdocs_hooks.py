# SPDX-FileCopyrightText: Copyright (C) 2026 plenarius
# SPDX-License-Identifier: GPL-3.0-or-later
"""MkDocs hooks for the handbook site (mkdocs.yml).

- Links from a page to a file outside docs/ (the README, the source) point at that file on GitHub, so the documents keep the
  relative links that work on GitHub and lychee checks, and the strict build still fails on a link that leads nowhere.
- The app's icon (app/ui/icon.svg) is the site's logo, taken from where it is rather than copied into docs/.
"""

import os
import re

from mkdocs.structure.files import File

LINK = re.compile(r"\]\((?!https?:|mailto:|#)([^)\s]+)\)")
ICON = "assets/icon.svg"


def on_files(files, config):
    root = os.path.dirname(os.path.abspath(config["docs_dir"]))
    files.append(File.generated(config, ICON, abs_src_path=os.path.join(root, "app", "ui", "icon.svg")))
    return files


def on_page_markdown(markdown, page, config, files):
    docs = os.path.abspath(config["docs_dir"])
    root = os.path.dirname(docs)
    blob = config["repo_url"].rstrip("/") + "/blob/main/"
    here = os.path.dirname(os.path.join(docs, page.file.src_path))

    def outside(m):
        target, _, anchor = m.group(1).partition("#")
        path = os.path.normpath(os.path.join(here, target))
        if path.startswith(docs + os.sep) or not path.startswith(root + os.sep):
            return m.group(0)
        url = blob + os.path.relpath(path, root).replace(os.sep, "/") + (f"#{anchor}" if anchor else "")
        return f"]({url})"

    return LINK.sub(outside, markdown)
