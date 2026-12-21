"""Собирает launcher.html из launcher.src.html, подставляя логотип как data-URI."""
import base64
import io
import os

here = os.path.dirname(os.path.abspath(__file__))
svg = open(os.path.join(here, "..", "..", "crates", "ui", "assets", "void-logo.svg"), "rb").read()
uri = "data:image/svg+xml;base64," + base64.b64encode(svg).decode()
src = io.open(os.path.join(here, "launcher.src.html"), encoding="utf-8").read()
io.open(os.path.join(here, "launcher.html"), "w", encoding="utf-8", newline="").write(src.replace("__LOGO__", uri))
