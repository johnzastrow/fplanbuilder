"""Builds docs/tutorial/tutorial.html and tutorial.pdf from tutorial.md.

Needs pandoc and Microsoft Edge (or set EDGE to another Chromium browser). Standard library only.
"""
import os
import shutil
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent / "docs" / "tutorial"


def main() -> None:
    html, pdf = HERE / "tutorial.html", HERE / "tutorial.pdf"
    subprocess.run(
        ["pandoc", "tutorial.md", "--standalone", "--embed-resources", "--toc", "--toc-depth=2",
         "--css", "tutorial.css", "--output", html.name],
        cwd=HERE, check=True)
    edge = os.environ.get("EDGE") or shutil.which("msedge") or (
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe")
    # A throwaway profile, so the browser's own profile is left alone.
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as profile:
        subprocess.run(
            [edge, "--headless", "--disable-gpu", f"--user-data-dir={profile}",
             "--no-pdf-header-footer", f"--print-to-pdf={pdf}", html.as_uri()],
            check=True, timeout=180)
    print(f"Wrote {html.name} and {pdf.name}")


if __name__ == "__main__":
    main()
