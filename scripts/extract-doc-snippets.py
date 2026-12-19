"""Writes every ```tsx block of the README and the cookbook to examples/playground/docs-snippets,
so `nsh check` in the playground typechecks the documented examples against the module."""
import pathlib
import re

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "examples" / "playground" / "docs-snippets"
out.mkdir(parents=True, exist_ok=True)
for old in out.glob("*.tsx"):
    old.unlink()
for doc in ["README.md", "README.zh-CN.md", "docs/cookbook.md"]:
    text = (root / doc).read_text()
    for index, block in enumerate(re.findall(r"```tsx\n(.*?)```", text, re.S), 1):
        name = doc.replace("/", "-").replace(".md", "")
        (out / f"{name}-{index}.tsx").write_text(block)
print(sorted(path.name for path in out.glob("*.tsx")))
