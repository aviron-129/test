from pathlib import Path
import re
import shutil

root = Path(r"C:/Users/aliev/OneDrive/Desktop") / "проект"
out = root / "combined"

ipad_html = (root / "ipad-highlights" / "index.html").read_text(encoding="utf-8")
spin_html = (root / "spin" / "index.html").read_text(encoding="utf-8")

# extract body inner
ipad_body = re.search(r"<body[^>]*>(.*)</body>", ipad_html, re.S).group(1)
spin_body = re.search(r"<body[^>]*>(.*)</body>", spin_html, re.S).group(1)
# strip scripts
ipad_body = re.sub(r"<script[^>]*>.*?</script>", "", ipad_body, flags=re.S).strip()
spin_body = re.sub(r"<script[^>]*>.*?</script>", "", spin_body, flags=re.S).strip()

# Update nav links between sections
ipad_body = ipad_body.replace('href="#highlights"', 'href="#highlights"', 1)
ipad_body = ipad_body.replace(
    """    <nav>
      <a href="#highlights">Overview</a>
      <a href="#highlights">Tech Specs</a>
      <a href="#highlights">Compare</a>
      <a class="buy" href="#highlights">Buy</a>
    </nav>""",
    """    <nav>
      <a href="#highlights">Overview</a>
      <a href="#spin">iPhone</a>
      <a href="#highlights">Compare</a>
      <a class="buy" href="#spin">Buy</a>
    </nav>""",
)

combined = f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <title>iPad Pro & iPhone 17</title>
  <link rel="stylesheet" href="styles.css?v=1" />
</head>
<body>
  <div class="zone-ipad" id="ipad" data-zone="ipad">
{ipad_body}
  </div>

  <div class="zone-iphone" id="iphone" data-zone="iphone">
{spin_body}
  </div>

  <script src="app-ipad.js?v=1"></script>
  <script src="app-iphone.js?v=1"></script>
</body>
</html>
"""
(out / "index.html").write_text(combined, encoding="utf-8")


def scope_js(js: str, root_expr: str) -> str:
    # Replace document.querySelector / querySelectorAll with root.
    js = js.replace("document.querySelectorAll(", f"{root_expr}.querySelectorAll(")
    js = js.replace("document.querySelector(", f"{root_expr}.querySelector(")
    # matchMedia and others stay on window/document
    return js


ipad_js = (root / "ipad-highlights" / "app.js").read_text(encoding="utf-8")
spin_js = (root / "spin" / "app.js").read_text(encoding="utf-8")

ipad_wrapped = f"""(() => {{
  const root = document.querySelector('[data-zone="ipad"]');
  if (!root) return;
{scope_js(ipad_js.strip()[5:-2] if ipad_js.strip().startswith('(() =>') else ipad_js, 'root')}
}})();
"""

# Cleaner approach: wrap original IIFE content
def unwrap_iife(js: str) -> str:
    js = js.strip()
    if js.startswith("(() => {") and js.endswith("})();"):
        return js[len("(() => {") : -len("})();")].strip()
    if js.startswith("(function () {") and js.endswith("})();"):
        return js[len("(function () {") : -len("})();")].strip()
    return js


ipad_inner = unwrap_iife(ipad_js)
spin_inner = unwrap_iife(spin_js)

# For ipad: also need matchMedia and window stay global; only querySelector scoped
ipad_inner = ipad_inner.replace("document.querySelectorAll(", "root.querySelectorAll(")
ipad_inner = ipad_inner.replace("document.querySelector(", "root.querySelector(")
# parallax uses document.querySelectorAll("[data-parallax]") - already replaced

spin_inner = spin_inner.replace("document.querySelectorAll(", "root.querySelectorAll(")
spin_inner = spin_inner.replace("document.querySelector(", "root.querySelector(")

(out / "app-ipad.js").write_text(
    "(() => {\n  const root = document.querySelector('[data-zone=\"ipad\"]');\n  if (!root) return;\n"
    + ipad_inner
    + "\n})();\n",
    encoding="utf-8",
)
(out / "app-iphone.js").write_text(
    "(() => {\n  const root = document.querySelector('[data-zone=\"iphone\"]');\n  if (!root) return;\n"
    + spin_inner
    + "\n})();\n",
    encoding="utf-8",
)

# Append CSS overrides at end so controls stay in ipad zone only
css_path = out / "styles.css"
css = css_path.read_text(encoding="utf-8")
css += """

/* Combined overrides */
.zone-ipad .controls {
  position: sticky;
  left: auto;
  bottom: 28px;
  z-index: 50;
  width: max-content;
  margin: 24px auto 40px;
  transform: scale(1.6);
  transform-origin: center bottom;
}
.zone-ipad .localnav .buy,
.zone-iphone .btn-buy {
  scroll-margin-top: 80px;
}
.zone-iphone {
  padding-bottom: 60px;
}
"""
css_path.write_text(css, encoding="utf-8")

print("wrote", out / "index.html")
print("wrote app-ipad.js / app-iphone.js")
